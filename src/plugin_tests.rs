use std::io::{BufReader, PipeWriter, pipe};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread::JoinHandle;

use ruvi_plugin_sdk::framing::write_message;
use serde_json::json;

use super::*;
use crate::store::{Locked, SignIn};
use crate::testing::{
    CLIENT, Dir, FakeCurl, INSTALLED, NO_KEYS, NOT_INSTALLED, TOKENS, TOO_POWERFUL, USER, signed_in,
};

const CODE: &str =
    r#"{"device_code":"dev1","user_code":"WDJB-MJHT","expires_in":900,"interval":0}"#;
const PENDING: &str = r#"{"error":"authorization_pending"}"#;
const PATIENCE: Duration = Duration::from_secs(10);

/// Plays Ruvi: the plugin runs in a thread, with the stand-in `curl`.
struct Ruvi {
    input: PipeWriter,
    output: Receiver<Value>,
    plugin: JoinHandle<io::Result<()>>,
    fake: FakeCurl,
    data: Dir,
}

impl Ruvi {
    fn start(fake: FakeCurl) -> Self {
        Self::with_config(fake, &json!({ "client_id": CLIENT }))
    }

    fn with_config(fake: FakeCurl, config: &Value) -> Self {
        let (reader, input) = pipe().unwrap();
        let (sender, output) = sync_channel(64);
        let curl = fake.curl();
        let plugin = thread::spawn(move || {
            let pace = Duration::from_millis(30);
            serve(&mut BufReader::new(reader), &Host::new(sender), curl, pace)
        });
        let data = Dir::new();
        let mut ruvi = Self {
            input,
            output,
            plugin,
            fake,
            data,
        };
        ruvi.send(
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": 1, "ruviVersion": "0.1.0", "name": "ruvi-github",
            "granted": ["ui"], "dataDir": ruvi.data.path(), "config": config } }),
        );
        assert_eq!(ruvi.read()["result"]["protocolVersion"], 1);
        ruvi.send(&json!({ "jsonrpc": "2.0", "method": "initialized" }));
        ruvi
    }

    fn send(&mut self, message: &Value) {
        write_message(&mut self.input, message).unwrap();
    }

    fn read(&self) -> Value {
        self.output.recv_timeout(PATIENCE).unwrap()
    }

    /// The next call of this method, answered with `result`.
    fn answer(&mut self, method: &str, result: &Value) -> Value {
        let call = self.read();
        assert_eq!(call["method"], method, "{call}");
        self.send(&json!({ "jsonrpc": "2.0", "id": call["id"], "result": result }));
        call["params"].clone()
    }

    fn run(&mut self, args: &str) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": 7, "method": "command/run",
            "params": { "name": "Github", "args": args } }));
        self.read()
    }

    fn message(&mut self) -> String {
        let params = self.answer("ui/notify", &Value::Null);
        params["message"].as_str().unwrap().to_owned()
    }

    fn notify(&mut self, method: &str, params: &Value) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    fn kept(&self) -> Option<SignIn> {
        self.store().lock().unwrap().load().unwrap()
    }

    fn store(&self) -> Store {
        Store::new(PathBuf::from(self.data.path()))
    }

    fn keep(&self, sign_in: &SignIn) {
        self.store().lock().unwrap().save(sign_in).unwrap();
    }

    /// Nothing more comes before the answer to `shutdown`.
    fn stop(mut self) {
        self.send(&json!({ "jsonrpc": "2.0", "id": 9, "method": "shutdown" }));
        assert_eq!(self.read()["id"], 9);
        self.send(&json!({ "jsonrpc": "2.0", "method": "exit" }));
        self.plugin.join().unwrap().unwrap();
    }
}

const ONE_PULL: &str = r#"[{"number":426,"title":"T","body":null,"user":{"login":"a","type":"User"},"draft":false,"updated_at":"2026-12-29T03:44:05Z","head":{"sha":"0"},"base":{"ref":"main"}}]"#;

/// A sign-in with tokens that are good today, not at the tests' `NOW`.
fn kept_today() -> SignIn {
    SignIn {
        access_ends: account::now() + 3600,
        refresh_ends: account::now() + 100_000,
        ..signed_in()
    }
}

fn text(view: &Value) -> String {
    let lines = view["lines"].as_array().unwrap().iter();
    lines
        .map(|line| {
            let spans = line.as_array().unwrap().iter();
            spans
                .map(|s| s["text"].as_str().unwrap())
                .collect::<String>()
                + "\n"
        })
        .collect()
}

