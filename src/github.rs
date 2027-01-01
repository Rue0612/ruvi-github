//! What the plugin asks GitHub: the device sign-in, a fresh token, who signed
//! in and what the App may do. The list of pull requests is in `pulls`, and
//! opening one in `opening`.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::curl::{Answer, Curl, Endpoint, Failure};
use crate::secret::Secret;

/// What the App may have, and nothing over it: with `contents: write` its
/// token could push and merge.
const ALLOWED: [(&str, &[&str]); 2] = [
    ("metadata", &["read"]),
    ("pull_requests", &["read", "write"]),
];
/// Longest name of an account, permission or error that is shown.
const MAX_NAME: usize = 64;
/// GitHub's message for a call the App has no permission for.
const NO_PERMISSION: &str = "Resource not accessible by integration";
const OK: u16 = 200;
pub const UNAUTHORIZED: u16 = 401;
pub const FORBIDDEN: u16 = 403;
pub const NOT_FOUND: u16 = 404;
/// Where a repository went that has another name now.
pub const MOVED: [u16; 3] = [301, 307, 308];
const TOO_MANY: u16 = 429;
/// In GitHub's message for too many questions, which often has status 403.
const RATE_LIMIT: &str = "rate limit";

/// Why GitHub gave nothing to use. Its texts are for the user, and never
/// repeat an answer that wasn't understood.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Network(Failure),
    /// The token, or the one that renews it, isn't good any more.
    Refused,
    /// The App may do more than it should: the names of those permissions.
    TooPowerful(Vec<String>),
    /// The App isn't installed, so what it may do can't be checked.
    NotInstalled,
    /// The App gives tokens that never end.
    NeverExpires,
    /// The user said no on GitHub's page.
    Denied,
    CodeExpired,
    DeviceFlowOff,
    UnknownApp,
    /// The repository isn't there, or GitHub doesn't say that it is.
    NoRepository,
    /// The App isn't in this repository, or may only read there.
    OutOfReach,
    /// The branch has this open pull request, into another base.
    OtherBase(u32),
    /// GitHub didn't accept the pull request.
    NotTaken,
    /// The repository has another name now.
    Renamed,
    /// Asked too often. Someone who isn't signed in may ask less.
    TooManyQuestions {
        signed_in: bool,
    },
    Unexpected(String),
}

impl Error {
    pub fn not_understood() -> Self {
        Self::Unexpected("something this plugin doesn't understand".to_owned())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Network(Failure::NoFilter | Failure::Blocked) => {
                "GitHub is blocked: set sites = [\"github.com\", \"api.github.com\"] in [plugin.ruvi-github]"
            }
            Self::Network(Failure::NoCurl) => {
                "couldn't start /usr/bin/curl: install curl, and add \"exec\" to the plugin's allow"
            }
            Self::Network(Failure::Unreachable) => "couldn't reach GitHub",
            Self::Network(Failure::Unreadable) => "couldn't read GitHub's answer",
            Self::Refused => "GitHub doesn't take this sign-in any more",
            Self::TooPowerful(names) => {
                return write!(
                    f,
                    "the App may have only \"Pull requests\". Remove from it: {}",
                    names.join(", ")
                );
            }
            Self::NotInstalled => {
                "install the App in your repositories first, from github.com/settings/apps"
            }
            Self::NeverExpires => {
                "turn on \"User-to-server token expiration\" in the GitHub App"
            }
            Self::Denied => "you said no on GitHub's page",
            Self::CodeExpired => "the code ended before it was used",
            Self::DeviceFlowOff => "turn on \"Enable Device Flow\" in the GitHub App",
            Self::UnknownApp => "GitHub doesn't know this client_id",
            Self::NoRepository => {
                "GitHub shows no such repository: it is private, or \"origin\" has an old name"
            }
            Self::OutOfReach => {
                "the App can't write to this repository's pull requests: add it on github.com/settings/installations, with \"Pull requests\" on \"Read and write\""
            }
            Self::OtherBase(number) => {
                return write!(f, "#{number} of that branch is open, but into another base");
            }
            Self::NotTaken => {
                "GitHub didn't accept it: look whether the branch has anything new for its base"
            }
            Self::Renamed => {
                "GitHub has another name for this repository now: change \"origin\" to it"
            }
            Self::TooManyQuestions { signed_in: true } => {
                "GitHub takes no more questions for now: try again later"
            }
            Self::TooManyQuestions { signed_in: false } => {
                "GitHub takes no more questions for now: a sign-in allows more"
            }
            Self::Unexpected(what) => return write!(f, "GitHub answered {what}"),
        })
    }
}

