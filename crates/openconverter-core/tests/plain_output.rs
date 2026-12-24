#![cfg(feature = "desktop")]

use openconverter_core::{convert_one, ConvertConfig, SessionContext};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "oc-plain-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy(input: &Path, dest: &Path) -> bool {
    let cfg = ConvertConfig {
        format: "wav".into(),
        lyrics_enabled: false,
        online_cover_enabled: false,
        ..Default::default()
    };
    convert_one(input, dest, &cfg, &mut SessionContext::default()).is_ok()
}

#[test]
fn same_path_is_a_noop_and_existing_copy_is_protected() {
    let tmp = Scratch::new();
    let input = tmp.0.join("x.wav");
    let dest = tmp.0.join("out");
    fs::write(&input, b"source").unwrap();
    assert!(copy(&input, &tmp.0));
    assert_eq!(fs::read(&input).unwrap(), b"source");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("x.wav"), b"keep").unwrap();
    assert!(!copy(&input, &dest));
    assert_eq!(fs::read(dest.join("x.wav")).unwrap(), b"keep");
}

#[test]
fn competing_copies_publish_only_one_complete_file() {
    let tmp = Scratch::new();
    let dest = tmp.0.join("out");
    let gate = std::sync::Barrier::new(2);
    let run = |dir: &str| {
        let folder = tmp.0.join(dir);
        fs::create_dir(&folder).unwrap();
        let input = folder.join("x.wav");
        fs::write(&input, dir).unwrap();
        gate.wait();
        copy(&input, &dest)
    };
    let (a, b) = std::thread::scope(|s| {
        let first = s.spawn(|| run("first"));
        let second = run("second");
        (first.join().unwrap(), second)
    });
    assert_ne!(a, b);
    let winner = fs::read_to_string(dest.join("x.wav")).unwrap();
    assert_eq!(winner, if a { "first" } else { "second" });
    assert_eq!(fs::read_dir(dest).unwrap().count(), 1);
}

#[test]
fn rejects_path_like_format_without_creating_nested_outputs() {
    let tmp = Scratch::new();
    let input = tmp.0.join("x.wav");
    let dest = tmp.0.join("out");
    fs::write(&input, b"test").unwrap();
    let cfg = ConvertConfig {
        format: "mp3/subdir".into(),
        ffmpeg_bin: tmp.0.join("missing-encoder"),
        lyrics_enabled: false,
        online_cover_enabled: false,
        ..Default::default()
    };
    assert!(convert_one(&input, &dest, &cfg, &mut SessionContext::default()).is_err());
    assert_eq!(fs::read_dir(dest).unwrap().count(), 0);
}

#[test]
fn failed_encoder_leaves_no_output_or_staging_directory() {
    let tmp = Scratch::new();
    let input = tmp.0.join("x.wav");
    let dest = tmp.0.join("out");
    fs::write(&input, b"test").unwrap();
    let cfg = ConvertConfig {
        format: "mp3".into(),
        ffmpeg_bin: tmp.0.join("missing-encoder"),
        lyrics_enabled: false,
        online_cover_enabled: false,
        ..Default::default()
    };
    assert!(convert_one(&input, &dest, &cfg, &mut SessionContext::default()).is_err());
    assert_eq!(fs::read_dir(dest).unwrap().count(), 0);
    assert_eq!(fs::read(input).unwrap(), b"test");
}