#[test]
fn signing_in_shows_the_code_then_keeps_the_sign_in() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[
        (200, CODE),
        (200, PENDING),
        (200, TOKENS),
        (200, INSTALLED),
        (403, NO_KEYS),
        (200, USER),
    ]));
    assert_eq!(ruvi.run("sign-in")["result"], Value::Null);
    let view = ruvi.answer("ui/open", &json!({ "view": 3 }));
    let shown = text(&view);
    assert!(shown.contains("WDJB-MJHT"), "{shown}");
    assert!(shown.contains("github.com/login/device"));
    assert!(!shown.contains("dev1"));
    assert_eq!(ruvi.answer("ui/close", &Value::Null)["view"], 3);
    assert_eq!(ruvi.message(), "Signed in to GitHub as octocat");
    let kept = ruvi.kept().unwrap();
    assert_eq!(
        (kept.client_id.as_str(), kept.login.as_str()),
        (CLIENT, "octocat")
    );
    assert_eq!(kept.access.expose(), "ghu_new");
    ruvi.stop();
}

#[test]
fn the_page_opens_only_with_the_key_and_is_always_githubs() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, CODE), (200, PENDING)]));
    ruvi.run("sign-in");
    ruvi.answer("ui/open", &json!({ "view": 3 }));
    ruvi.notify("ui/key", &json!({ "view": 3, "action": "open" }));
    let page = ruvi.answer("browser/open", &json!({ "opened": true }));
    assert_eq!(page["url"], "https://github.com/login/device");
    ruvi.stop();
}

#[test]
fn closing_the_window_stops_the_sign_in() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, CODE), (200, PENDING)]));
    ruvi.run("sign-in");
    ruvi.answer("ui/open", &json!({ "view": 3 }));
    ruvi.notify("ui/closed", &json!({ "view": 3 }));
    // The sign-in is over when another one can start. That one fails, because
    // the stand-in has no second code.
    let started = (0..200).any(|_| {
        thread::sleep(Duration::from_millis(5));
        ruvi.run("sign-in");
        ruvi.message() != "A sign-in to GitHub is already open"
    });
    assert!(started, "the first sign-in went on");
    assert_eq!(ruvi.kept(), None);
    ruvi.stop();
}

#[test]
fn one_sign_in_at_a_time() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, CODE), (200, PENDING)]));
    ruvi.run("sign-in");
    ruvi.answer("ui/open", &json!({ "view": 3 }));
    ruvi.run("sign-in");
    assert_eq!(ruvi.message(), "A sign-in to GitHub is already open");
    ruvi.stop();
}

#[test]
fn an_app_that_may_push_is_refused_and_nothing_is_kept() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[
        (200, CODE),
        (200, TOKENS),
        (200, TOO_POWERFUL),
    ]));
    ruvi.run("sign-in");
    ruvi.answer("ui/open", &json!({ "view": 3 }));
    ruvi.answer("ui/close", &Value::Null);
    let message = ruvi.message();
    assert!(message.contains("Remove from it: contents"), "{message}");
    assert_eq!(ruvi.kept(), None);
    ruvi.stop();
}

#[test]
fn a_lost_connection_is_shown_and_the_sign_in_goes_on() {
    let fake = FakeCurl::new(&[
        (200, CODE),
        (200, "{}"),
        (200, TOKENS),
        (200, INSTALLED),
        (403, NO_KEYS),
        (200, USER),
    ]);
    let mut ruvi = Ruvi::start(fake.fail(2, 7));
    ruvi.run("sign-in");
    ruvi.answer("ui/open", &json!({ "view": 3 }));
    let view = ruvi.answer("ui/update", &Value::Null);
    assert!(text(&view).contains("Can't reach GitHub"));
    ruvi.answer("ui/close", &Value::Null);
    assert_eq!(ruvi.message(), "Signed in to GitHub as octocat");
    ruvi.stop();
}

#[test]
fn an_app_that_is_not_installed_cannot_be_checked_and_is_not_kept() {
    let answers = [(200, CODE), (200, TOKENS), (200, NOT_INSTALLED)];
    let mut ruvi = Ruvi::start(FakeCurl::new(&answers));
    ruvi.run("sign-in");
    ruvi.answer("ui/open", &json!({ "view": 3 }));
    ruvi.answer("ui/close", &Value::Null);
    let message = ruvi.message();
    assert!(message.contains("install the App"), "{message}");
    assert_eq!(ruvi.kept(), None);
    ruvi.stop();
}

