use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
    time::Duration,
};
use tempfile::{TempDir, tempdir};
use tiny_http::{Response, Server};
use voicebrief_rs::{
    CHUNK_LIMIT, Config, Level, Options, run_voicebrief, segment_seconds, summarize_text,
    video_to_audio,
};

const SECRET: &str = "offline-secret-do-not-log";
struct Call {
    endpoint: String,
    data: Vec<u8>,
}
impl Call {
    fn body(&self) -> Value {
        assert_eq!(self.endpoint, "/v1/chat/completions");
        serde_json::from_slice(&self.data).unwrap()
    }
    fn speech(&self, model: &str, bytes: &[u8]) {
        assert_eq!(self.endpoint, "/v1/audio/transcriptions");
        assert!(
            self.data
                .windows(model.len())
                .any(|s| s == model.as_bytes())
        );
        // Locate the exact audio payload, including its initial bytes on retry.
        let header = b"\r\n\r\n";
        let offset = self
            .data
            .windows(header.len())
            .enumerate()
            .find_map(|(i, w)| {
                (w == header && self.data[i + 4..].starts_with(bytes)).then_some(i + 4)
            })
            .unwrap();
        assert!(self.data[offset + bytes.len()..].starts_with(b"\r\n--"));
    }
}
type Reply = (u16, Value);
fn speech(s: &str) -> Reply {
    (200, json!({"text":s}))
}
fn chat(s: &str) -> Reply {
    (
        200,
        json!({"choices":[{"message":{"content":s},"finish_reason":"stop"}]}),
    )
}
fn failure() -> Reply {
    (429, json!({"error":"private test reply"}))
}

struct TestApi {
    cfg: Config,
    handle: thread::JoinHandle<Vec<Call>>,
}
impl TestApi {
    fn new(replies: Vec<Reply>) -> Self {
        let server = Server::http("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}/v1", server.server_addr());
        let handle = thread::spawn(move || {
            let mut calls = Vec::new();
            for (status, reply) in replies {
                let mut req = server
                    .recv_timeout(Duration::from_secs(30))
                    .unwrap()
                    .expect("Missing local request");
                assert_eq!(req.method().as_str(), "POST");
                assert!(req.headers().iter().any(|h| h.field.equiv("Authorization")
                    && h.value.as_str() == format!("Bearer {SECRET}")));
                let mut data = Vec::new();
                req.as_reader().read_to_end(&mut data).unwrap();
                calls.push(Call {
                    endpoint: req.url().into(),
                    data,
                });
                req.respond(Response::from_string(reply.to_string()).with_status_code(status))
                    .unwrap();
            }
            calls
        });
        Self {
            cfg: Config {
                api_key: SECRET.into(),
                model: "gpt-6-luna".into(),
                base_url,
                log_level: Level::Info,
            },
            handle,
        }
    }
    fn calls(self) -> Vec<Call> {
        self.handle.join().unwrap()
    }
}

