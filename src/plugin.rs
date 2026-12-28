//! The plugin's side of Ruvi's plugin protocol: answers `initialize`, and runs
//! each command on a thread of its own, so Ruvi never waits for GitHub.

use std::io::{self, BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use ruvi_plugin_sdk::framing::{read_message, write_message};
use ruvi_plugin_sdk::host::{Host, HostError};
use ruvi_plugin_sdk::protocol::{
    BrowserOpenParams, BrowserOpenResult, CommandRunParams, INVALID_PARAMS, InitializeParams,
    InitializeResult, Level, METHOD_NOT_FOUND, MessageParams, PROTOCOL_VERSION, UiKeyParams,
    ViewRef, methods,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::account::{self, Account};
use crate::config;
use crate::curl::{CURL, Curl};
use crate::github::GitHub;
use crate::sign_in::{Event, Session};
use crate::store::Store;

/// Most messages to Ruvi that wait to be written.
const MAX_PENDING_MESSAGES: usize = 64;
/// GitHub's shortest time between two questions of a sign-in.
const PACE: Duration = Duration::from_secs(5);
/// Where the user removes the access that `:github sign-out` can't.
const ACCESS_PAGE: &str = "https://github.com/settings/apps/authorizations";

/// Runs the plugin on stdin and stdout until Ruvi says `exit` or goes away.
pub fn run() -> io::Result<()> {
    let (sender, messages) = mpsc::sync_channel(MAX_PENDING_MESSAGES);
    let writer = thread::spawn(move || {
        let mut out = io::stdout().lock();
        // `null` is how `Host::close` ends it.
        for message in messages
            .iter()
            .take_while(|message: &Value| !message.is_null())
        {
            if write_message(&mut out, &message).is_err() {
                break;
            }
        }
    });
    let host = Host::new(sender);
    let curl = Curl::new(PathBuf::from(CURL), std::env::var("HTTPS_PROXY").ok());
    let result = serve(&mut BufReader::new(io::stdin().lock()), &host, curl, PACE);
    host.close();
    let _ = writer.join();
    result
}

/// The message loop, over any input, output and `curl` (the tests use this).
pub fn serve<R: BufRead>(input: &mut R, host: &Host, curl: Curl, pace: Duration) -> io::Result<()> {
    // Ruvi says where to keep things first of all.
    let Some(first) = read_message(input)? else {
        return Ok(());
    };
    let start = params::<InitializeParams>(&first).filter(|start| {
        first["method"] == methods::INITIALIZE && start.protocol_version == PROTOCOL_VERSION
    });
    let start = start.ok_or_else(|| io::Error::other("this Ruvi speaks another protocol"))?;
    let plugin = Arc::new(Plugin {
        host: host.clone(),
        github: GitHub::new(curl),
        store: Store::new(start.data_dir),
        client_id: config::client_id(&start.config),
        pace,
        signing_in: Mutex::new(None),
    });
    let answer = InitializeResult {
        protocol_version: PROTOCOL_VERSION,
        subscribe: Vec::new(),
    };
    host.respond(&first["id"], Ok(json!(answer)));
    while let Some(message) = read_message(input)? {
        if !plugin.handle(&message) {
            break;
        }
    }
    Ok(())
}

type Job = Box<dyn FnOnce() + Send>;

struct Plugin {
    host: Host,
    github: GitHub,
    store: Store,
    /// Or what is wrong with it.
    client_id: Result<String, String>,
    pace: Duration,
    /// The sign-in that waits for the user, if any.
    signing_in: Mutex<Option<Sender<Event>>>,
}

impl Plugin {
    /// Handles one message from Ruvi, without waiting for anything. Answers
    /// `false` on `exit`.
    fn handle(self: &Arc<Self>, message: &Value) -> bool {
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            self.host.complete(message);
            return true;
        };
        match method {
            methods::COMMAND_RUN => {
                let (answer, job) = match self.command(message) {
                    Ok(job) => (Ok(Value::Null), Some(job)),
                    Err(err) => (Err(err), None),
                };
                self.host.respond(&message["id"], answer);
                job.map(thread::spawn);
            }
            methods::UI_KEY => {
                if let Some(key) = params::<UiKeyParams>(message) {
                    self.tell(Event::Key(key.view, key.action));
                }
            }
            methods::UI_CLOSED => {
                if let Some(closed) = params::<ViewRef>(message) {
                    self.tell(Event::Closed(closed.view));
                }
            }
            methods::SHUTDOWN => {
                *self.signing_in() = None;
                self.host.respond(&message["id"], Ok(Value::Null));
            }
            methods::EXIT => return false,
            _ => {
                if let Some(id) = message.get("id") {
                    let error = HostError {
                        code: METHOD_NOT_FOUND,
                        message: "method not found".to_owned(),
                    };
                    self.host.respond(id, Err(error));
                }
            }
        }
        true
    }

    /// What `:github <word>` does, to run on a thread. Ruvi shows an error.
    fn command(self: &Arc<Self>, message: &Value) -> Result<Job, HostError> {
        let refused = |message: &str| HostError {
            code: INVALID_PARAMS,
            message: message.to_owned(),
        };
        let run = params::<CommandRunParams>(message);
        let client_id = || self.client_id.clone().map_err(|err| refused(&err));
        let plugin = Arc::clone(self);
        match run.as_ref().map_or("", |run| run.args.as_str()) {
            "sign-in" => {
                let client_id = client_id()?;
                Ok(Box::new(move || plugin.sign_in(&client_id)))
            }
            "sign-out" => Ok(Box::new(move || plugin.sign_out())),
            "status" => {
                let client_id = client_id()?;
                Ok(Box::new(move || plugin.status(&client_id)))
            }
            _ => Err(refused("use :github sign-in, sign-out or status")),
        }
    }

    fn sign_in(&self, client_id: &str) {
        let (sender, events) = mpsc::channel();
        {
            let mut signing_in = self.signing_in();
            if signing_in.is_some() {
                drop(signing_in);
                say(
                    &self.host,
                    Level::Info,
                    "A sign-in to GitHub is already open",
                );
                return;
            }
            *signing_in = Some(sender);
        }
        let session = Session {
            host: &self.host,
            github: &self.github,
            store: &self.store,
            client_id,
            pace: self.pace,
            events,
        };
        let result = session.run();
        *self.signing_in() = None;
        match result {
            Ok(Some(account)) => self.say_who(&account),
            Ok(None) => {}
            Err(err) => say(&self.host, Level::Error, &format!("GitHub sign-in: {err}")),
        }
    }

    fn status(&self, client_id: &str) {
        let checked = self.store.lock().map_err(account::Error::from);
        let checked = checked
            .and_then(|locked| account::check(&locked, &self.github, client_id, account::now()));
        match checked {
            Ok(account) => self.say_who(&account),
            Err(err) => say(&self.host, Level::Warn, &format!("GitHub: {err}")),
        }
    }

    fn sign_out(&self) {
        let deleted = self.store.lock().and_then(|locked| {
            let kept = locked.load()?;
            locked.delete()?;
            Ok(kept.is_some())
        });
        match deleted {
            Ok(true) => {
                say(
                    &self.host,
                    Level::Info,
                    "Signed out here. To remove the access on GitHub too, revoke it on its page",
                );
                open_page(&self.host, ACCESS_PAGE);
            }
            Ok(false) => say(&self.host, Level::Info, "GitHub: not signed in"),
            Err(err) => {
                let err = account::Error::from(err);
                say(&self.host, Level::Error, &format!("GitHub: {err}"));
            }
        }
    }

    fn say_who(&self, account: &Account) {
        let login = &account.login;
        if account.installations == 0 {
            let message = format!(
                "Signed in to GitHub as {login}, but the App is in no repository: \
                 install it from github.com/settings/apps"
            );
            say(&self.host, Level::Warn, &message);
        } else {
            let message = format!("Signed in to GitHub as {login}");
            say(&self.host, Level::Info, &message);
        }
    }

    fn tell(&self, event: Event) {
        if let Some(session) = self.signing_in().as_ref() {
            // Nobody listens any more when the sign-in just ended.
            let _ = session.send(event);
        }
    }

    fn signing_in(&self) -> MutexGuard<'_, Option<Sender<Event>>> {
        self.signing_in
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Has Ruvi ask the user to open a page, and waits for the answer.
pub fn open_page(host: &Host, url: &str) {
    let page = BrowserOpenParams {
        url: url.to_owned(),
    };
    let opened: Result<BrowserOpenResult, HostError> = host.request(methods::BROWSER_OPEN, &page);
    if let Err(err) = opened {
        let message = format!("couldn't open {url}: {}", err.message);
        say(host, Level::Warn, &message);
    }
}

fn say(host: &Host, level: Level, message: &str) {
    let message = MessageParams {
        message: message.to_owned(),
        level,
    };
    // Without an answer Ruvi is gone, and nobody would read more.
    let _: Result<Value, HostError> = host.request(methods::UI_NOTIFY, &message);
}

fn params<T: DeserializeOwned>(message: &Value) -> Option<T> {
    T::deserialize(message.get("params")?).ok()
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