/// Lets a sign-in get as far as saving, and no further.
fn stuck_at_saving(ruvi: &mut Ruvi) -> Locked {
    ruvi.run("sign-in");
    ruvi.answer("ui/open", &json!({ "view": 3 }));
    let locked = ruvi.store().lock().unwrap();
    let asked = (0..400).any(|_| {
        thread::sleep(Duration::from_millis(5));
        ruvi.fake.calls() == 5
    });
    assert!(asked, "the sign-in didn't get to its last question");
    locked
}

const WHOLE_SIGN_IN: [(u16, &str); 5] = [
    (200, CODE),
    (200, TOKENS),
    (200, INSTALLED),
    (403, NO_KEYS),
    (200, USER),
];

#[test]
fn closing_the_window_counts_until_the_sign_in_is_saved() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&WHOLE_SIGN_IN));
    let locked = stuck_at_saving(&mut ruvi);
    ruvi.notify("ui/closed", &json!({ "view": 3 }));
    // Answered in order, so the plugin has seen the closed window by then.
    assert!(ruvi.run("nothing")["error"].is_object());
    drop(locked);
    ruvi.run("status");
    let message = ruvi.message();
    assert!(message.contains("not signed in"), "{message}");
    ruvi.stop();
}

#[test]
fn a_sign_out_in_another_window_wins_over_a_sign_in_that_waits() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&WHOLE_SIGN_IN));
    let locked = stuck_at_saving(&mut ruvi);
    locked.delete().unwrap();
    drop(locked);
    ruvi.answer("ui/close", &Value::Null);
    let message = ruvi.message();
    assert!(message.contains("another window"), "{message}");
    assert_eq!(ruvi.kept(), None);
    ruvi.stop();
}

#[test]
fn a_sign_in_never_replaces_one_from_another_window() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&WHOLE_SIGN_IN));
    let locked = stuck_at_saving(&mut ruvi);
    locked.save(&kept_today()).unwrap();
    drop(locked);
    ruvi.answer("ui/close", &Value::Null);
    let message = ruvi.message();
    assert!(message.contains("already signed in"), "{message}");
    assert_eq!(ruvi.kept(), Some(kept_today()));
    ruvi.stop();
}

#[test]
fn a_sign_in_of_another_app_is_named_as_long_as_it_is_kept() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[]));
    ruvi.keep(&SignIn {
        client_id: "Iv23other".to_owned(),
        ..kept_today()
    });
    for command in ["status", "sign-in"] {
        ruvi.run(command);
        let message = ruvi.message();
        assert!(message.contains("another App"), "{message}");
    }
    assert_eq!(ruvi.fake.calls(), 0);
    ruvi.stop();
}

#[test]
fn signing_out_deletes_a_file_that_cannot_be_read() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[]));
    let file = ruvi.data.path().join("sign-in.json");
    std::os::unix::fs::symlink("sign-in.json", &file).unwrap();
    ruvi.run("sign-out");
    assert!(ruvi.message().contains("Signed out"));
    assert!(file.symlink_metadata().is_err());
    ruvi.stop();
}

#[test]
fn a_second_sign_in_asks_to_sign_out_first() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, CODE)]));
    ruvi.keep(&kept_today());
    ruvi.run("sign-in");
    let message = ruvi.message();
    assert!(
        message.contains("already signed in as octocat"),
        "{message}"
    );
    assert_eq!(ruvi.fake.calls(), 0);
    ruvi.stop();
}

#[test]
fn signing_out_deletes_the_file_and_shows_where_to_remove_the_access() {
    // It works without a `client_id`, too.
    let mut ruvi = Ruvi::with_config(FakeCurl::new(&[]), &json!({}));
    ruvi.keep(&kept_today());
    ruvi.run("sign-out");
    assert!(ruvi.message().contains("Signed out"));
    let page = ruvi.answer("browser/open", &json!({ "opened": false }));
    assert_eq!(
        page["url"],
        "https://github.com/settings/apps/authorizations"
    );
    assert_eq!(ruvi.kept(), None);
    ruvi.run("sign-out");
    assert!(ruvi.message().contains("not signed in"));
    ruvi.stop();
}

