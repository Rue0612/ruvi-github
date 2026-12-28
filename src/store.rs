//! The file with the sign-in, in the plugin's own data directory.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::secret::Secret;

const FILE: &str = "sign-in.json";
/// The next version of [`FILE`], while it is written.
const NEW_FILE: &str = "sign-in.json.new";
const LOCK_FILE: &str = "sign-in.lock";

/// A sign-in, as it is kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignIn {
    /// The App it is of: only that one can renew it.
    pub client_id: String,
    /// The name of the account.
    pub login: String,
    pub access: Secret,
    /// When the access token ends, in seconds since 1970.
    pub access_ends: u64,
    pub refresh: Secret,
    /// When the token that renews it ends.
    pub refresh_ends: u64,
}

/// The sign-in's file, and the lock beside it.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// `dir` is the plugin's data directory, which Ruvi keeps `0700` and
    /// closes to other plugins and agents.
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Waits until no other Ruvi window uses the sign-in.
    pub fn lock(&self) -> io::Result<Locked> {
        let lock = options().truncate(false).open(self.dir.join(LOCK_FILE))?;
        lock.lock()?;
        Ok(Locked {
            dir: self.dir.clone(),
            _lock: lock,
        })
    }
}

/// The only way to the file: two windows would use up each other's token.
pub struct Locked {
    dir: PathBuf,
    /// Unlocks when it closes.
    _lock: File,
}

impl Locked {
    /// The kept sign-in. A damaged one counts as none.
    pub fn load(&self) -> io::Result<Option<SignIn>> {
        match fs::read(self.dir.join(FILE)) {
            Ok(text) => Ok(serde_json::from_slice(&text).ok()),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Replaces the file in one step, so a crash leaves the old or the new.
    pub fn save(&self, sign_in: &SignIn) -> io::Result<()> {
        let new = self.dir.join(NEW_FILE);
        // One left by a crash could have other rights.
        remove(&new)?;
        let mut file = options().create_new(true).open(&new)?;
        file.write_all(&serde_json::to_vec(sign_in)?)?;
        file.sync_all()?;
        fs::rename(&new, self.dir.join(FILE))
    }

    pub fn delete(&self) -> io::Result<()> {
        remove(&self.dir.join(NEW_FILE))?;
        remove(&self.dir.join(FILE))
    }
}

/// Files only the user can read.
fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).create(true).mode(0o600);
    options
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(err) if err.kind() != ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
