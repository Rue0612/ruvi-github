use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::thread;

use super::*;
use crate::testing::{FakeCurl, secret};

#[test]
fn a_token_goes_in_by_stdin_and_never_as_an_argument_or_variable() {
    let fake = FakeCurl::new(&[(200, "{}")]);
    let answer = fake
        .curl()
        .get(Endpoint::User, Some(&secret("ghu_abc")))
        .unwrap();
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, b"{}");
    assert!(
        fake.got(1, "stdin")
            .contains("header = \"Authorization: Bearer ghu_abc\"\n")
    );
    // `-q` counts only as the first argument: it leaves `~/.curlrc` out.
    assert_eq!(fake.got(1, "args"), "-q\n--config\n-\n");
    let env = fake.got(1, "env");
    assert!(!env.contains("ghu_abc"));
    assert!(env.contains("HTTPS_PROXY=http://127.0.0.1:9\n"));
    assert!(!env.contains("HOME="), "{env}");
}

#[test]
fn only_https_to_the_fixed_addresses_and_no_redirects() {
    let repository = Repository::new("Rue0612/ruvi.x").unwrap();
    let branch = Branch::new("ruvi/a-2").unwrap();
    let all = [
        (
            Endpoint::PullsOf(&repository, &branch),
            "https://api.github.com/repos/Rue0612/ruvi.x/pulls?head=Rue0612:ruvi/a-2&state=all&sort=created&direction=desc&per_page=100",
        ),
        (
            Endpoint::NewPull(&repository),
            "https://api.github.com/repos/Rue0612/ruvi.x/pulls",
        ),
        (
            Endpoint::Pulls(&repository),
            "https://api.github.com/repos/Rue0612/ruvi.x/pulls?state=open&sort=updated&direction=desc&per_page=100",
        ),
        (Endpoint::DeviceCode, "https://github.com/login/device/code"),
        (
            Endpoint::AccessToken,
            "https://github.com/login/oauth/access_token",
        ),
        (Endpoint::User, "https://api.github.com/user"),
        (
            Endpoint::Installations,
            "https://api.github.com/user/installations?per_page=100",
        ),
        (
            Endpoint::SshKeys,
            "https://api.github.com/user/keys?per_page=1",
        ),
    ];
    for (endpoint, url) in all {
        let text = config(endpoint, None, &[]).unwrap();
        assert!(text.contains(&format!("url = \"{url}\"\n")), "{text}");
        assert!(text.contains("proto = \"=https\"\n"));
        assert!(text.contains("tlsv1.2\n"));
        for never in ["location", "insecure", "netrc", "cookie"] {
            assert!(!text.contains(never), "{never} in {text}");
        }
    }
}

#[test]
fn a_value_that_would_add_a_line_to_the_config_is_refused() {
    for bad in ["a\"b", "a\nb", "a\\b"] {
        assert_eq!(
            config(Endpoint::DeviceCode, None, &[("client_id", bad)]),
            None
        );
    }
}

/// The repository comes from the project, and its name is part of an address
/// that a token goes to.
#[test]
fn only_the_name_of_a_repository_gets_into_an_address() {
    for good in ["o/r", "Rue0612/ruvi-github", "a-b/.github", "a_b/x.y"] {
        assert!(Repository::new(good).is_some(), "{good}");
    }
    let long = format!("o/{}", "r".repeat(101));
    let bad = [
        "", "o", "/", "o/", "/r", "o/r/x", "../user", "o/..", "./r", "o/r?x=1", "o/r#x", "o/r\"",
        "o/r\n", "o/%2e", "o/r x", "é/r", "o@h/r", &long,
    ];
    for bad in bad {
        assert!(Repository::new(bad).is_none(), "{bad}");
    }
}

#[test]
fn a_question_without_a_token_has_no_authorization() {
    let fake = FakeCurl::new(&[(200, "[]")]);
    let repository = Repository::new("o/r").unwrap();
    fake.curl().get(Endpoint::Pulls(&repository), None).unwrap();
    assert!(!fake.got(1, "stdin").contains("Authorization"));
}