/// A sign-in that waits for the user.
#[derive(Debug)]
pub struct DeviceCode {
    pub device: Secret,
    /// What the user types on GitHub's page.
    pub user_code: String,
    /// Seconds until both codes end.
    pub expires_in: u64,
    /// Seconds between two questions.
    pub interval: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Tokens {
    pub access: Secret,
    pub access_seconds: u64,
    pub refresh: Secret,
    pub refresh_seconds: u64,
}

/// What came of asking whether the user typed the code.
#[derive(Debug, PartialEq, Eq)]
pub enum Poll {
    Waiting,
    /// Asked too soon.
    SlowDown,
    Done(Tokens),
}

#[derive(Deserialize)]
struct CodeAnswer {
    device_code: Secret,
    user_code: String,
    expires_in: u64,
    interval: u64,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: Secret,
    expires_in: Option<u64>,
    refresh_token: Option<Secret>,
    refresh_token_expires_in: Option<u64>,
}

#[derive(Deserialize)]
struct ErrorAnswer {
    error: String,
}

#[derive(Deserialize)]
struct MessageAnswer {
    message: String,
}

#[derive(Deserialize)]
struct UserAnswer {
    login: String,
}

#[derive(Deserialize)]
struct InstallationsAnswer {
    total_count: usize,
    installations: Vec<Installation>,
}

#[derive(Deserialize)]
struct Installation {
    permissions: BTreeMap<String, String>,
}

pub struct GitHub {
    pub curl: Curl,
}

impl GitHub {
    pub fn new(curl: Curl) -> Self {
        Self { curl }
    }

    /// Starts a sign-in.
    pub fn device_code(&self, client_id: &str) -> Result<DeviceCode, Error> {
        let answer = self.post(Endpoint::DeviceCode, &[("client_id", client_id)])?;
        if answer.status == NOT_FOUND {
            return Err(Error::UnknownApp);
        }
        if let Some(code) = error_code(&answer) {
            return Err(sign_in_error(&code));
        }
        let code: CodeAnswer = read(&answer)?;
        let shown = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-';
        if !is_name(&code.user_code, shown) {
            return Err(Error::Unexpected("with a strange code".to_owned()));
        }
        Ok(DeviceCode {
            device: code.device_code,
            user_code: code.user_code,
            expires_in: code.expires_in,
            interval: code.interval,
        })
    }

    /// Asks whether the user typed the code.
    pub fn poll(&self, client_id: &str, device: &Secret) -> Result<Poll, Error> {
        let form = [
            ("client_id", client_id),
            ("device_code", device.expose()),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ];
        let answer = self.post(Endpoint::AccessToken, &form)?;
        match error_code(&answer).as_deref() {
            None => tokens(&answer).map(Poll::Done),
            Some("authorization_pending") => Ok(Poll::Waiting),
            Some("slow_down") => Ok(Poll::SlowDown),
            Some(code) => Err(sign_in_error(code)),
        }
    }

    /// Trades the token that renews for two new ones. It works once.
    pub fn renew(&self, client_id: &str, refresh: &Secret) -> Result<Tokens, Error> {
        let form = [
            ("client_id", client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.expose()),
        ];
        let answer = self.post(Endpoint::AccessToken, &form)?;
        match error_code(&answer).as_deref() {
            None => tokens(&answer),
            Some("bad_refresh_token") => Err(Error::Refused),
            Some(code) => Err(sign_in_error(code)),
        }
    }

    /// The name of the account.
    pub fn login(&self, token: &Secret) -> Result<String, Error> {
        let user: UserAnswer = self.get(Endpoint::User, Some(token))?;
        // `_` is in the names that companies manage.
        let shown = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
        if !is_name(&user.login, shown) {
            return Err(Error::Unexpected("with a strange account name".to_owned()));
        }
        Ok(user.login)
    }

    /// An error when the App may do more than [`ALLOWED`] in one of its
    /// installations, or has none to look at.
    pub fn check_installations(&self, token: &Secret) -> Result<(), Error> {
        let answer: InstallationsAnswer = self.get(Endpoint::Installations, Some(token))?;
        if answer.total_count != answer.installations.len() {
            return Err(Error::Unexpected("with a list that isn't whole".to_owned()));
        }
        if answer.total_count == 0 {
            return Err(Error::NotInstalled);
        }
        let mut extra: Vec<String> = answer
            .installations
            .iter()
            .flat_map(|installation| &installation.permissions)
            .filter(|(name, level)| !is_allowed(name, level))
            .map(|(name, _)| shown_or(name, "another one"))
            .collect();
        extra.sort();
        extra.dedup();
        if extra.is_empty() {
            Ok(())
        } else {
            Err(Error::TooPowerful(extra))
        }
    }

