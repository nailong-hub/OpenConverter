#![cfg(feature = "desktop")]

use openconverter_core::plain_batch::{default_jobs, run_plain_batch, MAX_JOBS};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "oc-batch-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, SeqCst)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn file(&self, relative: &str) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, relative).unwrap();
        path
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn default_is_available_parallelism_capped_at_four() {
    let available = std::thread::available_parallelism().map_or(1, usize::from);
    assert_eq!(default_jobs(), available.min(4));
}

#[test]
fn bounded_dispatch_preserves_order_and_individual_failures() {
    let tmp = Scratch::new();
    let files: Vec<_> = (0..12).map(|n| tmp.file(&format!("{n}.WAV"))).collect();
    for jobs in [1, 2, 3, 4, 20] {
        let active = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let values = run_plain_batch(&files, &tmp.0, "mp3", jobs, |i, path, check| {
            check.unwrap();
            assert_eq!(path, files[i]);
            peak.fetch_max(active.fetch_add(1, SeqCst) + 1, SeqCst);
            std::thread::sleep(Duration::from_millis(if i == 0 { 15 } else { 2 }));
            active.fetch_sub(1, SeqCst);
            if i == 2 {
                Err(i)
            } else {
                Ok(i)
            }
        })
        .unwrap();
        assert_eq!(values.len(), files.len());
        for (index, item) in values.into_iter().enumerate() {
            assert_eq!(item, if index == 2 { Err(index) } else { Ok(index) });
        }
        assert!((1..=jobs.min(MAX_JOBS)).contains(&peak.load(SeqCst)));
        assert_eq!(active.load(SeqCst), 0);
    }
}

#[test]
fn serial_fallback_never_starts_a_partial_batch() {
    let tmp = Scratch::new();
    let first = tmp.file("one.wav");
    for other in [
        tmp.file("notes.txt"),
        tmp.file("ambiguous.KGG.FLAC"),
        tmp.0.join("missing.wav"),
        PathBuf::from("https://example.invalid/two.wav"),
    ] {
        let ret = run_plain_batch(&[first.clone(), other], &tmp.0, "mp3", 2, |_, _, _| {
            panic!("unexpected dispatch")
        });
        assert!(ret.is_none());
    }
}

#[test]
fn dotted_names_are_plain_and_remote_destinations_do_not_dispatch() {
    let tmp = Scratch::new();
    let files = [tmp.file("track.live.flac")];
    let ret = run_plain_batch(&files, &tmp.0, "mp3", 2, |_, _, check| check);
    assert_eq!(ret, Some(vec![Ok(())]));
    for prefix in [r"/\", r"\/", r"\\", "//"] {
        let out = PathBuf::from(format!("{prefix}example.invalid/out"));
        assert!(run_plain_batch(&files, &out, "mp3", 2, |_, _, _| ()).is_none());
    }
}

#[test]
fn earlier_source_reserves_name_even_if_it_fails() {
    let tmp = Scratch::new();
    let files = [
        tmp.file("a/test.wav"),
        tmp.file("b/test.wav"),
        tmp.file("c/TEST.wav"),
    ];
    let checks = run_plain_batch(&files, &tmp.0, "mp3", 4, |_, _, check| check).unwrap();
    assert!(checks[0].is_ok());
    assert!(checks[1].is_err());
    assert_eq!(checks[2].is_err(), cfg!(windows));
}

#[test]
fn later_same_file_is_not_rejected_by_reservation() {
    let tmp = Scratch::new();
    let files = [tmp.file("test.wav"), tmp.file("test.mp3")];
    let checks = run_plain_batch(&files, &tmp.0, "mp3", 2, |_, _, check| check).unwrap();
    assert!(checks[1].is_ok());
    assert_eq!(fs::read(&files[1]).unwrap(), b"test.mp3");
}

#[test]
fn jobs_argument_accepts_both_syntaxes_and_rejects_out_of_range() {
    let temp = Scratch::new();
    let src = temp.file("test.wav");
    for (args, expected) in [
        (vec![], 0),
        (vec!["--jobs=1"], 0),
        (vec!["--jobs", "4"], 0),
        (vec!["--jobs=0"], 2),
        (vec!["--jobs=5"], 2),
        (vec!["--jobs=no"], 2),
        (vec!["--jobs"], 2),
        (vec!["--jobs=2", "--jobs=3"], 2),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_openconverter-core"))
            .current_dir(&temp.0)
            .args([
                "convert",
                "--no-cover",
                "--no-lyrics",
                "--format",
                "wav",
                "--out",
            ])
            .arg(&temp.0)
            .arg(&src)
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(expected), "{args:?}");
        assert_eq!(output.stdout.is_empty(), expected != 0);
    }
}
