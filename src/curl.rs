//! The calls to GitHub, made by the system's `curl` through Ruvi's filter
//! (`:help plugin-sites`).

use std::fmt::Write as _;
use std::io::{self, Read, Write as _};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use serde_json::Value;

use crate::secret::Secret;

/// The system's own `curl`, not one that comes first in `$PATH`.
pub const CURL: &str = "/usr/bin/curl";
/// `-q` leaves the user's `.curlrc` out, and works only as the first argument.
/// Everything else comes by stdin: other programs can read the arguments.
const ARGS: [&str; 3] = ["-q", "--config", "-"];
/// Largest answer read, in bytes. A page of installations is the longest.
const MAX_ANSWER: usize = 1024 * 1024;
/// The same for a list of pull requests: 100 of them, each with a text of up
/// to 65,536 characters, which can take 256 KiB. One usually takes 20 KiB.
const MAX_LIST: usize = 32 * 1024 * 1024;
/// How the name of each branch starts that Ruvi makes.
const BRANCH_PREFIX: &str = "ruvi/";
/// Longest part of the name of a repository or a branch.
const MAX_NAME: usize = 100;
/// How the filter refuses a site that isn't in `sites`.
const FILTER_REFUSED: &str = "403";

/// Every address the plugin can call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint<'a> {
    /// Starts a sign-in.
    DeviceCode,
    /// Gives the tokens of a sign-in, or new ones for an old one.
    AccessToken,
    /// Who the token is of.
    User,
    /// Where the App is installed, and what it may do there.
    Installations,
    /// The account's SSH keys, which the App must not see.
    SshKeys,
    /// The open pull requests of a repository.
    Pulls(&'a Repository),
    /// The pull requests that a branch of the repository has or had.
    PullsOf(&'a Repository, &'a Branch),
    /// Opens a pull request.
    NewPull(&'a Repository),
    /// Adds a comment to the pull request with this number.
    NewComment(&'a Repository, u32),
}

/// A repository on GitHub, `owner/name`, with nothing in it that would change
/// the address it becomes part of.
#[derive(Debug, PartialEq, Eq)]
pub struct Repository(String);

impl Repository {
    /// `None` when `name` isn't the name of a repository.
    pub fn new(name: &str) -> Option<Self> {
        let allowed = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
        let is_part = |part: &str| {
            (1..=MAX_NAME).contains(&part.len())
                && part.bytes().all(allowed)
                && ![".", ".."].contains(&part)
        };
        let (owner, repository) = name.split_once('/')?;
        (is_part(owner) && is_part(repository)).then(|| Self(name.to_owned()))
    }

    pub fn name(&self) -> &str {
        &self.0
    }

    fn owner(&self) -> &str {
        self.0.split('/').next().unwrap_or_default()
    }
}

/// A branch that Ruvi makes for a pull request, `ruvi/<name>`, with nothing in
/// it that would change the address it becomes part of.
#[derive(Debug, PartialEq, Eq)]
pub struct Branch(String);

impl Branch {
    /// `None` when `name` isn't the name of such a branch.
    pub fn new(name: &str) -> Option<Self> {
        let allowed = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
        let own = name.strip_prefix(BRANCH_PREFIX)?;
        let is_own = (1..=MAX_NAME).contains(&own.len()) && own.bytes().all(allowed);
        is_own.then(|| Self(name.to_owned()))
    }

    pub fn name(&self) -> &str {
        &self.0
    }
}

impl Endpoint<'_> {
    fn url(self) -> String {
        let fixed = match self {
            Self::DeviceCode => "https://github.com/login/device/code",
            Self::AccessToken => "https://github.com/login/oauth/access_token",
            Self::User => "https://api.github.com/user",
            Self::Installations => "https://api.github.com/user/installations?per_page=100",
            Self::SshKeys => "https://api.github.com/user/keys?per_page=1",
            Self::Pulls(Repository(name)) => {
                return format!(
                    "https://api.github.com/repos/{name}/pulls?state=open&sort=updated&direction=desc&per_page=100"
                );
            }
            Self::PullsOf(repository, Branch(branch)) => {
                let (name, owner) = (repository.name(), repository.owner());
                return format!(
                    "https://api.github.com/repos/{name}/pulls?head={owner}:{branch}&state=all&sort=created&direction=desc&per_page=100"
                );
            }
            Self::NewPull(Repository(name)) => {
                return format!("https://api.github.com/repos/{name}/pulls");
            }
            // For GitHub a pull request is an issue too. Its other address for
            // comments, `reviews`, also approves.
            Self::NewComment(Repository(name), number) => {
                return format!("https://api.github.com/repos/{name}/issues/{number}/comments");
            }
        };
        fixed.to_owned()
    }

    /// The largest answer that is read.
    const fn limit(self) -> usize {
        match self {
            Self::Pulls(_) | Self::PullsOf(..) => MAX_LIST,
            _ => MAX_ANSWER,
        }
    }
}

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Ruvi gave no way out, because `sites` is empty.
    NoFilter,
    /// `curl` couldn't start.
    NoCurl,
    /// Ruvi's filter refused the site.
    Blocked,
    /// GitHub couldn't be reached, or isn't who it says.
    Unreachable,
    /// The answer is too large or cut.
    Unreadable,
}

