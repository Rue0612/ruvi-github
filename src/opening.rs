//! Opens the pull request of a branch that Ruvi pushed, and says how one
//! stands (`docs/decisions/0003`).

use ruvi_plugin_sdk::protocol::{PullRequestState, PullRequestStateResult};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::curl::{Answer, Branch, Endpoint, Repository};
use crate::github::{
    Error, FORBIDDEN, GitHub, MOVED, NOT_FOUND, UNAUTHORIZED, is_no_permission, is_rate_limit,
    unexpected_status,
};
use crate::secret::Secret;

/// Longest description that GitHub takes.
const MAX_BODY_CHARS: usize = 65_536;
/// Ends a description that was longer.
const CUT_NOTICE: &str = "\n\n_The rest didn't fit here._\n";
pub const CREATED: u16 = 201;
/// GitHub understood the pull request, and doesn't want it.
const INVALID: u16 = 422;
/// How GitHub calls one that is open.
const OPEN: &str = "open";

/// What a new pull request says.
pub struct NewPull<'a> {
    pub base: &'a str,
    pub branch: &'a Branch,
    pub title: &'a str,
    pub body: &'a str,
}

impl NewPull<'_> {
    fn message(&self) -> Value {
        json!({
            "title": self.title,
            "head": self.branch.name(),
            "base": self.base,
            "body": fitted(self.body),
        })
    }
}

#[derive(Deserialize)]
struct Pull {
    number: u32,
    state: String,
    merged_at: Option<String>,
    head: Head,
    base: Base,
}

#[derive(Deserialize)]
struct Head {
    #[serde(rename = "ref")]
    branch: String,
    /// None for a copy that was deleted.
    repo: Option<Repo>,
}

#[derive(Deserialize)]
struct Base {
    #[serde(rename = "ref")]
    branch: String,
}

#[derive(Deserialize)]
struct Repo {
    full_name: String,
}

#[derive(Deserialize)]
struct Made {
    number: u32,
}

impl Pull {
    fn is_open(&self) -> bool {
        self.state == OPEN
    }

    fn is_of(&self, repository: &Repository, branch: &Branch) -> bool {
        let here = |repo: &Repo| repo.full_name.eq_ignore_ascii_case(repository.name());
        self.head.branch == branch.name() && self.head.repo.as_ref().is_some_and(here)
    }

    fn standing(&self) -> PullRequestState {
        if self.is_open() {
            PullRequestState::Open
        } else if self.merged_at.is_some() {
            PullRequestState::Merged
        } else {
            PullRequestState::Closed
        }
    }
}

impl GitHub {
    /// The number of the open pull request of `new.branch`: the one it has, as
    /// it is, or a new one. An open one into another base is an error: the
    /// user said yes to `new.base`.
    pub fn open_pull(
        &self,
        repository: &Repository,
        new: &NewPull,
        token: &Secret,
    ) -> Result<u32, Error> {
        if let Some(number) = self.open_one(repository, new, token)? {
            return Ok(number);
        }
        let answer = self
            .curl
            .send(Endpoint::NewPull(repository), token, &new.message())
            .map_err(Error::Network)?;
        match answer.status {
            CREATED => serde_json::from_slice(&answer.body)
                .map(|made: Made| made.number)
                .map_err(|_| Error::not_understood()),
            // Also for a branch that got one in the meantime.
            INVALID => self
                .open_one(repository, new, token)?
                .ok_or(Error::NotTaken),
            _ => Err(not_written(&answer)),
        }
    }

    /// How the newest pull request of `branch` stands. An open one comes first.
    pub fn pull_state(
        &self,
        repository: &Repository,
        branch: &Branch,
        token: Option<&Secret>,
    ) -> Result<PullRequestStateResult, Error> {
        let pulls = self.pulls_of(repository, branch, token)?;
        let newest = pulls.into_iter().max_by_key(|p| (p.is_open(), p.number));
        Ok(PullRequestStateResult {
            state: newest
                .as_ref()
                .map_or(PullRequestState::None, Pull::standing),
            number: newest.map(|pull| pull.number),
        })
    }

    fn open_one(
        &self,
        repository: &Repository,
        new: &NewPull,
        token: &Secret,
    ) -> Result<Option<u32>, Error> {
        let mut open = self.pulls_of(repository, new.branch, Some(token))?;
        open.retain(Pull::is_open);
        if let Some(pull) = open.iter().find(|pull| pull.base.branch == new.base) {
            return Ok(Some(pull.number));
        }
        match open.first() {
            Some(pull) => Err(Error::OtherBase(pull.number)),
            None => Ok(None),
        }
    }

    /// The pull requests that `branch` has or had. GitHub gives every pull request when it doesn't understand the filter,
    /// so each one is looked at again.
    fn pulls_of(
        &self,
        repository: &Repository,
        branch: &Branch,
        token: Option<&Secret>,
    ) -> Result<Vec<Pull>, Error> {
        let mut pulls: Vec<Pull> = self.get(Endpoint::PullsOf(repository, branch), token)?;
        pulls.retain(|pull| pull.is_of(repository, branch));
        Ok(pulls)
    }
}

/// Why GitHub didn't write what a signed-in user sent.
pub fn not_written(answer: &Answer) -> Error {
    match answer.status {
        UNAUTHORIZED => Error::Refused,
        _ if is_rate_limit(answer) => Error::TooManyQuestions { signed_in: true },
        NOT_FOUND => Error::OutOfReach,
        FORBIDDEN if is_no_permission(answer) => Error::OutOfReach,
        status if MOVED.contains(&status) => Error::Renamed,
        status => unexpected_status(status),
    }
}

/// `body`, cut at the end of a line when it is longer than GitHub takes.
fn fitted(body: &str) -> String {
    if body.chars().nth(MAX_BODY_CHARS).is_none() {
        return body.to_owned();
    }
    let room = MAX_BODY_CHARS - CUT_NOTICE.chars().count();
    let end = body
        .char_indices()
        .nth(room)
        .map_or(body.len(), |(at, _)| at);
    let start = &body[..end];
    let start = start.rfind('\n').map_or(start, |line| &start[..line]);
    format!("{}{CUT_NOTICE}", start.trim_end())
}

#[cfg(test)]
#[path = "opening_tests.rs"]
mod tests;
