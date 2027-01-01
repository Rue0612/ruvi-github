//! Opening a pull request, saying how one stands and commenting on one, from Ruvi's question to
//! the answer.

use super::*;

const MADE: &str = r#"{"number":7}"#;

fn ask(ruvi: &mut Ruvi, method: &str, branch: &str) -> Value {
    ruvi.send(
        &json!({ "jsonrpc": "2.0", "id": 8, "method": method, "params": {
        "repository": "o/r", "base": "main", "branch": branch, "commit": "0",
        "title": "T", "body": "B" } }),
    );
    let answer = ruvi.read();
    assert_eq!(answer["id"], 8);
    answer
}

/// Each use of the sign-in checks the App again (decision 0001).
#[test]
fn a_sign_in_is_checked_then_opens_the_pull_request() {
    let answers = [(200, INSTALLED), (403, NO_KEYS), (200, "[]"), (201, MADE)];
    let mut ruvi = Ruvi::start(FakeCurl::new(&answers));
    ruvi.keep(&kept_today());
    let answer = ask(&mut ruvi, "pull-request/open", "ruvi/a");
    assert_eq!(answer["result"], json!({ "number": 7 }));
    assert!(ruvi.fake.got(4, "stdin").contains("Bearer ghu_old"));
    ruvi.stop();
}

#[test]
fn without_a_sign_in_nothing_is_sent_and_the_command_is_named() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, "[]")]));
    let answer = ask(&mut ruvi, "pull-request/open", "ruvi/a");
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains(":github sign-in"), "{message}");
    assert_eq!(ruvi.fake.calls(), 0);
    ruvi.stop();
}

#[test]
fn an_app_that_may_push_opens_nothing() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, TOO_POWERFUL)]));
    ruvi.keep(&kept_today());
    let answer = ask(&mut ruvi, "pull-request/open", "ruvi/a");
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("signed out: the App may"), "{message}");
    assert_eq!(ruvi.kept(), None);
    assert_eq!(ruvi.fake.calls(), 1);
    ruvi.stop();
}

/// A public repository tells anyone.
#[test]
fn the_state_needs_no_sign_in() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, "[]")]));
    let answer = ask(&mut ruvi, "pull-request/state", "ruvi/a");
    assert_eq!(answer["result"], json!({ "state": "none" }));
    assert!(!ruvi.fake.got(1, "stdin").contains("Authorization"));
    ruvi.stop();
}

#[test]
fn a_strange_branch_is_never_asked_for() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, "[]")]));
    ruvi.keep(&kept_today());
    for method in ["pull-request/open", "pull-request/state"] {
        let answer = ask(&mut ruvi, method, "main&state=open");
        assert_eq!(answer["error"]["code"], INVALID_PARAMS);
    }
    assert_eq!(ruvi.fake.calls(), 0);
    ruvi.stop();
}

fn comment(ruvi: &mut Ruvi, repository: &str) -> Value {
    ruvi.send(
        &json!({ "jsonrpc": "2.0", "id": 9, "method": "pull-request/comment", "params": {
        "repository": repository, "number": 7, "body": "Notes" } }),
    );
    let answer = ruvi.read();
    assert_eq!(answer["id"], 9);
    answer
}

#[test]
fn a_sign_in_is_checked_then_the_comment_is_sent() {
    let made = r#"{"id":99}"#;
    let answers = [(200, INSTALLED), (403, NO_KEYS), (201, made)];
    let mut ruvi = Ruvi::start(FakeCurl::new(&answers));
    ruvi.keep(&kept_today());
    assert_eq!(
        comment(&mut ruvi, "o/r")["result"],
        json!({ "comment": 99 })
    );
    assert_eq!(ruvi.fake.sent(3), json!({ "body": "Notes" }));
    ruvi.stop();
}

#[test]
fn no_comment_without_a_sign_in_or_a_real_repository() {
    let mut ruvi = Ruvi::start(FakeCurl::new(&[(200, "[]")]));
    let answer = comment(&mut ruvi, "o/r");
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains(":github sign-in"), "{message}");
    ruvi.keep(&kept_today());
    let answer = comment(&mut ruvi, "o/r/../x");
    assert_eq!(answer["error"]["code"], INVALID_PARAMS);
    assert_eq!(ruvi.fake.calls(), 0);
    ruvi.stop();
}
