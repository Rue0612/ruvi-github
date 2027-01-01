use serde_json::{Value, json};

use super::*;
use crate::testing::{FakeCurl, NO_KEYS, secret};

const INVALID: &str = r#"{"message":"Validation Failed"}"#;
const MISSING: &str = r#"{"message":"Not Found"}"#;

/// A pull request of the branch `ruvi/a` of `o/r`, as GitHub lists it.
fn pull(number: u32, state: &str, merged_at: Option<&str>) -> Value {
    json!({
        "number": number, "state": state, "merged_at": merged_at, "title": "T",
        "base": { "ref": "main", "sha": "0" },
        "head": { "ref": "ruvi/a", "sha": "0", "repo": { "full_name": "O/R" } },
    })
}

fn open(fake: &FakeCurl, body: &str) -> Result<u32, Error> {
    let new = NewPull {
        base: "main",
        branch: &Branch::new("ruvi/a").unwrap(),
        title: "Say \"hi\" \\ bye",
        body,
    };
    let repository = Repository::new("o/r").unwrap();
    GitHub::new(fake.curl()).open_pull(&repository, &new, &secret("ghu_abc"))
}

fn state(pulls: &Value) -> (PullRequestState, Option<u32>) {
    let fake = FakeCurl::new(&[(200, &pulls.to_string())]);
    let (repository, branch) = (Repository::new("o/r"), Branch::new("ruvi/a"));
    let found = GitHub::new(fake.curl())
        .pull_state(&repository.unwrap(), &branch.unwrap(), None)
        .unwrap();
    (found.state, found.number)
}

/// What `curl` sends, read from its config the way `curl` reads it.
fn sent(fake: &FakeCurl, call: usize) -> Value {
    let config = fake.got(call, "stdin");
    let line = config
        .lines()
        .find_map(|line| line.strip_prefix("data-raw = \""))
        .unwrap();
    let mut json = String::new();
    let mut rest = line.strip_suffix('"').unwrap().chars();
    while let Some(c) = rest.next() {
        assert_ne!(c, '"', "the value ends early: {line}");
        json.push(if c == '\\' { rest.next().unwrap() } else { c });
    }
    serde_json::from_str(&json).unwrap()
}