/// GitHub's answer.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Runs `curl` once per call.
pub struct Curl {
    program: PathBuf,
    proxy: Option<String>,
}

impl Curl {
    /// `proxy` is the address of Ruvi's filter.
    pub fn new(program: PathBuf, proxy: Option<String>) -> Self {
        Self { program, proxy }
    }

    /// Sends a form, with no token.
    pub fn post(&self, endpoint: Endpoint, form: &[(&str, &str)]) -> Result<Answer, Failure> {
        self.call(config(endpoint, None, form), endpoint.limit())
    }

    /// Asks something, as the user when there is a token.
    pub fn get(&self, endpoint: Endpoint, token: Option<&Secret>) -> Result<Answer, Failure> {
        self.call(config(endpoint, token, &[]), endpoint.limit())
    }

    /// Sends JSON, as the user.
    pub fn send(
        &self,
        endpoint: Endpoint,
        token: &Secret,
        json: &Value,
    ) -> Result<Answer, Failure> {
        self.call(json_config(endpoint, token, json), endpoint.limit())
    }

    fn call(&self, config: Option<String>, limit: usize) -> Result<Answer, Failure> {
        let config = config.ok_or(Failure::Unreadable)?;
        let proxy = self.proxy.as_ref().ok_or(Failure::NoFilter)?;
        let mut child = Command::new(&self.program)
            .args(ARGS)
            .env_clear()
            .env("HTTPS_PROXY", proxy)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Failure::NoCurl)?;
        let output = exchange(&mut child, &config, limit);
        if !matches!(&output, Ok(output) if output.len() <= limit) {
            let _ = child.kill();
        }
        let done = child.wait().is_ok_and(|status| status.success());
        let output = output.map_err(|_| Failure::Unreachable)?;
        if output.len() > limit {
            return Err(Failure::Unreadable);
        }
        parse(&output, done)
    }
}

/// Gives `curl` its config and reads what it prints, a little over `limit` at
/// most.
fn exchange(child: &mut Child, config: &str, limit: usize) -> io::Result<Vec<u8>> {
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(config.as_bytes())?;
    }
    let mut output = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        stdout.take(limit as u64 + 1).read_to_end(&mut output)?;
    }
    Ok(output)
}

/// Splits the body from the last line, which `write-out` adds: GitHub's
/// status and the filter's.
fn parse(output: &[u8], done: bool) -> Result<Answer, Failure> {
    let failure = if done {
        Failure::Unreadable
    } else {
        Failure::Unreachable
    };
    let end = output.iter().rposition(|&b| b == b'\n').ok_or(failure)?;
    let (status, filter) = std::str::from_utf8(&output[end + 1..])
        .ok()
        .and_then(|line| line.split_once(' '))
        .ok_or(failure)?;
    if filter == FILTER_REFUSED {
        return Err(Failure::Blocked);
    }
    if !done {
        return Err(failure);
    }
    Ok(Answer {
        status: status.parse().map_err(|_| failure)?,
        body: output[..end].to_vec(),
    })
}

/// The config of one call, or `None` with a value that could end its quotes
/// and add an option.
fn config(endpoint: Endpoint, token: Option<&Secret>, form: &[(&str, &str)]) -> Option<String> {
    let mut text = format!(
        "url = \"{}\"\n\
         proto = \"=https\"\n\
         tlsv1.2\n\
         silent\n\
         connect-timeout = 10\n\
         max-time = 20\n\
         write-out = \"\\n%{{http_code}} %{{http_connect}}\"\n\
         header = \"Accept: application/json\"\n\
         user-agent = \"ruvi-github/{}\"\n",
        endpoint.url(),
        env!("CARGO_PKG_VERSION"),
    );
    if let Some(token) = token {
        let _ = writeln!(
            text,
            "header = \"Authorization: Bearer {}\"",
            token.expose()
        );
    }
    for (name, value) in form {
        if value.contains(['"', '\\']) || value.contains(char::is_control) {
            return None;
        }
        let _ = writeln!(text, "data-urlencode = \"{name}={value}\"");
    }
    Some(text)
}

/// The config of a call that sends `json`. Its text has no line breaks, which
/// JSON writes as `\n`. `data-raw` never reads a file, whatever it starts with.
fn json_config(endpoint: Endpoint, token: &Secret, json: &Value) -> Option<String> {
    let mut text = config(endpoint, Some(token), &[])?;
    let json = json.to_string().replace('\\', r"\\").replace('"', "\\\"");
    let _ = writeln!(
        text,
        "header = \"Content-Type: application/json\"\ndata-raw = \"{json}\""
    );
    Some(text)
}

#[cfg(test)]
#[path = "curl_tests.rs"]
mod tests;
