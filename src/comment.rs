//! Adds the user's notes to a pull request, as one comment
//! (`docs/decisions/0004`).

use serde::Deserialize;
use serde_json::json;

use crate::curl::{Endpoint, Repository};
use crate::github::{Error, GitHub};
use crate::opening::{CREATED, not_written};
use crate::secret::Secret;

#[derive(Deserialize)]
struct Made {
    id: u64,
}

impl GitHub {
    /// The id of the new comment with `body` on pull request `number`. Asked
    /// once: a second call would add a second comment.
    pub fn add_comment(
        &self,
        repository: &Repository,
        number: u32,
        body: &str,
        token: &Secret,
    ) -> Result<u64, Error> {
        let endpoint = Endpoint::NewComment(repository, number);
        let answer = self
            .curl
            .send(endpoint, token, &json!({ "body": body }))
            .map_err(Error::Network)?;
        if answer.status != CREATED {
            return Err(not_written(&answer));
        }
        serde_json::from_slice(&answer.body)
            .map(|made: Made| made.id)
            .map_err(|_| Error::not_understood())
    }
}

#[cfg(test)]
#[path = "comment_tests.rs"]
mod tests;
