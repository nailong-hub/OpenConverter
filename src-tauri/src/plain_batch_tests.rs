use super::*;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "oc-desktop-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn input(&self, name: &str) -> Value {
        let file = self.0.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        // Same-format copy: no codec, GUI, real profile, or user media required.
        fs::write(&file, name.as_bytes()).unwrap();
        json!(file)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wav() -> ConvertConfig {
    ConvertConfig {
        format: "wav".into(),
        ..Default::default()
    }
}

#[test]
fn reentry_cannot_uncancel_the_owner_and_early_return_releases_it() {
    let control = Arc::new(BatchControl::default());
    let early_exit = || -> Result<(), String> {
        let owner = control.begin()?;
        control.cancel();
        assert!(control.begin().is_err());
        assert!(owner.cancelled.load(Ordering::SeqCst));
        Err("invalid request".into())
    };
    assert_eq!(early_exit().unwrap_err(), "invalid request");
    assert!(!control.begin().unwrap().cancelled.load(Ordering::SeqCst));
}

#[test]
fn cancel_keeps_the_active_copy_and_stops_future_starts() {
    let dir = Fixture::new();
    let files = [dir.input("a.wav"), dir.input("b.wav")];
    let control = Arc::new(BatchControl::default());
    let owner = control.begin().unwrap();
    let out = dir.0.join("out");
    let events = Mutex::new(Vec::new());
    let results = desktop_plain_batch(&files, &out, &wav(), 1, 7, &owner.cancelled, |event| {
        if event["stage"] == "encode" {
            control.cancel();
        }
        events.lock().unwrap().push(event);
    })
    .unwrap();
    assert!(out.join("a.wav").is_file());
    assert!(!out.join("b.wav").exists());
    assert!(results[0]["outputPath"].is_string());
    assert_eq!(results[1]["cancelled"], true);
    let emitted = events.into_inner().unwrap();
    let stages: Vec<_> = emitted
        .iter()
        .map(|e| e["stage"].as_str().unwrap())
        .collect();
    assert_eq!(stages, ["queued", "encode", "done", "queued", "cancelled"]);
    record_plain_history(&dir.0, &results, "wav");
    assert_eq!(read_history(&dir.0).len(), 1);
}

#[test]
fn concurrent_progress_binds_each_job_and_results_keep_input_order() {
    let dir = Fixture::new();
    let files = [
        dir.input("first/a.wav"),
        dir.input("second/a.wav"),
        dir.input("b.wav"),
    ];
    let out = dir.0.join("out");
    let events = Mutex::new(Vec::new());
    let results = desktop_plain_batch(&files, &out, &wav(), 3, 10, &AtomicBool::new(false), |e| {
        events.lock().unwrap().push(e);
    })
    .unwrap();
    let emitted = events.into_inner().unwrap();
    assert_eq!(results.len(), files.len());
    assert_eq!(fs::read(out.join("a.wav")).unwrap(), b"first/a.wav");
    assert!(results[1]["error"].is_string());
    for (i, file) in files.iter().enumerate() {
        let id = format!("job-{}", i + 11);
        assert_eq!(results[i]["jobId"], id);
        assert_eq!(&results[i]["inputPath"], file);
        let stages: Vec<_> = emitted
            .iter()
            .filter(|e| e["jobId"] == id)
            .map(|e| {
                assert_eq!(&e["filePath"], file);
                e["stage"].as_str().unwrap()
            })
            .collect();
        if i == 1 {
            assert_eq!(stages, ["queued", "error"]);
        } else {
            assert_eq!(stages, ["queued", "encode", "done"]);
        }
    }
    record_plain_history(&dir.0, &results, "wav");
    let mut history = read_history(&dir.0);
    history.reverse();
    assert_eq!(history.len(), 3);
    assert_eq!(history[0]["status"], "success");
    assert_eq!(history[1]["status"], "error");
    assert_eq!(history[2]["inputName"], "b.wav");
}

#[test]
fn mixed_inputs_fall_back_without_starting_any_plain_item() {
    let dir = Fixture::new();
    let out = dir.0.join("out");
    for other in [json!({"kind":"link"}), dir.input("notes.txt")] {
        let files = [dir.input("a.wav"), other];
        let results =
            desktop_plain_batch(&files, &out, &wav(), 2, 0, &AtomicBool::new(false), |_| {
                panic!("ineligible batch emitted progress");
            });
        assert!(results.is_none());
        assert!(!out.exists());
    }
}

#[test]
fn status_ytdlp_override_honors_explicit_empty_string_over_saved_config() {
    let mut cfg = default_config();
    cfg.insert("ytdlpPath".into(), json!(r"C:\Tools\yt-dlp.exe"));

    // Omitted payload or null field falls back to saved config.
    assert_eq!(
        status_ytdlp_override(None, &cfg),
        Some(PathBuf::from(r"C:\Tools\yt-dlp.exe"))
    );
    assert_eq!(
        status_ytdlp_override(Some(&json!({})), &cfg),
        Some(PathBuf::from(r"C:\Tools\yt-dlp.exe"))
    );
    assert_eq!(
        status_ytdlp_override(Some(&json!({ "ytdlpPath": null })), &cfg),
        Some(PathBuf::from(r"C:\Tools\yt-dlp.exe"))
    );

    // Explicit empty / whitespace string probes PATH only, never falls back to saved config.
    assert_eq!(status_ytdlp_override(Some(&json!({ "ytdlpPath": "" })), &cfg), None);
    assert_eq!(status_ytdlp_override(Some(&json!({ "ytdlpPath": "   " })), &cfg), None);

    // Explicit non-empty override wins over saved config.
    assert_eq!(
        status_ytdlp_override(Some(&json!({ "ytdlpPath": r"D:\Custom\yt-dlp.exe" })), &cfg),
        Some(PathBuf::from(r"D:\Custom\yt-dlp.exe"))
    );
}

