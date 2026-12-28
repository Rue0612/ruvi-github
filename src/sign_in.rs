//! `:github sign-in`: shows a code, waits until the user typed it on GitHub's
//! page, and keeps the sign-in once the App passed the check.

use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use ruvi_plugin_sdk::host::{Host, HostError};
use ruvi_plugin_sdk::protocol::{UiOpenResult, UiUpdateParams, ViewId, ViewRef, methods};
use serde_json::Value;

use crate::account;
use crate::curl::Failure;
use crate::github::{DeviceCode, Error, GitHub, Poll, Tokens};
use crate::plugin::open_page;
use crate::store::{Locked, Store};
use crate::view;

/// Where the user types the code. Never the address from GitHub's answer.
const DEVICE_PAGE: &str = "https://github.com/login/device";
/// Longest wait for the user, whatever GitHub says.
const MAX_WAIT: Duration = Duration::from_secs(15 * 60);
/// Longest time between two questions.
const MAX_PACE: Duration = Duration::from_secs(60);
/// What GitHub wants added when asked too soon.
const SLOW_DOWN: Duration = Duration::from_secs(5);

/// What the user did in the window.
pub enum Event {
    Key(ViewId, String),
    Closed(ViewId),
}

/// One sign-in, on a thread of its own.
pub struct Session<'a> {
    pub host: &'a Host,
    pub github: &'a GitHub,
    pub store: &'a Store,
    pub client_id: &'a str,
    /// Shortest time between two questions.
    pub pace: Duration,
    pub events: Receiver<Event>,
}

impl Session<'_> {
    /// Answers who signed in, or `None` when the user closed the window.
    pub fn run(&self) -> Result<Option<String>, String> {
        let sign_outs = self
            .free_place(&self.lock()?)
            .map_err(|err| err.to_string())?;
        let code = self
            .github
            .device_code(self.client_id)
            .map_err(|err| err.to_string())?;
        let window = view::waiting(&code.user_code, false);
        let opened: UiOpenResult = self
            .host
            .request(methods::UI_OPEN, &window)
            .map_err(|err| err.message)?;
        let result = match self.wait(&code, opened.view) {
            Ok(None) => return Ok(None),
            Ok(Some(tokens)) => self.finish(tokens, opened.view, sign_outs),
            Err(err) => Err(err.to_string()),
        };
        if !matches!(result, Ok(None)) {
            // It fails when the user closed the window just now.
            let _: Result<Value, HostError> = self
                .host
                .request(methods::UI_CLOSE, &ViewRef { view: opened.view });
        }
        result
    }

    /// Asks GitHub again and again, until the user typed the code. `None`
    /// when they closed the window.
    fn wait(&self, code: &DeviceCode, view: ViewId) -> Result<Option<Tokens>, Error> {
        let ends = Instant::now() + MAX_WAIT.min(Duration::from_secs(code.expires_in));
        let mut pace = Duration::from_secs(code.interval).clamp(self.pace, MAX_PACE);
        let mut next = Instant::now() + pace;
        let mut lost = false;
        loop {
            let left = next.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(Event::Key(from, action)) if from == view && action == view::OPEN_PAGE => {
                    let host = self.host.clone();
                    // Ruvi answers when the user does; GitHub is asked
                    // meanwhile.
                    std::thread::spawn(move || open_page(&host, DEVICE_PAGE));
                    continue;
                }
                Ok(Event::Closed(from)) if from == view => return Ok(None),
                Ok(_) => continue,
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() >= ends {
                return Err(Error::CodeExpired);
            }
            let failed = match self.github.poll(self.client_id, &code.device) {
                Ok(Poll::Done(tokens)) => return Ok(Some(tokens)),
                Ok(Poll::Waiting) => false,
                Ok(Poll::SlowDown) => {
                    pace = (pace + SLOW_DOWN).min(MAX_PACE);
                    false
                }
                Err(Error::Network(Failure::Unreachable)) => true,
                Err(err) => return Err(err),
            };
            if failed != lost {
                lost = failed;
                self.update(code, view, lost);
            }
            next = Instant::now() + pace;
        }
    }

    fn update(&self, code: &DeviceCode, view: ViewId, lost: bool) {
        let content = view::waiting(&code.user_code, lost);
        // It fails when the window is gone, which comes as an event too.
        let _: Result<Value, HostError> = self
            .host
            .request(methods::UI_UPDATE, &UiUpdateParams { view, content });
    }

    /// Keeps the tokens, but only of an App that may do nothing more than it
    /// should, and only while the user still wants them.
    fn finish(
        &self,
        tokens: Tokens,
        view: ViewId,
        sign_outs: u64,
    ) -> Result<Option<String>, String> {
        account::allowed(self.github, &tokens.access).map_err(|err| err.to_string())?;
        let login = self.github.login(&tokens.access);
        let login = login.map_err(|err| err.to_string())?;
        // Another window can hold the lock for long, so what follows looks at
        // how things are once it is free.
        let locked = self.lock()?;
        if self.is_closed(view) {
            return Ok(None);
        }
        if self.free_place(&locked).map_err(|err| err.to_string())? != sign_outs {
            return Err("you signed out in another window meanwhile".to_owned());
        }
        let kept = account::sign_in(self.client_id, login, tokens, account::now());
        locked.save(&kept).map_err(disk)?;
        Ok(Some(kept.login))
    }

    fn lock(&self) -> Result<Locked, String> {
        self.store.lock().map_err(disk)
    }

    /// Checks that no sign-in would be replaced. Answers how many were
    /// deleted so far.
    fn free_place(&self, locked: &Locked) -> Result<u64, account::Error> {
        match account::usable(locked.load()?, self.client_id, account::now()) {
            Err(account::Error::SignedOut) => Ok(locked.sign_outs()?),
            Err(err) => Err(err),
            Ok(kept) => Err(account::Error::SignedIn(kept.login)),
        }
    }

    /// Whether the user closed the window, or Ruvi is ending the plugin.
    fn is_closed(&self, view: ViewId) -> bool {
        loop {
            match self.events.try_recv() {
                Ok(Event::Closed(from)) if from == view => return true,
                Ok(_) => {}
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => return true,
            }
        }
    }
}

fn disk(err: io::Error) -> String {
    account::Error::Disk(err).to_string()
}