fn cli(dir: &Path) -> Command {
    let binary = std::env::var_os("VOICEBRIEF_TEST_BIN")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_voicebrief-rs").into());
    let mut cmd = Command::new(binary);
    cmd.current_dir(dir)
        .env("HOME", dir)
        .env("USERPROFILE", dir)
        .env("GDK_BACKEND", "x11")
        .env_remove("VOICEBRIEF_LOG_LEVEL")
        .env_remove("VOICEBRIEF_ENV_FILE")
        .env_remove("OPENAI_API_KEY")
        .env_remove("OPENAI_MODEL")
        .env("OPENAI_BASE_URL", "http://127.0.0.1:1/v1")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY");
    if let Some(path) = std::env::var_os("VOICEBRIEF_TEST_PATH") {
        cmd.env("PATH", path);
    }
    cmd
}
fn status(out: &Output, expected: i32) {
    let logs = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(expected), "{logs}");
    assert!(!logs.contains(SECRET) && !logs.contains("private test reply"));
}
fn media(path: &Path, args: &[&str]) {
    assert!(
        Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error"])
            .args(args)
            .arg(path)
            .status()
            .unwrap()
            .success()
    );
}
fn sample() -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let src = dir.path().join("café meeting.v2.wav");
    media(
        &src,
        &["-f", "lavfi", "-i", "sine=frequency=600:duration=0.15"],
    );
    (dir, src)
}
#[test]
fn cli_contract() {
    let root = tempdir().unwrap();
    for (args, code) in [
        (vec!["--help"], 0),
        (vec![], 2),
        (vec!["--gui", "a.mp3"], 2),
        (vec!["-g", "--verbose"], 2),
        #[cfg(target_os = "linux")]
        (vec!["-g"], 1),
        (vec!["a.mp3", "--prompt-file", "missing"], 1),
        (
            vec!["a.mp3", "--custom-instructions", "x", "--prompt-file", "p"],
            1,
        ),
        (vec!["a.mp3", "--log-level", "invalid"], 2),
        (vec!["missing.wav"], 1),
    ] {
        let out = cli(root.path())
            .args(&args)
            .env("PATH", "")
            .output()
            .unwrap();
        status(&out, code);
    }
}
#[test]
fn rejects_documents_and_invalid_sources_before_output_or_request() {
    let dir = tempdir().unwrap();
    let dest = dir.path().join("unused");
    let server = Server::http("127.0.0.1:0").unwrap();
    for name in [
        "f.DOCX",
        "f.xlsx",
        "f.pptx",
        "f.mp3",
        "empty.wav",
        "bad.mp4",
        "folder",
    ] {
        let src = dir.path().join(name);
        match name {
            "folder" => fs::create_dir(&src).unwrap(),
            "empty.wav" => fs::write(&src, []).unwrap(),
            _ => fs::write(&src, b"PK\x03\x04this is not a recording").unwrap(),
        }
        let out = cli(dir.path())
            .env(
                "OPENAI_BASE_URL",
                format!("http://{}/v1", server.server_addr()),
            )
            .env("OPENAI_API_KEY", SECRET)
            .arg(&src)
            .arg(&dest)
            .arg("-v")
            .output()
            .unwrap();
        status(&out, 1);
        assert!(!dest.exists());
        assert!(server.try_recv().unwrap().is_none());
    }
}
#[test]
fn fallback_both_modes_configuration_and_prompts() {
    let (dir, src) = sample();
    let work = dir.path().join("nested");
    fs::create_dir(&work).unwrap();
    fs::write(
        dir.path().join(".env"),
        format!("OPENAI_API_KEY={SECRET}\nOPENAI_MODEL=wrong\nVOICEBRIEF_LOG_LEVEL=WARNING\n"),
    )
    .unwrap();
    fs::write(work.join("prompt.txt"), "  Retain IDs ✓  \n").unwrap();
    let raw = " word".repeat(4001);
    let api = TestApi::new(vec![
        failure(),
        speech(&raw),
        chat("A"),
        chat("B"),
        chat("C"),
        chat("D"),
    ]);
    let out = cli(&work)
        .env("OPENAI_MODEL", "override")
        .env("OPENAI_BASE_URL", &api.cfg.base_url)
        .arg(&src)
        .args(["out", "-omV", "--prompt-file", "prompt.txt"])
        .output()
        .unwrap();
    status(&out, 0);
    let logs = String::from_utf8_lossy(&out.stderr);
    assert!(logs.contains("DEBUG") && !logs.contains("Retain IDs") && !logs.contains("word word"));
    let bytes = fs::read(&src).unwrap();
    let calls = api.calls();
    calls[0].speech("whisper-1", &bytes);
    calls[1].speech("gpt-4o-mini-transcribe", &bytes);
    let bodies: Vec<_> = calls[2..].iter().map(Call::body).collect();
    for (i, b) in bodies.iter().enumerate() {
        assert_eq!(b["model"], "override");
        let system = b["messages"][0]["content"].as_str().unwrap();
        assert!(system.ends_with("Additional user instructions:\nRetain IDs ✓"));
        assert_eq!(system.contains("markdown"), i >= 2);
        assert_eq!(b["messages"][1], bodies[i % 2]["messages"][1]);
    }
    let file = |s: &str| fs::read_to_string(work.join("out").join(s)).unwrap();
    assert_eq!(file("transcription_café meeting.v2.txt"), raw);
    assert_eq!(
        file("optimized_transcription_café meeting.v2.txt"),
        "A\n\nB"
    );
    assert_eq!(
        file("full_md_transcription_café meeting.v2.md"),
        "C\n\n---\n\nD"
    );
}
#[test]
fn plain_and_repeated_runs_preserve_previous_outputs() {
    let (_dir, src) = sample();
    let api = TestApi::new(vec![speech("first"), speech("second")]);
    let mut opts = Options::new(src);
    let first = run_voicebrief(&opts, &api.cfg, &|_, _| {}).unwrap();
    assert!(
        !first.extracted_audio
            && first.markdown_transcript.is_none()
            && first.optimized_transcript.is_none()
    );
    opts.auto_detect_video = false;
    let second = run_voicebrief(&opts, &api.cfg, &|_, _| {}).unwrap();
    assert_eq!(
        second.transcripts[0].text_path.file_name().unwrap(),
        "transcription_café meeting.v2_1.txt"
    );
    assert_eq!(
        fs::read_to_string(&first.transcripts[0].text_path).unwrap(),
        "first"
    );
    assert_eq!(api.calls().len(), 2);
}
#[test]
fn incomplete_or_failed_text_keeps_only_raw() {
    for reply in [
        failure(),
        (
            200,
            json!({"choices":[{"message":{"content":"partial"},"finish_reason":"length"}]}),
        ),
        (
            200,
            json!({"choices":[{"message":{"content":null},"finish_reason":"stop"}]}),
        ),
        chat("  "),
        (200, json!({"other":"response"})),
    ] {
        let (dir, src) = sample();
        let api = TestApi::new(vec![speech("raw"), reply]);
        let out = cli(dir.path())
            .arg(src)
            .args(["out", "-m"])
            .env("OPENAI_API_KEY", SECRET)
            .env("OPENAI_BASE_URL", &api.cfg.base_url)
            .output()
            .unwrap();
        status(&out, 1);
        assert_eq!(fs::read_dir(dir.path().join("out")).unwrap().count(), 1);
        assert_eq!(
            fs::read_to_string(dir.path().join("out/transcription_café meeting.v2.txt")).unwrap(),
            "raw"
        );
        assert_eq!(api.calls()[1].body()["model"], "gpt-6-luna");
    }
}
#[test]
fn blank_speech_skips_formatting() {
    let (_dir, src) = sample();
    let api = TestApi::new(vec![speech("  \n")]);
    let mut opts = Options::new(src);
    opts.generate_optimized = true;
    let result = run_voicebrief(&opts, &api.cfg, &|_, _| {}).unwrap();
    assert!(result.optimized_transcript.unwrap().text.is_empty());
    assert_eq!(api.calls().len(), 1);
}
#[test]
fn no_transcript_when_both_speech_models_fail() {
    let (dir, src) = sample();
    let api = TestApi::new(vec![failure(), failure()]);
    let err = run_voicebrief(&Options::new(src), &api.cfg, &|_, _| {}).unwrap_err();
    assert!(err.to_string().contains("Fallback"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(api.calls().len(), 2);
}
#[test]
fn summary_is_a_separate_call() {
    let api = TestApi::new(vec![chat("Brief")]);
    assert_eq!(
        summarize_text(&api.cfg, "Long", Some("Short")).unwrap(),
        "Brief"
    );
    assert!(
        api.calls()[0].body()["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("summary")
    );
}
#[test]
fn segment_estimate_and_bad_values() {
    assert_eq!(
        segment_seconds(28 * 1024 * 1024, 1200., CHUNK_LIMIT).unwrap(),
        728
    );
    for args in [(0, 2., 3), (1, 0., 3), (1, f64::NAN, 3), (1, 2., 0)] {
        assert!(segment_seconds(args.0, args.1, args.2).is_err());
    }
}

fn stream_info(file: &Path) -> Value {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a",
            "-show_streams",
            "-of",
            "json",
        ])
        .arg(file)
        .output()
        .unwrap();
    assert!(output.status.success());
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["streams"][0].take()
}

#[test]
fn video_with_late_default_audio_outlasting_picture() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("réunion 50%.v2.MP4");
    media(
        &src,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=size=64x64:duration=0.30",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=300:duration=0.25",
            "-itsoffset",
            "0.1",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=650:duration=1:sample_rate=48000",
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-map",
            "2:a",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
            "-disposition:a:0",
            "0",
            "-disposition:a:1",
            "default",
        ],
    );
    let api = TestApi::new(vec![speech("raw"), chat("plain"), chat("formatted")]);
    let out = cli(dir.path())
        .env("OPENAI_API_KEY", SECRET)
        .env("OPENAI_BASE_URL", &api.cfg.base_url)
        .arg(&src)
        .args(["notes", "-o", "-m"])
        .output()
        .unwrap();
    status(&out, 0);
    for ext in ["wav", "mp3"] {
        let info = stream_info(&src.with_extension(ext));
        assert_eq!(info["channels"], 2);
        assert_eq!(info["sample_rate"], "44100");
        // The first track ends at 250 ms. The default audio must finish.
        let duration = info["duration"].as_str().unwrap().parse::<f64>().unwrap();
        assert!((0.99..1.2).contains(&duration), "{duration}");
        if ext == "mp3" {
            assert_eq!(info["bit_rate"], "128000");
        }
    }
    api.calls()[0].speech("whisper-1", &fs::read(src.with_extension("mp3")).unwrap());
    assert_eq!(fs::read_dir(dir.path().join("notes")).unwrap().count(), 3);
    let custom = dir.path().join("other/custom.name.wav");
    let mp3 = video_to_audio(&src, Some(&custom)).unwrap();
    assert!(custom.exists());
    assert_eq!(mp3, custom.with_extension("mp3").canonicalize().unwrap());
    assert!(
        video_to_audio(&src, None)
            .unwrap()
            .ends_with("réunion 50%.v2_1.mp3")
    );
}

