use serde_json::json;

use super::*;
use crate::testing::{FakeCurl, secret};

fn repository() -> Repository {
    Repository::new("o/r").unwrap()
}

/// A pull request as GitHub lists it, with some of what isn't used.
fn pull(number: u32) -> serde_json::Value {
    json!({
        "number": number,
        "state": "open",
        "title": "Show inlay hints",
        "body": "Why\r\n",
        "user": { "login": "Rue0612", "type": "User" },
        "draft": false,
        "updated_at": "2026-12-29T03:44:05Z",
        "head": { "ref": "hints", "sha": "e3bae2b" },
        "base": { "ref": "main", "sha": "0123" },
    })
}

fn list(answer: (u16, &serde_json::Value)) -> Result<PullRequestListResult, Error> {
    let fake = FakeCurl::new(&[(answer.0, &answer.1.to_string())]);
    GitHub::new(fake.curl()).pulls(&repository(), None)
}

#[test]
fn the_open_pull_requests_are_read() {
    let mut bot = pull(2);
    bot["user"] = json!({ "login": "dependabot[bot]", "type": "Bot" });
    bot["draft"] = json!(true);
    bot["body"] = json!(null);
    // GitHub has no author for an account that was deleted.
    let mut ghost = pull(3);
    ghost["user"] = json!(null);
    let read = list((200, &json!([pull(426), bot, ghost]))).unwrap();
    let expected = PullRequestInfo {
        number: 426,
        title: "Show inlay hints".to_owned(),
        body: "Why\r\n".to_owned(),
        author: "Rue0612".to_owned(),
        bot: false,
        base: "main".to_owned(),
        commit: "e3bae2b".to_owned(),
        draft: false,
        updated_at: 1_798_515_845,
    };
    assert_eq!(read.pulls[0], expected);
    assert!(read.pulls[1].bot && read.pulls[1].draft && read.pulls[1].body.is_empty());
    assert_eq!(read.pulls[2].author, "ghost");
    assert!(!read.signed_in && !read.more);
}

#[test]
fn a_token_is_used_when_there_is_one() {
    let fake = FakeCurl::new(&[(200, "[]")]);
    let github = GitHub::new(fake.curl());
    let read = github
        .pulls(&repository(), Some(&secret("ghu_abc")))
        .unwrap();
    assert!(read.signed_in);
    assert!(fake.got(1, "stdin").contains("Bearer ghu_abc"));
}

#[test]
fn a_full_page_may_have_more_behind_it() {
    let page: Vec<_> = (1..=100).map(pull).collect();
    assert!(list((200, &json!(page))).unwrap().more);
}

/// Ruvi takes 8 MiB in a message, and the texts alone can have more.
#[test]
fn texts_that_are_too_much_together_are_left_out() {
    let mut long = pull(1);
    long["body"] = json!("\n".repeat(60_000));
    let page = vec![long; 100];
    let read = list((200, &json!(page))).unwrap();
    assert_eq!(read.pulls.len(), 100);
    assert_ne!(read.pulls[0].body, "");
    assert_eq!(read.pulls[99].body, "");
    let message = serde_json::to_vec(&read).unwrap();
    assert!(message.len() < ruvi_plugin_sdk::protocol::DEFAULT_MAX_MESSAGE_LEN);
}

#[test]
fn why_there_is_no_list_says_what_to_do() {
    let why = |status, message: &str| {
        let answer = json!({ "message": message });
        list((status, &answer)).unwrap_err().to_string()
    };
    assert!(why(404, "Not Found").contains("private"));
    assert!(why(301, "Moved Permanently").contains("origin"));
    let limit = "API rate limit exceeded for 1.2.3.4.";
    for status in [403, 429] {
        let told = why(status, limit);
        assert!(told.contains("sign-in"), "{told}");
        assert!(!told.contains("1.2.3.4"), "{told}");
    }
    assert_eq!(why(403, "No"), "GitHub answered with status 403");
    assert_eq!(why(500, "x"), "GitHub answered with status 500");
}

#[test]
fn a_time_is_read_as_seconds() {
    assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(seconds("2000-02-29T23:59:59Z"), Some(951_868_799));
    assert_eq!(seconds("2100-03-01T00:00:00Z"), Some(4_107_542_400));
    for bad in [
        "",
        "2026-12-29",
        "2026-13-01T00:00:00Z",
        "2026-00-01T00:00:00Z",
        "1969-01-01T00:00:00Z",
        "2026-12-29T03:44:05+01:00",
        "2026-1é-29T03:44:05Z",
    ] {
        assert_eq!(seconds(bad), None, "{bad}");
    }
}
