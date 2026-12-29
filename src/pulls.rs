//! The open pull requests of a repository (`docs/decisions/0002`): what
//! GitHub lists, without any code.

use ruvi_plugin_sdk::protocol::{
    DEFAULT_MAX_MESSAGE_LEN, MAX_LISTED_PULLS, PullRequestInfo, PullRequestListResult,
};
use serde::Deserialize;

use crate::curl::{Endpoint, Repository};
use crate::github::{Error, GitHub};
use crate::secret::Secret;

/// Most bytes that the texts of all of them take in the message to Ruvi,
/// which leaves room for the rest of it.
const MAX_BODIES: usize = DEFAULT_MAX_MESSAGE_LEN / 4 * 3;
/// How GitHub's pages name the author of a deleted account.
const NOBODY: &str = "ghost";
/// What GitHub calls an author that is a program.
const BOT: &str = "Bot";
/// Days from March 1 of the year 0 to January 1 of 1970.
const TO_1970: u64 = 719_468;

#[derive(Deserialize)]
struct Pull {
    number: u32,
    title: String,
    body: Option<String>,
    user: Option<User>,
    draft: Option<bool>,
    updated_at: String,
    head: Head,
    base: Base,
}

#[derive(Deserialize)]
struct User {
    login: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Head {
    sha: String,
}

#[derive(Deserialize)]
struct Base {
    #[serde(rename = "ref")]
    branch: String,
}

impl From<Pull> for PullRequestInfo {
    fn from(pull: Pull) -> Self {
        let bot = pull.user.as_ref().is_some_and(|user| user.kind == BOT);
        Self {
            number: pull.number,
            title: pull.title,
            body: pull.body.unwrap_or_default(),
            author: pull
                .user
                .map_or_else(|| NOBODY.to_owned(), |user| user.login),
            bot,
            base: pull.base.branch,
            commit: pull.head.sha,
            draft: pull.draft.unwrap_or(false),
            updated_at: seconds(&pull.updated_at).unwrap_or(0),
        }
    }
}

impl GitHub {
    /// The open pull requests of `repository`, the last changed first. Without
    /// a token GitHub shows those of public repositories.
    pub fn pulls(
        &self,
        repository: &Repository,
        token: Option<&Secret>,
    ) -> Result<PullRequestListResult, Error> {
        let pulls: Vec<Pull> = self.get(Endpoint::Pulls(repository), token)?;
        let more = pulls.len() >= MAX_LISTED_PULLS;
        let mut pulls: Vec<PullRequestInfo> = pulls.into_iter().map(Into::into).collect();
        let mut room = MAX_BODIES;
        for pull in &mut pulls {
            let size = serde_json::to_string(&pull.body).map_or(usize::MAX, |body| body.len());
            if let Some(left) = room.checked_sub(size) {
                room = left;
            } else {
                pull.body.clear();
            }
        }
        Ok(PullRequestListResult {
            pulls,
            signed_in: token.is_some(),
            more,
        })
    }
}

/// GitHub's times, always as `2026-12-29T03:44:05Z`, in seconds since 1970.
fn seconds(time: &str) -> Option<u64> {
    const FORM: &[u8] = b"0000-00-00T00:00:00Z";
    let fits = time.len() == FORM.len()
        && time.bytes().zip(FORM).all(|(is, form)| match form {
            b'0' => is.is_ascii_digit(),
            _ => is == *form,
        });
    if !fits {
        return None;
    }
    let part = |from: usize, to: usize| time[from..to].parse::<u64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let days = days_since_1970(year, month, day)?;
    Some(((days * 24 + part(11, 13)?) * 60 + part(14, 16)?) * 60 + part(17, 19)?)
}

fn days_since_1970(year: u64, month: u64, day: u64) -> Option<u64> {
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Counted from March, so that February's last day ends the year.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let leap_days = year / 4 - year / 100 + year / 400;
    // The days of the months before, from March on: 31, 30, 31, 30, 31...
    let before = (153 * month + 2) / 5;
    (year * 365 + leap_days + before + day - 1).checked_sub(TO_1970)
}

#[cfg(test)]
#[path = "pulls_tests.rs"]
mod tests;