#[test]
fn force_audio_extraction_protects_source() {
    let (dir, src) = sample();
    let original = fs::read(&src).unwrap();
    let api = TestApi::new(vec![speech("OK")]);
    let out = cli(dir.path())
        .env("OPENAI_API_KEY", SECRET)
        .env("OPENAI_BASE_URL", &api.cfg.base_url)
        .arg(&src)
        .arg("-v")
        .output()
        .unwrap();
    status(&out, 0);
    let mp3 = dir.path().join("café meeting.v2_1.mp3");
    api.calls()[0].speech("whisper-1", &fs::read(&mp3).unwrap());
    assert_eq!(fs::read(&src).unwrap(), original);
    assert!(mp3.with_extension("wav").exists());
    assert!(
        dir.path()
            .join("transcription_café meeting.v2_1.txt")
            .exists()
    );
}

#[test]
fn missing_tools_no_audio_and_invalid_destination() {
    let (dir, src) = sample();
    let silent = dir.path().join("silent.mp4");
    media(
        &silent,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=size=64x64:duration=0.1",
            "-c:v",
            "mpeg4",
        ],
    );
    let server = Server::http("127.0.0.1:0").unwrap();
    for (input, dest, reason) in [
        (&silent, "out", "No audio track"),
        (&src, "silent.mp4", "directory"),
        (&src, "out", "ffprobe"),
    ] {
        let mut command = cli(dir.path());
        if reason == "ffprobe" {
            command.env("PATH", "");
        }
        let out = command
            .env("OPENAI_API_KEY", SECRET)
            .env(
                "OPENAI_BASE_URL",
                format!("http://{}/v1", server.server_addr()),
            )
            .arg(input)
            .arg(dest)
            .output()
            .unwrap();
        status(&out, 1);
        assert!(String::from_utf8_lossy(&out.stderr).contains(reason));
        assert!(!dir.path().join("out").exists());
        assert!(server.try_recv().unwrap().is_none());
    }
}

