//! Bounded dispatch for local plain audio. The caller owns conversion, progress and cancellation.
use crate::PLAIN_AUDIO_EXTS;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;

pub const MAX_JOBS: usize = 4;

/// Default for local plain batches; explicit CLI overrides use 1..=MAX_JOBS.
pub fn default_jobs() -> usize {
    thread::available_parallelism().map_or(1, |n| n.get().min(MAX_JOBS))
}

fn remote_path(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy();
    text.contains("://") || matches!(text.as_bytes(), [b'/' | b'\\', b'/' | b'\\', ..])
}

fn local_plain_file(path: &Path) -> bool {
    if remote_path(path) {
        return false;
    }
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    // This declared compound suffix is not ordinary FLAC; retain serial handling.
    if ext.eq_ignore_ascii_case("flac")
        && path
            .file_stem()
            .and_then(|stem| Path::new(stem).extension())
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case("kgg"))
    {
        return false;
    }
    PLAIN_AUDIO_EXTS
        .iter()
        .any(|suffix| suffix[1..].eq_ignore_ascii_case(ext))
        && path.is_file()
}

/// Return `None` without calling `task` if any input needs the original serial route.
/// Otherwise invoke the callback once per input (including reservation errors),
/// and return its values in input order. Check cancellation before starting work.
/// The final no-replace publish in the converter is still required for external races.
pub fn run_plain_batch<R: Send>(
    inputs: &[PathBuf],
    out: &Path,
    format: &str,
    jobs: usize,
    task: impl Fn(usize, &Path, Result<(), String>) -> R + Sync,
) -> Option<Vec<R>> {
    if remote_path(out) || !inputs.iter().all(|p| local_plain_file(p)) {
        return None;
    }
    // Match pipeline.rs naming. Existing targets are decided there: they may be
    // the same-file no-op of a later input, rather than a conflicting new write.
    let mut claimed = HashSet::new();
    let mut work = Vec::with_capacity(inputs.len());
    for (index, input) in inputs.iter().enumerate() {
        let stem = input.file_stem()?.to_string_lossy();
        let name = format!("{stem}.{format}");
        #[cfg(windows)]
        let key = name.to_uppercase();
        #[cfg(not(windows))]
        let key = name.clone();
        let check = if claimed.insert(key) || out.join(&name).exists() {
            Ok(())
        } else {
            Err(format!(
                "Output already reserved: {}",
                out.join(name).display()
            ))
        };
        work.push((index, input.as_path(), check));
    }
    let workers = jobs.clamp(1, MAX_JOBS).min(work.len());
    if workers <= 1 {
        return Some(
            work.into_iter()
                .map(|(i, path, check)| task(i, path, check))
                .collect(),
        );
    }

    // Workers share only the next task, never a converter or a running job.
    let pending = Mutex::new(work.into_iter());
    let drain = || {
        let mut finished = Vec::new();
        loop {
            let item = pending.lock().unwrap().next();
            let Some((index, path, check)) = item else {
                break;
            };
            finished.push((index, task(index, path, check)));
        }
        finished
    };
    let mut results = thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 1..workers {
            // If resources are scarce, the calling thread still drains the queue.
            let Ok(handle) = thread::Builder::new().spawn_scoped(scope, &drain) else {
                break;
            };
            handles.push(handle);
        }
        let mut all = drain();
        for handle in handles {
            all.extend(handle.join().unwrap());
        }
        all
    });
    results.sort_unstable_by_key(|(index, _)| *index);
    Some(results.into_iter().map(|(_, result)| result).collect())
}
