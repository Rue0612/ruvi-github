//! The file with the sign-in, in the plugin's own data directory.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read as _, Seek as _, Write as _};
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
        let lock = options()
            .read(true)
            .truncate(false)
            .open(self.dir.join(LOCK_FILE))?;
        lock.lock()?;
        Ok(Locked {
            dir: self.dir.clone(),
            lock,
        })
    }
}

/// The only way to the file: two windows would use up each other's token.
pub struct Locked {
    dir: PathBuf,
    /// Unlocks when it closes. Holds how many times a sign-in was deleted.
    lock: File,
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
        fs::rename(&new, self.dir.join(FILE))?;
        self.sync()
    }

    /// How many times a sign-in was deleted. A sign-in that waits for the user
    /// compares it, so that signing out in another window ends it.
    pub fn sign_outs(&self) -> io::Result<u64> {
        let mut text = String::new();
        let mut lock = &self.lock;
        lock.rewind()?;
        lock.read_to_string(&mut text)?;
        Ok(text.parse().unwrap_or(0))
    }

    /// Deletes the sign-in, also one that can't be read.
    pub fn delete(&self) -> io::Result<()> {
        // First, so that a waiting sign-in ends even if the rest fails. And
        // the rest goes on without it, as on a full disk.
        let counted = self.count_sign_out();
        remove(&self.dir.join(NEW_FILE))?;
        remove(&self.dir.join(FILE))?;
        self.sync()?;
        counted
    }

    fn count_sign_out(&self) -> io::Result<()> {
        let count = self.sign_outs()?.saturating_add(1);
        let mut lock = &self.lock;
        // The number never gets shorter, so it covers the old one.
        lock.rewind()?;
        lock.write_all(count.to_string().as_bytes())
    }

    /// Makes a new or deleted name survive a power cut.
    fn sync(&self) -> io::Result<()> {
        File::open(&self.dir)?.sync_all()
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
