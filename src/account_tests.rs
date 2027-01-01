use super::*;
use crate::store::Store;
use crate::testing::{
    CLIENT, Dir, FakeCurl, INSTALLED, NO_KEYS, NOW, TOKENS, TOO_POWERFUL, secret, signed_in,
};

struct Setup {
    _dir: Dir,
    fake: FakeCurl,
    locked: Locked,
}

fn setup(sign_in: &SignIn, answers: &[(u16, &str)]) -> Setup {
    let dir = Dir::new();
    let locked = Store::new(dir.path().to_owned()).lock().unwrap();
    locked.save(sign_in).unwrap();
    Setup {
        _dir: dir,
        fake: FakeCurl::new(answers),
        locked,
    }
}

impl Setup {
    fn check(&self) -> Result<SignIn, Error> {
        check(&self.locked, &GitHub::new(self.fake.curl()), CLIENT, NOW)
    }
}

const REVOKED: &str = r#"{"error":"bad_refresh_token"}"#;

#[test]
fn a_good_token_is_used_as_it_is() {
    let setup = setup(&signed_in(), &[(200, INSTALLED), (403, NO_KEYS)]);
    assert_eq!(setup.check().unwrap(), signed_in());
    assert_eq!(setup.fake.calls(), 2);
}

#[test]
fn a_token_about_to_end_is_renewed_and_saved_before_its_use() {
    let old = SignIn {
        access_ends: NOW + 10,
        ..signed_in()
    };
    let setup = setup(&old, &[(200, TOKENS), (200, INSTALLED), (403, NO_KEYS)]);
    let used = setup.check().unwrap();
    assert_eq!(used.access, secret("ghu_new"));
    assert!(setup.fake.got(2, "stdin").contains("Bearer ghu_new"));
    let kept = setup.locked.load().unwrap().unwrap();
    assert_eq!(kept.refresh, secret("ghr_new"));
    assert_eq!(kept.access_ends, NOW + 28_800);
    assert_eq!(kept.refresh_ends, NOW + 15_897_600);
    assert_eq!(kept.login, "octocat");
}

#[test]
fn a_refused_token_is_renewed_once() {
    let setup = setup(
        &signed_in(),
        &[(401, "{}"), (200, TOKENS), (200, INSTALLED), (403, NO_KEYS)],
    );
    setup.check().unwrap();
    assert_eq!(setup.fake.calls(), 4);
}

#[test]
fn access_removed_on_github_deletes_the_sign_in() {
    let setup = setup(&signed_in(), &[(401, "{}"), (200, REVOKED)]);
    assert!(matches!(setup.check(), Err(Error::SignedOut)));
    assert_eq!(setup.locked.load().unwrap(), None);
}

#[test]
fn an_app_that_got_more_rights_loses_the_sign_in() {
    let setup = setup(&signed_in(), &[(200, TOO_POWERFUL)]);
    assert!(matches!(
        setup.check(),
        Err(Error::GitHub(github::Error::TooPowerful(_)))
    ));
    assert_eq!(setup.locked.load().unwrap(), None);
}

#[test]
fn a_network_problem_keeps_the_sign_in() {
    let mut setup = setup(&signed_in(), &[(200, INSTALLED), (403, NO_KEYS)]);
    setup.fake = setup.fake.fail(1, 28);
    assert!(matches!(
        setup.check(),
        Err(Error::GitHub(github::Error::Network(_)))
    ));
    assert_eq!(setup.locked.load().unwrap(), Some(signed_in()));
}

#[test]
fn a_sign_in_of_another_app_or_that_ended_is_not_used() {
    let ended = SignIn {
        refresh_ends: NOW,
        ..signed_in()
    };
    let try_it = |kept, client| usable(kept, client, NOW);
    assert!(matches!(try_it(Some(ended), CLIENT), Err(Error::SignedOut)));
    assert!(matches!(try_it(None, CLIENT), Err(Error::SignedOut)));
    let other = try_it(Some(signed_in()), "Iv23other");
    assert!(matches!(other, Err(Error::OtherApp)));
    assert!(try_it(Some(signed_in()), CLIENT).is_ok());
}