fn wav_at_size(path: &Path, size: u64) {
    use std::io::{Seek, SeekFrom, Write};
    // Stereo 44.1 kHz PCM. Mark the beginning and end so a reordered or
    // truncated split can be detected without needing a speech recording.
    let mut wav = fs::File::create(path).unwrap();
    wav.write_all(b"RIFF").unwrap();
    wav.write_all(&(size as u32 - 8).to_le_bytes()).unwrap();
    wav.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0").unwrap();
    wav.write_all(&44100u32.to_le_bytes()).unwrap();
    wav.write_all(&176400u32.to_le_bytes()).unwrap();
    wav.write_all(b"\x04\0\x10\0data").unwrap();
    wav.write_all(&(size as u32 - 44).to_le_bytes()).unwrap();
    wav.write_all(b"HEAD").unwrap();
    wav.seek(SeekFrom::Start(size - 4)).unwrap();
    wav.write_all(b"TAIL").unwrap();
}

#[test]
fn threshold_and_chunk_order_with_stale_results() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("50%.meeting.wav");
    for (size, folder) in [
        (CHUNK_LIMIT - 4, ""),
        (CHUNK_LIMIT, "50%.meeting_chunks"),
        (CHUNK_LIMIT + 4, "50%.meeting_chunks_1"),
    ] {
        wav_at_size(&src, size);
        let mut replies = vec![speech("opening")];
        if !folder.is_empty() {
            replies.extend([speech("closing"), chat("plain"), chat("md")]);
        }
        let api = TestApi::new(replies);
        let mut c = cli(dir.path());
        c.env("OPENAI_API_KEY", SECRET)
            .env("OPENAI_BASE_URL", &api.cfg.base_url)
            .arg(&src);
        if !folder.is_empty() {
            c.args(["-om"]);
        }
        if size > CHUNK_LIMIT {
            c.arg("notes");
        }
        status(&c.output().unwrap(), 0);
        let calls = api.calls();
        let base = dir.path().join(folder);
        if folder.is_empty() {
            assert_eq!(calls.len(), 1);
            calls[0].speech("whisper-1", &fs::read(&src).unwrap());
            assert!(base.join("transcription_50%.meeting.txt").exists());
            continue;
        }
        let mut reconstructed = Vec::new();
        for (i, call) in calls[..2].iter().enumerate() {
            let path = base.join(format!("50%.meeting_{i:03}.wav"));
            let bytes = fs::read(&path).unwrap();
            assert!(bytes.len() as u64 <= CHUNK_LIMIT);
            call.speech("whisper-1", &bytes);
            let start = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
            reconstructed.extend_from_slice(&bytes[start..]);
        }
        assert_eq!(reconstructed.len() as u64, size - 44);
        assert!(reconstructed.starts_with(b"HEAD") && reconstructed.ends_with(b"TAIL"));
        assert_eq!(
            calls[2].body()["messages"][1]["content"],
            "opening\n\nclosing"
        );
        let text = if size > CHUNK_LIMIT {
            dir.path().join("notes")
        } else {
            base.clone()
        };
        for name in [
            "transcription_50%.meeting_000.txt",
            "transcription_50%.meeting_001.txt",
            "optimized_transcription_50%.meeting_000.txt",
            "full_md_transcription_50%.meeting_000.md",
        ] {
            assert!(text.join(name).exists(), "{name}");
        }
        if size == CHUNK_LIMIT {
            fs::write(base.join("50%.meeting_999.wav"), b"stale").unwrap();
        }
    }
    assert_eq!(
        fs::read(dir.path().join("50%.meeting_chunks/50%.meeting_999.wav")).unwrap(),
        b"stale"
    );
}

