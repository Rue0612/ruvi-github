use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use super::*;
use crate::testing::{Dir, signed_in};

#[test]
fn a_sign_in_is_kept_in_a_file_only_the_user_can_read() {
    let dir = Dir::new();
    let store = Store::new(dir.path().to_owned());
    let locked = store.lock().unwrap();
    assert_eq!(locked.load().unwrap(), None);
    locked.save(&signed_in()).unwrap();
    assert_eq!(locked.load().unwrap(), Some(signed_in()));
    for entry in fs::read_dir(dir.path()).unwrap() {
        let mode = entry.unwrap().metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_file_left_by_a_crash_is_not_reused_with_its_rights() {
    let dir = Dir::new();
    let left = dir.path().join(NEW_FILE);
    fs::write(&left, "ghu_half").unwrap();
    fs::set_permissions(&left, fs::Permissions::from_mode(0o644)).unwrap();
    let store = Store::new(dir.path().to_owned());
    store.lock().unwrap().save(&signed_in()).unwrap();
    assert!(!left.exists());
    let mode = fs::metadata(dir.path().join(FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn deleting_leaves_no_token_behind() {
    let dir = Dir::new();
    let store = Store::new(dir.path().to_owned());
    let locked = store.lock().unwrap();
    locked.delete().unwrap();
    locked.save(&signed_in()).unwrap();
    fs::write(dir.path().join(NEW_FILE), "ghu_half").unwrap();
    locked.delete().unwrap();
    assert_eq!(locked.load().unwrap(), None);
    let left: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, [LOCK_FILE]);
}

#[test]
fn every_sign_out_is_counted() {
    let dir = Dir::new();
    let count = || {
        let store = Store::new(dir.path().to_owned());
        store.lock().unwrap().sign_outs().unwrap()
    };
    assert_eq!(count(), 0);
    for expected in 1..=11 {
        let store = Store::new(dir.path().to_owned());
        store.lock().unwrap().delete().unwrap();
        assert_eq!(count(), expected);
    }
}

/// Another window that waits must hear of a sign-out that fails halfway.
#[test]
fn a_sign_out_that_fails_is_counted_too() {
    let dir = Dir::new();
    fs::create_dir(dir.path().join(FILE)).unwrap();
    let locked = Store::new(dir.path().to_owned()).lock().unwrap();
    assert!(locked.delete().is_err());
    assert_eq!(locked.sign_outs().unwrap(), 1);
}

#[test]
fn a_damaged_file_is_no_sign_in() {
    let dir = Dir::new();
    fs::write(dir.path().join(FILE), "{").unwrap();
    let store = Store::new(dir.path().to_owned());
    assert_eq!(store.lock().unwrap().load().unwrap(), None);
}

/// Two Ruvi windows each have a plugin. A token that renews works once, so
/// only one of them may read, renew and save at a time.
#[test]
fn a_second_window_waits_for_the_first() {
    let dir = Dir::new();
    let first = Store::new(dir.path().to_owned()).lock().unwrap();
    let second = Store::new(dir.path().to_owned());
    let (sender, receiver) = mpsc::channel();
    let window = thread::spawn(move || {
        let locked = second.lock().unwrap();
        sender.send(locked.load().unwrap()).unwrap();
    });
    let early = receiver.recv_timeout(Duration::from_millis(100));
    assert!(early.is_err(), "the lock was not held");
    first.save(&signed_in()).unwrap();
    drop(first);
    assert_eq!(receiver.recv().unwrap(), Some(signed_in()));
    window.join().unwrap();
}