    /// An error when the App may see the account's SSH keys, or add one, which
    /// could push. The installations don't have to list such a permission: the
    /// user gives it with the sign-in.
    pub fn check_ssh_keys(&self, token: &Secret) -> Result<(), Error> {
        let answer = self.curl.get(Endpoint::SshKeys, Some(token));
        let answer = answer.map_err(Error::Network)?;
        match answer.status {
            NOT_FOUND => Ok(()),
            // Too many questions is a 403 as well, and proves nothing.
            FORBIDDEN if is_no_permission(&answer) => Ok(()),
            OK => Err(Error::TooPowerful(vec!["git_ssh_keys".to_owned()])),
            UNAUTHORIZED => Err(Error::Refused),
            _ if is_rate_limit(&answer) => Err(Error::TooManyQuestions { signed_in: true }),
            status => Err(unexpected_status(status)),
        }
    }

    fn post(&self, endpoint: Endpoint, form: &[(&str, &str)]) -> Result<Answer, Error> {
        self.curl.post(endpoint, form).map_err(Error::Network)
    }

    /// Asks for a `T`, as the user when there is a token.
    pub fn get<T: DeserializeOwned>(
        &self,
        endpoint: Endpoint,
        token: Option<&Secret>,
    ) -> Result<T, Error> {
        let answer = self.curl.get(endpoint, token).map_err(Error::Network)?;
        match (endpoint, answer.status) {
            (_, UNAUTHORIZED) => Err(Error::Refused),
            _ if is_rate_limit(&answer) => Err(Error::TooManyQuestions {
                signed_in: token.is_some(),
            }),
            (Endpoint::PullsOf(..), NOT_FOUND) if token.is_some() => Err(Error::OutOfReach),
            (Endpoint::Pulls(_) | Endpoint::PullsOf(..), NOT_FOUND) => Err(Error::NoRepository),
            (Endpoint::Pulls(_) | Endpoint::PullsOf(..), status) if MOVED.contains(&status) => {
                Err(Error::Renamed)
            }
            _ => read(&answer),
        }
    }
}

fn is_allowed(name: &str, level: &str) -> bool {
    ALLOWED
        .iter()
        .any(|(allowed, levels)| *allowed == name && levels.contains(&level))
}

fn is_name(text: &str, allowed: impl Fn(u8) -> bool) -> bool {
    !text.is_empty() && text.len() <= MAX_NAME && text.bytes().all(allowed)
}

/// A name of GitHub's API (`pull_requests`), or `other` when it isn't one.
fn shown_or(name: &str, other: &str) -> String {
    let api_name = |b: u8| b.is_ascii_lowercase() || b == b'_';
    if is_name(name, api_name) { name } else { other }.to_owned()
}

/// GitHub says what is wrong with a sign-in in `error`, often with status 200.
fn error_code(answer: &Answer) -> Option<String> {
    serde_json::from_slice(&answer.body)
        .ok()
        .map(|answer: ErrorAnswer| answer.error)
}

/// Whether GitHub refused because it was asked too often.
pub fn is_rate_limit(answer: &Answer) -> bool {
    let says_so = || {
        serde_json::from_slice(&answer.body)
            .is_ok_and(|answer: MessageAnswer| answer.message.contains(RATE_LIMIT))
    };
    answer.status == TOO_MANY || (answer.status == FORBIDDEN && says_so())
}

/// Whether GitHub refused because the App has no permission for it.
pub fn is_no_permission(answer: &Answer) -> bool {
    serde_json::from_slice(&answer.body)
        .is_ok_and(|answer: MessageAnswer| answer.message == NO_PERMISSION)
}

fn sign_in_error(code: &str) -> Error {
    match code {
        "access_denied" => Error::Denied,
        "expired_token" => Error::CodeExpired,
        "device_flow_disabled" => Error::DeviceFlowOff,
        "incorrect_client_credentials" => Error::UnknownApp,
        code => Error::Unexpected(shown_or(code, "with an unknown error")),
    }
}

fn tokens(answer: &Answer) -> Result<Tokens, Error> {
    let answer: TokenAnswer = read(answer)?;
    let (Some(access_seconds), Some(refresh), Some(refresh_seconds)) = (
        answer.expires_in,
        answer.refresh_token,
        answer.refresh_token_expires_in,
    ) else {
        return Err(Error::NeverExpires);
    };
    Ok(Tokens {
        access: answer.access_token,
        access_seconds,
        refresh,
        refresh_seconds,
    })
}

pub fn unexpected_status(status: u16) -> Error {
    Error::Unexpected(format!("with status {status}"))
}

/// Reads an answer, whose text never gets into the error: it can hold a token.
fn read<T: DeserializeOwned>(answer: &Answer) -> Result<T, Error> {
    if answer.status != OK {
        return Err(unexpected_status(answer.status));
    }
    serde_json::from_slice(&answer.body).map_err(|_| Error::not_understood())
}

#[cfg(test)]
#[path = "github_tests.rs"]
mod tests;