#[test]
fn failed_second_batch_never_publishes_partial_file() {
    let (dir, src) = sample();
    let api = TestApi::new(vec![
        speech(&" word".repeat(4001)),
        chat("first"),
        failure(),
    ]);
    let mut opts = Options::new(src);
    opts.generate_optimized = true;
    opts.generate_markdown = true;
    assert!(run_voicebrief(&opts, &api.cfg, &|_, _| {}).is_err());
    assert_eq!(api.calls().len(), 3);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    assert!(
        dir.path()
            .join("transcription_café meeting.v2.txt")
            .exists()
    );
}

#[cfg(unix)]
#[test]
fn failed_conversion_cleans_staging_and_keeps_earlier_outputs() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, src) = sample();
    let previous = src.with_extension("mp3");
    fs::write(&previous, "previous").unwrap();
    // Allow ffprobe via the normal PATH and substitute only the encoder.
    let encoder = dir.path().join("ffmpeg");
    fs::write(&encoder, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&encoder, fs::Permissions::from_mode(0o700)).unwrap();
    let path = std::env::join_paths(
        std::iter::once(dir.path().to_path_buf())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let out = cli(dir.path())
        .env("OPENAI_API_KEY", SECRET)
        .env("PATH", path)
        .arg(src)
        .arg("-v")
        .output()
        .unwrap();
    status(&out, 1);
    assert!(String::from_utf8_lossy(&out.stderr).contains("Failed to extract"));
    assert_eq!(fs::read_to_string(previous).unwrap(), "previous");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
}