#[test]
fn without_ruvis_filter_nothing_is_sent() {
    let fake = FakeCurl::new(&[(200, "{}")]);
    let curl = Curl::new("/nonexistent/curl".into(), None);
    assert_eq!(curl.post(Endpoint::DeviceCode, &[]), Err(Failure::NoFilter));
    assert_eq!(fake.calls(), 0);
}

#[test]
fn a_missing_curl_is_told_apart() {
    let curl = Curl::new(
        "/nonexistent/curl".into(),
        Some("http://127.0.0.1:9".into()),
    );
    assert_eq!(curl.post(Endpoint::DeviceCode, &[]), Err(Failure::NoCurl));
}

#[test]
fn a_failed_call_has_no_answer() {
    let fake = FakeCurl::new(&[(200, "{}")]).fail(1, 28);
    let failed = fake.curl().post(Endpoint::DeviceCode, &[]);
    assert_eq!(failed, Err(Failure::Unreachable));
}

#[test]
fn an_answer_larger_than_the_limit_is_dropped() {
    let fake = FakeCurl::new(&[(200, &"x".repeat(MAX_ANSWER + 1))]);
    let failed = fake.curl().post(Endpoint::DeviceCode, &[]);
    assert_eq!(failed, Err(Failure::Unreadable));
    // A list of pull requests has all of their texts.
    let repository = Repository::new("o/r").unwrap();
    let list = fake.curl().get(Endpoint::Pulls(&repository), None);
    assert_eq!(list.unwrap().body.len(), MAX_ANSWER + 1);
}

/// A one-call server; answers what it was sent.
fn serve_once(reply: &'static str) -> (u16, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        let mut sent = String::new();
        let mut buffer = [0; 1024];
        loop {
            let n = client.read(&mut buffer).unwrap();
            sent.push_str(std::str::from_utf8(&buffer[..n]).unwrap());
            let body = sent.split_once("\r\n\r\n").map(|(_, body)| body.len());
            let length = sent
                .lines()
                .find_map(|line| line.strip_prefix("Content-Length: "))
                .map_or(0, |length| length.parse().unwrap());
            if n == 0 || body.is_some_and(|body| body >= length) {
                break;
            }
        }
        client.write_all(reply.as_bytes()).unwrap();
        sent
    });
    (port, server)
}

/// The system's `curl` reads the config as meant. Only the site and the
/// protocol are swapped, because the test server has no certificate.
#[test]
fn the_real_curl_understands_the_config() {
    let (port, server) = serve_once("HTTP/1.1 201 Created\r\nContent-Length: 2\r\n\r\n{}");
    let text = config(
        Endpoint::AccessToken,
        Some(&secret("ghu_abc")),
        &[
            ("client_id", "Iv23test"),
            ("grant_type", "urn:x:device_code"),
        ],
    )
    .unwrap()
    .replace("https://github.com", &format!("http://127.0.0.1:{port}"))
    .replace("=https", "=http");
    let mut child = Command::new(CURL)
        .args(ARGS)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(text.as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"{}\n201 000");
    let sent = server.join().unwrap();
    assert!(sent.starts_with("POST /login/oauth/access_token HTTP/1.1\r\n"));
    assert!(sent.contains("\r\nAuthorization: Bearer ghu_abc\r\n"));
    assert!(sent.contains("\r\nAccept: application/json\r\n"));
    assert!(sent.contains("\r\nUser-Agent: ruvi-github/"));
    assert!(sent.ends_with("\r\n\r\nclient_id=Iv23test&grant_type=urn%3Ax%3Adevice_code"));
}

/// Ruvi's filter answers `403` for a site the user didn't allow.
#[test]
fn a_site_the_filter_refuses_is_told_apart() {
    let (port, server) = serve_once("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
    let curl = Curl::new(CURL.into(), Some(format!("http://127.0.0.1:{port}")));
    let failed = curl.get(Endpoint::User, Some(&secret("ghu_abc")));
    assert_eq!(failed, Err(Failure::Blocked));
    let sent = server.join().unwrap();
    assert!(sent.starts_with("CONNECT api.github.com:443 "), "{sent}");
    assert!(!sent.contains("ghu_abc"), "the token is only for GitHub");
}