#[test]
fn link_item_conversion_emits_queued_download_encode_done_and_records_history() {
    let dir = Fixture::new();
    let out = dir.0.join("out");
    let history_lock = Mutex::new(());
    let cancel = AtomicBool::new(false);
    let item = json!({
        "kind": "link",
        "platform": "youtube",
        "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "title": "Demo Song",
        "displayPath": "Demo Song",
    });
    let mut events = Vec::new();
    let expected_out = out.join("Demo Song.mp3");
    let expected_out_clone = expected_out.clone();

    let res = convert_link_item_with_runner(
        0,
        "job-42",
        &item,
        &out,
        &ConvertConfig {
            format: "mp3".into(),
            quality: "320k".into(),
            ..Default::default()
        },
        Some(Path::new(r"C:\Tools\yt-dlp.exe")),
        &[],
        &cancel,
        &dir.0,
        &history_lock,
        &mut |e| events.push(e),
        |req, _cancel, on_progress| {
            assert_eq!(req.url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
            assert_eq!(req.preferred_title.as_deref(), Some("Demo Song"));
            assert_eq!(req.ytdlp_path.as_deref(), Some(Path::new(r"C:\Tools\yt-dlp.exe")));
            assert_eq!(req.format, "mp3");
            on_progress(online_audio::OnlineProgress {
                stage: online_audio::OnlineStage::Download,
                percent: Some(45.0),
            });
            on_progress(online_audio::OnlineProgress {
                stage: online_audio::OnlineStage::Encode,
                percent: Some(10.0),
            });
            Ok(online_audio::OnlineConvertResult {
                canonical_url: req.url.clone(),
                platform: online_audio::Platform::Youtube,
                output_path: expected_out_clone,
                format: "mp3".into(),
                duration_ms: 1234,
            })
        },
    );

    let stages: Vec<_> = events.iter().map(|e| e["stage"].as_str().unwrap()).collect();
    assert_eq!(stages, ["queued", "download", "encode", "done"]);
    for ev in &events {
        assert_eq!(ev["jobId"], "job-42");
        assert_eq!(ev["filePath"], "Demo Song");
    }
    assert_eq!(res["outputPath"], expected_out.display().to_string());
    assert_eq!(res["durationMs"], 1234);

    let history = read_history(&dir.0);
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["status"], "success");
    assert_eq!(history[0]["outputPath"], expected_out.display().to_string());
    assert_eq!(history[0]["outputName"], "Demo Song.mp3");
}

#[test]
fn link_item_conversion_handles_cancel_and_error_with_exact_contract() {
    let dir = Fixture::new();
    let out = dir.0.join("out");
    let history_lock = Mutex::new(());
    let item = json!({
        "kind": "link",
        "url": "https://www.bilibili.com/video/BV1xx411c7mD",
        "title": "Clip",
        "displayPath": "Clip",
    });

    // 1. Pre-cancelled batch skips runner, emits queued -> cancelled, writes no history.
    let cancelled_flag = AtomicBool::new(true);
    let mut cancel_events = Vec::new();
    let cancelled = convert_link_item_with_runner(
        0,
        "job-1",
        &item,
        &out,
        &wav(),
        None,
        &[],
        &cancelled_flag,
        &dir.0,
        &history_lock,
        &mut |e| cancel_events.push(e),
        |_, _, _| panic!("pre-cancelled link item must not invoke runner"),
    );
    assert_eq!(cancelled["cancelled"], true);
    let stages: Vec<_> = cancel_events.iter().map(|e| e["stage"].as_str().unwrap()).collect();
    assert_eq!(stages, ["queued", "cancelled"]);
    assert!(read_history(&dir.0).is_empty());

    // 2. Mid-flight cancellation maps to cancelled without writing error history.
    let active = AtomicBool::new(false);
    let mut mid_events = Vec::new();
    let mid = convert_link_item_with_runner(
        1,
        "job-2",
        &item,
        &out,
        &wav(),
        None,
        &[],
        &active,
        &dir.0,
        &history_lock,
        &mut |e| mid_events.push(e),
        |_, _, on_progress| {
            on_progress(online_audio::OnlineProgress {
                stage: online_audio::OnlineStage::Download,
                percent: Some(20.0),
            });
            Err(online_audio::OnlineAudioError::new(
                online_audio::OnlineErrorCode::Cancelled,
                "已取消",
            ))
        },
    );
    assert_eq!(mid["cancelled"], true);
    let stages: Vec<_> = mid_events.iter().map(|e| e["stage"].as_str().unwrap()).collect();
    assert_eq!(stages, ["queued", "download", "cancelled"]);
    assert!(read_history(&dir.0).is_empty());

    // 3. Real error emits error with frontend_code and records error history.
    let mut err_events = Vec::new();
    let failed = convert_link_item_with_runner(
        2,
        "job-3",
        &item,
        &out,
        &wav(),
        None,
        &[],
        &active,
        &dir.0,
        &history_lock,
        &mut |e| err_events.push(e),
        |_, _, _| {
            Err(online_audio::OnlineAudioError::new(
                online_audio::OnlineErrorCode::AuthOrRestricted,
                "该视频需要登录或人机验证",
            ))
        },
    );
    assert_eq!(failed["errorCode"], "auth_required");
    assert_eq!(failed["error"], "该视频需要登录或人机验证");
    let stages: Vec<_> = err_events.iter().map(|e| e["stage"].as_str().unwrap()).collect();
    assert_eq!(stages, ["queued", "error"]);
    let history = read_history(&dir.0);
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["status"], "error");
    assert_eq!(history[0]["error"], "该视频需要登录或人机验证");
}