#[test]
fn format_saved_text_validates_before_connecting() {
    use voicebrief_rs::{TranscriptFormat::Optimized, format_transcripts};
    let config = Config {
        api_key: String::new(),
        model: "offline".into(),
        base_url: String::new(),
        log_level: Level::Info,
    };
    let invalid = format_transcripts(&[], Optimized, None, &config, &|_, _| {}).unwrap_err();
    assert!(invalid.to_string().contains("At least one transcript"));
    assert_eq!(
        format_transcripts(&["", " \n"], Optimized, None, &config, &|_, _| {}).unwrap(),
        ""
    );
    let api = TestApi::new(vec![chat("formatted")]);
    let result = format_transcripts(
        &["first", "second"],
        Optimized,
        Some("  Edit  "),
        &api.cfg,
        &|_, _| {},
    )
    .unwrap();
    assert_eq!(result, "formatted");
    assert_eq!(
        api.calls()[0].body()["messages"][1]["content"],
        "first\n\nsecond"
    );
}

#[test]
fn explicit_settings_log_level_and_custom_endpoint_confirmation() {
    let (dir, src) = sample();
    let settings = dir.path().join("config");
    fs::write(&settings,"OPENAI_API_KEY=incorrect\nOPENAI_MODEL=example\nVOICEBRIEF_LOG_LEVEL=DEBUG\nOPENAI_BASE_URL=http://127.0.0.1:1/v1\n").unwrap();
    let blocked = cli(dir.path())
        .env_remove("OPENAI_BASE_URL")
        .env("VOICEBRIEF_ENV_FILE", &settings)
        .arg(&src)
        .output()
        .unwrap();
    status(&blocked, 1);
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("Export OPENAI_BASE_URL"));
    let api = TestApi::new(vec![speech("raw"), chat("out")]);
    let out = cli(dir.path())
        .env("OPENAI_API_KEY", SECRET)
        .env("OPENAI_BASE_URL", &api.cfg.base_url)
        .env("VOICEBRIEF_ENV_FILE", &settings)
        .arg(&src)
        .args([
            "--log-level",
            "WARNING",
            "-m",
            "--custom-instructions",
            "  Line breaks  ",
        ])
        .output()
        .unwrap();
    status(&out, 0);
    assert!(out.stderr.is_empty());
    let body = api.calls()[1].body();
    assert_eq!(body["model"], "example");
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .ends_with("Line breaks")
    );
}
