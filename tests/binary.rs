//! The real program, alone.

use std::process::{Command, Stdio};

const PLUGIN: &str = env!("CARGO_BIN_EXE_ruvi-github");

#[test]
fn version_and_help_work_without_ruvi() {
    let version = Command::new(PLUGIN).arg("--version").output().unwrap();
    let expected = format!("ruvi-github {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(String::from_utf8(version.stdout).unwrap(), expected);
    let help = Command::new(PLUGIN).arg("--help").output().unwrap();
    assert!(String::from_utf8(help.stdout).unwrap().contains("Usage:"));
    let unknown = Command::new(PLUGIN).arg("--nope").output().unwrap();
    assert!(!unknown.status.success());
}

#[test]
fn it_ends_when_ruvi_goes_away() {
    let status = Command::new(PLUGIN).stdin(Stdio::null()).status().unwrap();
    assert!(status.success());
}
