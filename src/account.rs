//! The kept sign-in, made ready to use: renewed when it is about to end, and
//! dropped when GitHub no longer takes it or the App may do too much.

use std::fmt;
use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::github::{self, GitHub, Tokens};
use crate::store::{Locked, SignIn};

/// A token this close to its end is renewed first, in seconds.
const MARGIN: u64 = 300;

#[derive(Debug)]
pub enum Error {
    SignedOut,
    GitHub(github::Error),
    Disk(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SignedOut => f.write_str("not signed in to GitHub: run :github sign-in"),
            Self::GitHub(err) => err.fmt(f),
            Self::Disk(err) => write!(f, "the file with the sign-in failed: {err}"),
        }
    }
}

impl From<github::Error> for Error {
    fn from(err: github::Error) -> Self {
        Self::GitHub(err)
    }
}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        Self::Disk(err)
    }
}

/// Who is signed in.
#[derive(Debug, PartialEq, Eq)]
pub struct Account {
    pub login: String,
    /// In how many accounts the App is installed.
    pub installations: usize,
}

/// Seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// The sign-in to keep for tokens that GitHub gave at `now`.
pub fn sign_in(client_id: &str, login: String, tokens: Tokens, now: u64) -> SignIn {
    SignIn {
        client_id: client_id.to_owned(),
        login,
        access: tokens.access,
        access_ends: now.saturating_add(tokens.access_seconds),
        refresh: tokens.refresh,
        refresh_ends: now.saturating_add(tokens.refresh_seconds),
    }
}

/// Leaves out a sign-in that can't be renewed: it ended, or is of another App.
pub fn usable(kept: Option<SignIn>, client_id: &str, now: u64) -> Option<SignIn> {
    kept.filter(|kept| kept.client_id == client_id && kept.refresh_ends > now)
}

/// Checks the kept sign-in with GitHub, renewing it when needed.
pub fn check(
    locked: &Locked,
    github: &GitHub,
    client_id: &str,
    now: u64,
) -> Result<Account, Error> {
    let mut kept = usable(locked.load()?, client_id, now).ok_or(Error::SignedOut)?;
    if kept.access_ends <= now.saturating_add(MARGIN) {
        kept = renew(locked, github, kept, now)?;
    }
    let mut found = github.installations(&kept.access);
    if found == Err(github::Error::Refused) {
        kept = renew(locked, github, kept, now)?;
        found = github.installations(&kept.access);
    }
    if matches!(found, Err(github::Error::TooPowerful(_))) {
        locked.delete()?;
    }
    Ok(Account {
        login: kept.login,
        installations: found?,
    })
}

/// The old token is used up as soon as GitHub answers, so the new one is
/// saved before anything else.
fn renew(locked: &Locked, github: &GitHub, kept: SignIn, now: u64) -> Result<SignIn, Error> {
    match github.renew(&kept.client_id, &kept.refresh) {
        Ok(tokens) => {
            let renewed = sign_in(&kept.client_id, kept.login, tokens, now);
            locked.save(&renewed)?;
            Ok(renewed)
        }
        Err(github::Error::Refused) => {
            locked.delete()?;
            Err(Error::SignedOut)
        }
        Err(err) => Err(err.into()),
    }
}

#[cfg(test)]
#[path = "account_tests.rs"]
mod tests;
