//! Listing the pull requests, from the command to the answer.

use super::*;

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

/// No token is used after a sign-out in another window: it waits.
#[test]
fn a_sign_out_waits_for_a_list_that_uses_the_token() {
    let answers = [(200, INSTALLED), (403, NO_KEYS), (200, ONE_PULL)];
    let mut ruvi = Ruvi::start(FakeCurl::new(&answers).hold(3));
    ruvi.keep(&kept_today());
    ruvi.send(
        &json!({ "jsonrpc": "2.0", "id": 8, "method": "pull-request/list",
        "params": { "repository": "o/r" } }),
    );
    while ruvi.fake.calls() < 3 {
        thread::sleep(Duration::from_millis(5));
    }
    let store = Store::new(ruvi.data.path().to_path_buf());
    let sign_out = thread::spawn(move || store.lock().unwrap().delete().unwrap());
    thread::sleep(Duration::from_millis(100));
    assert!(!sign_out.is_finished());
    ruvi.fake.let_go(3);
    sign_out.join().unwrap();
    assert_eq!(ruvi.read()["result"]["signedIn"], true);
    ruvi.stop();
}
