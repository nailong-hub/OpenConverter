//! CLI regression runner for `openconverter-core`.
//! Never prints cookies, keys, UINs, GUIDs, or ekeys.

use openconverter_core::{convert_one, kgg_keys, qq_auth, ConvertConfig, SessionContext};
use openconverter_core::plain_batch::{default_jobs, run_plain_batch, MAX_JOBS};
use serde_json::json;
use std::path::PathBuf;

fn print_usage() {
    eprintln!(
        "convert: [--jobs N | --jobs=N] local plain audio workers (1..={MAX_JOBS}; default: available parallelism capped at {MAX_JOBS}, {} here)",
        default_jobs()
    );
    eprintln!(
        "Usage:\n  \
         openconverter-core probe-env\n  \
         openconverter-core convert --out <DIR> [--format flac] [--ffmpeg <PATH>] [--ffprobe <PATH>] [--ekey-cache <PATH>] [--no-lyrics] [--no-cover] <INPUT>..."
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        std::process::exit(2);
    }

    match args[0].as_str() {
        "probe-env" => {
            let qq_status = match qq_auth::extract_session_candidates() {
                Ok(cands) => json!({
                    "ok": true,
                    "source": cands[0].source,
                    "candidateCount": cands.len(),
                }),
                Err(e) => json!({ "ok": false, "error": e }),
            };
            let kgg_scan = kgg_keys::auto_scan_keys();
            let kgg_status = json!({
                "ok": !kgg_scan.keys.is_empty(),
                "dbCount": kgg_scan.matched_db_paths.len(),
                "keyCount": kgg_scan.keys.len(),
            });
            println!("{}", json!({ "qqmusic": qq_status, "kugou": kgg_status }));
        }
        "convert" => {
            let mut cfg = ConvertConfig::default();
            let mut out_dir: Option<PathBuf> = None;
            let mut inputs: Vec<PathBuf> = Vec::new();
            let mut jobs = None;
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    arg if arg == "--jobs" || arg.starts_with("--jobs=") => {
                        let value = if arg == "--jobs" {
                            i += 1;
                            args.get(i).map(String::as_str)
                        } else {
                            arg.strip_prefix("--jobs=")
                        };
                        let count = value.and_then(|v| v.parse::<usize>().ok());
                        if jobs.is_some() || !count.is_some_and(|n| (1..=MAX_JOBS).contains(&n)) {
                            eprintln!("Specify --jobs only once, with an integer from 1 to {MAX_JOBS}");
                            std::process::exit(2);
                        }
                        jobs = count;
                    }
                    "--out" => {
                        i += 1;
                        out_dir = args.get(i).map(PathBuf::from);
                    }
                    "--format" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            cfg.format = v.to_ascii_lowercase();
                        }
                    }
                    "--quality" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            cfg.quality = v.clone();
                        }
                    }
                    "--ffmpeg" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            cfg.ffmpeg_bin = PathBuf::from(v);
                        }
                    }
                    "--ffprobe" => {
                        i += 1;
                        if let Some(v) = args.get(i) {
                            cfg.ffprobe_bin = PathBuf::from(v);
                        }
                    }
                    "--ekey-cache" => {
                        i += 1;
                        cfg.qmc_ekey_cache_path = args.get(i).map(PathBuf::from);
                    }
                    "--kgg-keys" => {
                        i += 1;
                        cfg.kgg_keys_path = args.get(i).map(PathBuf::from);
                    }
                    "--no-lyrics" => cfg.lyrics_enabled = false,
                    "--no-cover" => cfg.online_cover_enabled = false,
                    other if other.starts_with("--") => {
                        eprintln!("Unknown flag: {other}");
                        std::process::exit(2);
                    }
                    path => inputs.push(PathBuf::from(path)),
                }
                i += 1;
            }
            let Some(out_dir) = out_dir else {
                eprintln!("--out <DIR> is required");
                std::process::exit(2);
            };
            if inputs.is_empty() {
                eprintln!("At least one <INPUT> path is required");
                std::process::exit(2);
            }

            let mut ctx = SessionContext::default();
            let mut completed = run_plain_batch(
                &inputs,
                &out_dir,
                &cfg.format,
                jobs.unwrap_or_else(default_jobs),
                |_, input, check| {
                    check?;
                    convert_one(input, &out_dir, &cfg, &mut Default::default())
                },
            )
            .map(Vec::into_iter);
            let mut failed = 0usize;
            for input in &inputs {
                let result = match &mut completed {
                    Some(results) => results.next().expect("one result per plain input"),
                    None => convert_one(input, &out_dir, &cfg, &mut ctx),
                };
                match result {
                    Ok(res) => {
                        println!("{}", json!({ "ok": true, "result": res }));
                    }
                    Err(err) => {
                        failed += 1;
                        println!(
                            "{}",
                            json!({
                                "ok": false,
                                "input": input.display().to_string(),
                                "error": err
                            })
                        );
                    }
                }
            }
            if failed > 0 {
                std::process::exit(1);
            }
        }
        _ => {
            print_usage();
            std::process::exit(2);
        }
    }
}