#[test]
fn status_says_who_is_signed_in() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, INSTALLED), (403, NO_KEYS)]));
    ruvi.run("status");
    assert!(ruvi.message().contains("run :github sign-in"));
    ruvi.keep(&kept_today());
    ruvi.run("status");
    assert_eq!(ruvi.message(), "Signed in to GitHub as octocat");
    ruvi.stop();
}

#[test]
fn a_wrong_word_or_config_is_answered_as_an_error() {
    let mut ruvi = Ruvi::with_config(FakeCurl::new(&[]), &json!({}));
    let error = |answer: Value| answer["error"]["message"].as_str().unwrap().to_owned();
    for args in ["", "push", "sign-in now"] {
        assert!(error(ruvi.run(args)).contains("pulls, sign-in, sign-out or status"));
    }
    assert!(error(ruvi.run("sign-in")).contains("set client_id"));
    ruvi.stop();
}

#[test]
fn a_call_the_plugin_does_not_know_is_refused() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[]));
    ruvi.send(&json!({ "jsonrpc": "2.0", "id": 5, "method": "pull-request/merge" }));
    assert_eq!(ruvi.read()["error"]["code"], METHOD_NOT_FOUND);
    ruvi.stop();
}

/// Ruvi's question for the list of `repository`, and the answer.
fn list(ruvi: &mut Ruvi, repository: &str) -> Value {
    ruvi.send(
        &json!({ "jsonrpc": "2.0", "id": 8, "method": "pull-request/list",
        "params": { "repository": repository } }),
    );
    let answer = ruvi.read();
    assert_eq!(answer["id"], 8);
    answer
}

/// The command only has Ruvi show the list; the project's name comes back.
#[test]
fn the_list_needs_no_app_and_no_sign_in() {
    let mut ruvi = Ruvi::with_config(FakeCurl::new(&[(200, ONE_PULL)]), &json!({}));
    assert_eq!(ruvi.run("pulls")["result"], Value::Null);
    ruvi.answer("pull-request/browse", &Value::Null);
    let answer = list(&mut ruvi, "o/r");
    assert_eq!(answer["result"]["pulls"][0]["number"], 426);
    assert_eq!(answer["result"]["signedIn"], false);
    assert_eq!(ruvi.fake.calls(), 1);
    assert!(ruvi.fake.got(1, "stdin").contains("/repos/o/r/pulls?"));
    ruvi.stop();
}

/// Each use of the sign-in checks the App again (decision 0001).
#[test]
fn a_sign_in_is_checked_then_used_for_the_list() {
    let answers = [(200, INSTALLED), (403, NO_KEYS), (200, ONE_PULL)];
    let mut ruvi = Ruvi::start(FakeCurl::new(&answers));
    ruvi.keep(&kept_today());
    assert_eq!(list(&mut ruvi, "o/r")["result"]["signedIn"], true);
    assert!(ruvi.fake.got(3, "stdin").contains("Bearer ghu_old"));
    ruvi.stop();
}

#[test]
fn an_app_that_may_push_gets_no_list() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, TOO_POWERFUL)]));
    ruvi.keep(&kept_today());
    let answer = list(&mut ruvi, "o/r");
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("signed out: the App may"), "{message}");
    assert_eq!(ruvi.kept(), None);
    assert_eq!(ruvi.fake.calls(), 1);
    ruvi.stop();
}

/// A sign-in that this App can't use is no reason to show nothing.
#[test]
fn a_sign_in_of_another_app_is_left_out_of_the_list() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, ONE_PULL)]));
    ruvi.keep(&SignIn {
        client_id: "Iv23other".to_owned(),
        ..kept_today()
    });
    assert_eq!(list(&mut ruvi, "o/r")["result"]["signedIn"], false);
    assert!(!ruvi.fake.got(1, "stdin").contains("Authorization"));
    ruvi.stop();
}

#[test]
fn a_strange_repository_is_never_asked_for() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, ONE_PULL)]));
    assert_eq!(list(&mut ruvi, "o/r/../x")["error"]["code"], INVALID_PARAMS);
    assert_eq!(ruvi.fake.calls(), 0);
    ruvi.stop();
}

#[test]
fn an_older_ruvi_says_why_it_shows_no_list() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[]));
    ruvi.run("pulls");
    let call = ruvi.read();
    let error = json!({ "code": METHOD_NOT_FOUND, "message": "no such method" });
    ruvi.send(&json!({ "jsonrpc": "2.0", "id": call["id"], "error": error }));
    let message = ruvi.message();
    assert!(message.contains("no such method"), "{message}");
    ruvi.stop();
}
