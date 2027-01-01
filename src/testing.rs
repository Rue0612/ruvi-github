//! What several tests share: a directory of their own and a stand-in `curl`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

use crate::curl::Curl;
use crate::secret::Secret;
use crate::store::SignIn;

/// The App's id in the tests.
pub const CLIENT: &str = "Iv23test";
/// "Now" in the tests, in seconds since 1970.
pub const NOW: u64 = 1_800_000_000;

/// A directory that goes away with the value.
pub struct Dir(PathBuf);

impl Dir {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "ruvi-github-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `tests/fake-curl.sh` with its answers, in order; the last one repeats.
pub struct FakeCurl(Dir);

impl FakeCurl {
    pub fn new(answers: &[(u16, &str)]) -> Self {
        let dir = Dir::new();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-curl.sh");
        std::os::unix::fs::symlink(script, dir.path().join("curl")).unwrap();
        for (at, (status, body)) in answers.iter().enumerate() {
            let file = dir.path().join(format!("{}.answer", at + 1));
            fs::write(file, format!("{body}\n{status} 200")).unwrap();
        }
        Self(dir)
    }

    /// Makes call `n`, counted from 1, end with this exit code.
    pub fn fail(self, n: usize, code: i32) -> Self {
        fs::write(self.path(&format!("{n}.exit")), code.to_string()).unwrap();
        self
    }

    /// Makes call `n` wait for [`Self::let_go`].
    pub fn hold(self, n: usize) -> Self {
        fs::write(self.path(&format!("{n}.hold")), "").unwrap();
        self
    }

    pub fn let_go(&self, n: usize) {
        fs::remove_file(self.path(&format!("{n}.hold"))).unwrap();
    }

    pub fn curl(&self) -> Curl {
        Curl::new(self.path("curl"), Some("http://127.0.0.1:9".to_owned()))
    }

    fn path(&self, file: &str) -> PathBuf {
        self.0.path().join(file)
    }

    /// What call `n` got: `stdin`, `args` or `env`.
    pub fn got(&self, n: usize, what: &str) -> String {
        fs::read_to_string(self.path(&format!("{n}.{what}"))).unwrap()
    }

    /// The JSON that call `n` sends, read from its config the way `curl` reads it.
    pub fn sent(&self, n: usize) -> Value {
        let config = self.got(n, "stdin");
        let line = config
            .lines()
            .find_map(|line| line.strip_prefix("data-raw = \""))
            .unwrap();
        let mut json = String::new();
        let mut rest = line.strip_suffix('"').unwrap().chars();
        while let Some(c) = rest.next() {
            assert_ne!(c, '"', "the value ends early: {line}");
            json.push(if c == '\\' { rest.next().unwrap() } else { c });
        }
        serde_json::from_str(&json).unwrap()
    }

    pub fn calls(&self) -> usize {
        let made = |n: &usize| self.path(&format!("{n}.stdin")).exists();
        (1..=100).take_while(made).count()
    }
}

pub fn secret(text: &str) -> Secret {
    Secret::new(text.to_owned()).unwrap()
}

/// A sign-in whose tokens are still good.
pub fn signed_in() -> SignIn {
    SignIn {
        client_id: CLIENT.to_owned(),
        login: "octocat".to_owned(),
        access: secret("ghu_old"),
        access_ends: NOW + 3600,
        refresh: secret("ghr_old"),
        refresh_ends: NOW + 100_000,
    }
}

pub const TOKENS: &str = r#"{"access_token":"ghu_new","expires_in":28800,"refresh_token":"ghr_new","refresh_token_expires_in":15897600,"scope":"","token_type":"bearer"}"#;
/// How GitHub answers when the App has no permission for something.
pub const NO_KEYS: &str = r#"{"message":"Resource not accessible by integration"}"#;
pub const USER: &str = r#"{"login":"octocat"}"#;
pub const INSTALLED: &str = r#"{"total_count":1,"installations":[{"permissions":{"metadata":"read","pull_requests":"write"}}]}"#;
pub const NOT_INSTALLED: &str = r#"{"total_count":0,"installations":[]}"#;
pub const TOO_POWERFUL: &str = r#"{"total_count":1,"installations":[{"permissions":{"metadata":"read","pull_requests":"write","contents":"write"}}]}"#;