#[test]
fn a_branch_without_one_gets_a_pull_request() {
    let fake = FakeCurl::new(&[(200, "[]"), (201, r#"{"number":7}"#)]);
    let body = "One\r\n\"two\" \\n \u{1} 🦀\nurl = \"https://evil.example\"\n";
    assert_eq!(open(&fake, body), Ok(7));
    assert!(fake.got(1, "stdin").contains("head=o:ruvi/a&state=all"));
    assert_eq!(
        sent(&fake, 2),
        json!({ "title": "Say \"hi\" \\ bye", "head": "ruvi/a", "base": "main", "body": body })
    );
    for call in [1, 2] {
        assert!(fake.got(call, "stdin").contains("Bearer ghu_abc"));
        assert!(!fake.got(call, "args").contains("ghu_abc"));
    }
}

/// Ruvi may ask twice. The user may have edited the text of an open one.
#[test]
fn an_open_one_is_the_answer_and_stays_as_it_is() {
    let pulls = json!([pull(5, "closed", None), pull(4, "open", None)]);
    let fake = FakeCurl::new(&[(200, &pulls.to_string())]);
    assert_eq!(open(&fake, ""), Ok(4));
    assert_eq!(fake.calls(), 1);
}

#[test]
fn one_opened_in_the_same_moment_is_found() {
    let pulls = json!([pull(4, "open", None)]).to_string();
    let fake = FakeCurl::new(&[(200, "[]"), (422, INVALID), (200, &pulls)]);
    assert_eq!(open(&fake, ""), Ok(4));
}

/// The user said yes to another destination than that one has.
#[test]
fn one_into_another_base_is_named_and_is_no_answer() {
    let mut elsewhere = pull(6, "open", None);
    elsewhere["base"]["ref"] = json!("other");
    let only = json!([elsewhere]).to_string();
    let fake = FakeCurl::new(&[(200, &only)]);
    let why = open(&fake, "").unwrap_err();
    assert_eq!(why, Error::OtherBase(6));
    assert!(why.to_string().contains("#6"), "{why}");
    assert_eq!(fake.calls(), 1);
    // The right one counts, also when it is older.
    let both = json!([elsewhere, pull(4, "open", None)]).to_string();
    assert_eq!(open(&FakeCurl::new(&[(200, &both)]), ""), Ok(4));
}

#[test]
fn what_github_refuses_has_a_reason() {
    let cases: [(&[(u16, &str)], Error); 5] = [
        (&[(200, "[]"), (422, INVALID), (200, "[]")], Error::NotTaken),
        // A public repository that the App isn't in, and a private one.
        (&[(200, "[]"), (403, NO_KEYS)], Error::OutOfReach),
        (&[(404, MISSING)], Error::OutOfReach),
        (&[(200, "[]"), (401, "{}")], Error::Refused),
        (&[(200, "[]"), (307, "{}")], Error::Renamed),
    ];
    for (answers, expected) in cases {
        assert_eq!(open(&FakeCurl::new(answers), ""), Err(expected));
    }
    let text = Error::OutOfReach.to_string();
    assert!(text.contains("github.com/settings/installations"), "{text}");
}

#[test]
fn a_description_over_githubs_limit_ends_at_a_line_and_says_so() {
    let fits = "é".repeat(MAX_BODY_CHARS);
    assert_eq!(fitted(&fits), fits);
    let long = "A line of text 🦀\n".repeat(MAX_BODY_CHARS / 10);
    let cut = fitted(&long);
    assert!(cut.chars().count() <= MAX_BODY_CHARS);
    assert!(cut.chars().count() > MAX_BODY_CHARS - 200);
    let start = cut.strip_suffix(CUT_NOTICE).unwrap();
    assert!(start.ends_with("🦀"), "{:?}", &start[start.len() - 8..]);
    let one_line = fitted(&"x".repeat(MAX_BODY_CHARS + 1));
    assert_eq!(one_line.chars().count(), MAX_BODY_CHARS);
}

#[test]
fn the_state_is_of_the_open_one_or_else_of_the_newest() {
    use PullRequestState::{Closed, Merged, None as Never, Open};
    let merged = || pull(3, "closed", Some("2026-12-29T03:44:05Z"));
    let closed = || pull(6, "closed", None);
    let cases = [
        (json!([]), (Never, None)),
        (json!([merged()]), (Merged, Some(3))),
        (json!([merged(), closed()]), (Closed, Some(6))),
        (json!([closed(), pull(2, "open", None)]), (Open, Some(2))),
    ];
    for (pulls, expected) in cases {
        assert_eq!(state(&pulls), expected, "{pulls}");
    }
}

/// GitHub leaves a filter out that it doesn't understand, and a copy of the
/// repository can have a branch with the same name.
#[test]
fn a_pull_request_of_another_branch_or_copy_never_counts() {
    let mut fork = pull(8, "open", None);
    fork["head"]["repo"]["full_name"] = json!("o/r-copy");
    let mut gone = pull(9, "open", None);
    gone["head"]["repo"] = json!(null);
    let mut other = pull(10, "open", None);
    other["head"]["ref"] = json!("ruvi/b");
    let found = state(&json!([other, gone, fork]));
    assert_eq!(found, (PullRequestState::None, None));
}

/// The branch is part of an address that a token goes to.
#[test]
fn only_a_branch_that_ruvi_makes_gets_into_an_address() {
    for good in ["ruvi/a", "ruvi/Count-the-lines-2"] {
        assert!(Branch::new(good).is_some(), "{good}");
    }
    let long = format!("ruvi/{}", "a".repeat(300));
    let bad = [
        "",
        "main",
        "ruvi/",
        "ruvi/a&state=open",
        "ruvi/a b",
        "ruvi/../a",
        "ruvi/a#",
        "ruvi/a\"",
        "ruvi/a\n",
        "ruvi/é",
        "ruvi/%2e",
        "xruvi/a",
        &long,
    ];
    for bad in bad {
        assert!(Branch::new(bad).is_none(), "{bad}");
    }
}
