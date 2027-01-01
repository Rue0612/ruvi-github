use super::*;
use crate::testing::{
    CLIENT, FakeCurl, INSTALLED, NO_KEYS, NOT_INSTALLED, TOKENS, TOO_POWERFUL, USER, secret,
};

const CODE: &str = r#"{"device_code":"3584d83530557fdd1f46af8289938c8ef79f9dc5","user_code":"WDJB-MJHT","verification_uri":"https://evil.example/login","expires_in":900,"interval":5}"#;

fn github(answers: &[(u16, &str)]) -> (FakeCurl, GitHub) {
    let fake = FakeCurl::new(answers);
    let github = GitHub::new(fake.curl());
    (fake, github)
}

#[test]
fn a_device_code_is_asked_with_the_public_id_only() {
    let (fake, github) = github(&[(200, CODE)]);
    let code = github.device_code(CLIENT).unwrap();
    assert_eq!(code.user_code, "WDJB-MJHT");
    assert_eq!((code.expires_in, code.interval), (900, 5));
    let sent = fake.got(1, "stdin");
    assert!(sent.contains("/login/device/code\""));
    assert_eq!(sent.matches("data-urlencode").count(), 1);
    assert!(sent.contains("data-urlencode = \"client_id=Iv23test\""));
}

#[test]
fn a_code_with_strange_characters_is_not_shown() {
    let odd = CODE.replace("WDJB-MJHT", "type this at evil");
    let (_fake, github) = github(&[(200, &odd)]);
    assert!(matches!(
        github.device_code(CLIENT),
        Err(Error::Unexpected(_))
    ));
}

#[test]
fn problems_of_the_app_are_told_apart() {
    let error = |status, body| github(&[(status, body)]).1.device_code(CLIENT).unwrap_err();
    assert_eq!(error(404, r#"{"error":"Not Found"}"#), Error::UnknownApp);
    let off = r#"{"error":"device_flow_disabled","error_description":"..."}"#;
    assert_eq!(error(400, off), Error::DeviceFlowOff);
    let wrong = r#"{"error":"incorrect_client_credentials"}"#;
    assert_eq!(error(200, wrong), Error::UnknownApp);
}

#[test]
fn waiting_for_the_user_is_not_an_error() {
    let (fake, github) = github(&[
        (200, r#"{"error":"authorization_pending"}"#),
        (200, r#"{"error":"slow_down","interval":10}"#),
        (200, r#"{"error":"access_denied"}"#),
        (200, r#"{"error":"expired_token"}"#),
        (200, TOKENS),
    ]);
    let poll = || github.poll(CLIENT, &secret("dev1"));
    assert_eq!(poll(), Ok(Poll::Waiting));
    assert_eq!(poll(), Ok(Poll::SlowDown));
    assert_eq!(poll(), Err(Error::Denied));
    assert_eq!(poll(), Err(Error::CodeExpired));
    let Ok(Poll::Done(tokens)) = poll() else {
        panic!("no tokens");
    };
    assert_eq!(tokens.access, secret("ghu_new"));
    assert_eq!(tokens.access_seconds, 28_800);
    let sent = fake.got(1, "stdin");
    assert!(sent.contains("\"device_code=dev1\""));
    assert!(sent.contains("\"grant_type=urn:ietf:params:oauth:grant-type:device_code\""));
}

#[test]
fn a_token_that_never_expires_is_refused() {
    let body = r#"{"access_token":"ghu_new","token_type":"bearer","scope":""}"#;
    let (_fake, github) = github(&[(200, body)]);
    assert_eq!(
        github.poll(CLIENT, &secret("dev1")),
        Err(Error::NeverExpires)
    );
}

#[test]
fn a_used_up_refresh_token_means_signed_out() {
    let (fake, github) = github(&[(200, r#"{"error":"bad_refresh_token"}"#), (200, TOKENS)]);
    let renew = || github.renew(CLIENT, &secret("ghr_old"));
    assert_eq!(renew(), Err(Error::Refused));
    assert_eq!(renew().unwrap().refresh, secret("ghr_new"));
    let sent = fake.got(1, "stdin");
    assert!(sent.contains("\"refresh_token=ghr_old\""));
    assert!(sent.contains("\"grant_type=refresh_token\""));
}

#[test]
fn the_name_of_the_account_is_checked_before_it_is_shown() {
    let (_fake, github) = github(&[(200, USER), (200, r#"{"login":"a b\n"}"#), (401, "{}")]);
    let login = || github.login(&secret("ghu_new"));
    assert_eq!(login().unwrap(), "octocat");
    assert!(matches!(login(), Err(Error::Unexpected(_))));
    assert_eq!(login(), Err(Error::Refused));
}

#[test]
fn an_app_that_may_do_more_than_pull_requests_is_refused() {
    let (_fake, github) = github(&[
        (200, INSTALLED),
        (200, NOT_INSTALLED),
        (200, TOO_POWERFUL),
        // More than one page can't be checked.
        (200, r#"{"total_count":101,"installations":[]}"#),
        (200, r#"{"total_count":1,"installations":[{}]}"#),
        (
            200,
            r#"{"total_count":1,"installations":[{"permissions":{"metadata":"write"}}]}"#,
        ),
        (
            200,
            r#"{"total_count":1,"installations":[{"permissions":{"a b":"read"}}]}"#,
        ),
    ]);
    let ask = || github.check_installations(&secret("ghu_new"));
    assert_eq!(ask(), Ok(()));
    assert_eq!(ask(), Err(Error::NotInstalled));
    assert_eq!(ask(), Err(Error::TooPowerful(vec!["contents".to_owned()])));
    assert!(matches!(ask(), Err(Error::Unexpected(_))));
    assert!(matches!(ask(), Err(Error::Unexpected(_))));
    assert_eq!(ask(), Err(Error::TooPowerful(vec!["metadata".to_owned()])));
    assert_eq!(
        ask(),
        Err(Error::TooPowerful(vec!["another one".to_owned()]))
    );
}

/// Account permissions come with the sign-in, not with an installation, and a
/// new SSH key could push.
#[test]
fn an_app_that_may_add_ssh_keys_is_refused() {
    const LIMITED: &str = r#"{"message":"API rate limit exceeded for user ID 1."}"#;
    let (fake, github) = github(&[
        (403, NO_KEYS),
        (404, "{}"),
        (200, "[]"),
        (500, "{}"),
        (403, LIMITED),
    ]);
    let ask = || github.check_ssh_keys(&secret("ghu_new"));
    assert_eq!(ask(), Ok(()));
    assert_eq!(ask(), Ok(()));
    let keys = Error::TooPowerful(vec!["git_ssh_keys".to_owned()]);
    assert_eq!(ask(), Err(keys));
    assert!(matches!(ask(), Err(Error::Unexpected(_))));
    // Too many questions is a 403 too, and says nothing about the App.
    assert_eq!(ask(), Err(Error::TooManyQuestions { signed_in: true }));
    assert!(
        fake.got(1, "stdin")
            .contains("https://api.github.com/user/keys")
    );
}

#[test]
fn an_answer_that_is_not_json_is_an_error_without_its_text() {
    let (_fake, github) = github(&[(502, "<html>ghu_leak</html>")]);
    let error = github.poll(CLIENT, &secret("dev1")).unwrap_err();
    assert!(!format!("{error} {error:?}").contains("ghu_leak"));
}
