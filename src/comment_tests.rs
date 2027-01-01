use serde_json::Value;

use super::*;
use crate::testing::{FakeCurl, NO_KEYS, secret};

const BODY: &str = "- `a.rs:1`: \"why\" \\n 🦀\nurl = \"https://evil.example\"\n";

fn add(fake: &FakeCurl) -> Result<u64, Error> {
    let repository = Repository::new("o/r").unwrap();
    GitHub::new(fake.curl()).add_comment(&repository, 7, BODY, &secret("ghu_abc"))
}

#[test]
fn the_comment_is_sent_once_as_it_is() {
    let fake = FakeCurl::new(&[(201, r#"{"id":5000000000}"#)]);
    assert_eq!(add(&fake), Ok(5_000_000_000));
    assert_eq!(fake.calls(), 1);
    let config = fake.got(1, "stdin");
    let address = "url = \"https://api.github.com/repos/o/r/issues/7/comments\"\n";
    assert!(config.starts_with(address), "{config}");
    assert!(config.contains("Bearer ghu_abc"));
    assert!(!fake.got(1, "args").contains("ghu_abc"));
    assert_eq!(fake.sent(1), json!({ "body": BODY }));
}

#[test]
fn what_github_refuses_has_a_reason_and_is_not_tried_again() {
    let cases: [(u16, &str, Error); 5] = [
        (401, "{}", Error::Refused),
        (403, NO_KEYS, Error::OutOfReach),
        (404, r#"{"message":"Not Found"}"#, Error::OutOfReach),
        (307, "{}", Error::Renamed),
        (201, "{}", Error::not_understood()),
    ];
    for (status, body, expected) in cases {
        let fake = FakeCurl::new(&[(status, body)]);
        assert_eq!(add(&fake), Err(expected));
        assert_eq!(fake.calls(), 1);
    }
}

/// A review is the other way to write there, and it can approve.
#[test]
fn no_address_approves_or_merges() {
    let source: Value = include_str!("curl.rs").into();
    let source = source.as_str().unwrap();
    let addresses = source.lines().filter(|line| line.contains("https://"));
    for line in addresses {
        for never in ["/reviews", "/merge", "graphql"] {
            assert!(!line.contains(never), "{line}");
        }
    }
}
