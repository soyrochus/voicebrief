//! Local media validation, extraction and bounded stream-copy partitioning.
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::{
    fs, io,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::{Builder, NamedTempFile, TempDir};

use crate::{
    config::expand_home,
    output::{fresh_dir, numbered, with_suffix},
};

pub const CHUNK_LIMIT: u64 = 20 * 1024 * 1024;
const DOCUMENTS: &[&str] = &[
    "docx", "xlsx", "pptx", "doc", "xls", "ppt", "docm", "xlsm", "pptm", "odt", "ods", "odp",
    "pdf", "zip",
];

fn ext(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub(crate) fn is_video(path: &Path) -> bool {
    matches!(ext(path).as_str(), "mp4" | "mov" | "mkv" | "avi" | "webm")
}

/// Only this module can construct inputs accepted by the speech adapter.
#[derive(Debug)]
pub(crate) struct Media {
    pub(crate) path: PathBuf,
    size: u64,
    modified: Option<std::time::SystemTime>,
    duration: Option<f64>,
}

#[derive(Deserialize)]
struct Probe {
    streams: Vec<Stream>,
    format: Format,
}
#[derive(Deserialize)]
struct Stream {
    sample_rate: Option<String>,
    duration: Option<String>,
}
#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
    format_name: String,
}

fn seconds(value: Option<&str>) -> Option<f64> {
    value?
        .parse::<f64>()
        .ok()
        .filter(|d| d.is_finite() && *d > 0.)
}

fn run(cmd: &mut Command, tool: &str, failure: &str) -> Result<Vec<u8>> {
    let output = cmd.stdin(Stdio::null()).output().with_context(|| {
        format!("Cannot run {tool}. Install FFmpeg and ffprobe and check PATH.")
    })?;
    // Never echo probe output or arbitrary metadata to the caller's logs.
    ensure!(
        output.status.success(),
        "{failure} ({tool} exited with {})",
        output.status
    );
    Ok(output.stdout)
}

impl Media {
    pub(crate) fn inspect(input: &Path) -> Result<Self> {
        let input = expand_home(input);
        let path = input
            .canonicalize()
            .with_context(|| format!("Cannot open source {}", input.display()))?;
        let meta = path.metadata()?;
        ensure!(
            meta.is_file() && meta.len() > 0,
            "Select a nonempty audio or video file."
        );
        let mut signature = [0; 8];
        let mut file = fs::File::open(&path).context("Cannot read source file")?;
        file.read_exact(&mut signature[..meta.len().min(8) as usize])?;
        if DOCUMENTS.contains(&ext(&input).as_str())
            || DOCUMENTS.contains(&ext(&path).as_str())
            || signature.starts_with(b"PK\x03\x04")
            || signature.starts_with(b"%PDF-")
            || signature == *b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"
        {
            bail!(
                "This is a document or archive. Select an audio or video file. Nothing was uploaded."
            );
        }
        let bytes = run(
            Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-protocol_whitelist",
                    "file",
                    "-select_streams",
                    "a",
                    "-show_entries",
                    "stream=sample_rate,duration:format=duration,format_name",
                    "-of",
                    "json",
                    "-i",
                ])
                .arg(&path),
            "ffprobe",
            "Invalid or unreadable media. Nothing was uploaded",
        )?;
        let probe: Probe = serde_json::from_slice(&bytes)
            .map_err(|_| anyhow::anyhow!("Could not read ffprobe metadata"))?;
        ensure!(
            !matches!(
                probe.format.format_name.as_str(),
                "hls" | "concat" | "dash" | "sdp"
            ),
            "Choose a media file instead of a playlist."
        );
        let audio = probe
            .streams
            .iter()
            .find(|s| {
                s.sample_rate
                    .as_deref()
                    .and_then(|r| r.parse::<u32>().ok())
                    .is_some_and(|r| r > 0)
            })
            .context("No audio track detected. Select a file containing audio.")?;
        let duration = seconds(probe.format.duration.as_deref())
            .or_else(|| seconds(audio.duration.as_deref()));
        Ok(Self {
            path,
            size: meta.len(),
            modified: meta.modified().ok(),
            duration,
        })
    }

    pub(crate) fn upload_bytes(&self) -> Result<Vec<u8>> {
        ensure!(
            self.size <= CHUNK_LIMIT,
            "Refusing to upload an oversized audio chunk"
        );
        let mut file = fs::File::open(&self.path).context("Cannot open validated audio")?;
        let mut bytes = Vec::with_capacity(self.size as usize);
        (&mut file)
            .take(self.size + 1)
            .read_to_end(&mut bytes)
            .context("Cannot read validated audio")?;
        ensure!(
            bytes.len() as u64 == self.size && file.metadata()?.modified().ok() == self.modified,
            "Audio changed after validation. Run again."
        );
        Ok(bytes)
    }
}

fn ffmpeg(input: &Path) -> Command {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-protocol_whitelist",
        "file",
        "-i",
    ])
    .arg(input);
    cmd
}

fn temp_audio(dir: &Path, suffix: &str) -> Result<NamedTempFile> {
    Builder::new()
        .prefix(".voicebrief-")
        .suffix(suffix)
        .tempfile_in(dir)
        .context("Cannot create temporary audio file")
}

/// Return the MP3 path. Pass a WAV output path to choose the directory and stem.
/// Both files receive the same numeric suffix when a prior result exists.
pub fn video_to_audio(source: &Path, wav_output: Option<&Path>) -> Result<PathBuf> {
    let input = Media::inspect(source)?;
    Ok(extract(&input, wav_output)?.path)
}

pub(crate) fn extract(input: &Media, wav_output: Option<&Path>) -> Result<Media> {
    let target = wav_output
        .map(expand_home)
        .unwrap_or_else(|| input.path.with_extension("wav"));
    let extension = target
        .extension()
        .and_then(|s| s.to_str())
        .filter(|s| s.eq_ignore_ascii_case("wav"))
        .context("Expected a .wav output path")?;
    let wav_suffix = format!(".{extension}");
    let target = std::path::absolute(target)?;
    let parent = target.parent().context("Missing audio output directory")?;
    fs::create_dir_all(parent)?;
    let stem = parent
        .canonicalize()?
        .join(target.file_stem().context("Missing audio filename")?);
    let wav = temp_audio(parent, ".wav")?;
    let mp3 = temp_audio(parent, ".mp3")?;
    // Let FFmpeg choose its default audio stream, just as MoviePy does.
    // Decode the full stream even when the video has a shorter duration.
    let opts = ["-vn", "-sn", "-dn", "-ar", "44100", "-ac", "2"];
    run(
        ffmpeg(&input.path)
            .args(opts)
            .args(["-c:a", "pcm_s16le"])
            .arg(wav.path())
            .args(opts)
            .args(["-c:a", "libmp3lame", "-b:a", "128k"])
            .arg(mp3.path()),
        "ffmpeg",
        "Failed to extract WAV and MP3. Check that FFmpeg includes libmp3lame",
    )?;
    Media::inspect(wav.path())?;
    let mut result = Media::inspect(mp3.path())?;
    for version in 0.. {
        let base = numbered(&stem, version);
        let wav_path = with_suffix(&base, &wav_suffix);
        let mp3_path = with_suffix(&base, ".mp3");
        if wav_path.try_exists()? || mp3_path.try_exists()? {
            continue;
        }
        wav.persist_noclobber(&wav_path)
            .context("Cannot publish extracted WAV")?;
        if let Err(e) = mp3.persist_noclobber(&mp3_path) {
            let _ = fs::remove_file(wav_path);
            return Err(e.error).context("Cannot publish extracted MP3");
        }
        result.path = mp3_path;
        return Ok(result);
    }
    unreachable!()
}

pub fn segment_seconds(bytes: u64, duration: f64, limit: u64) -> Result<u64> {
    ensure!(
        bytes > 0 && limit > 0 && duration.is_finite() && duration > 0.,
        "Audio duration, size and limit must be positive"
    );
    Ok(((limit as f64 * 0.85 / (bytes as f64 / duration))
        .min(duration)
        .floor() as u64)
        .max(1))
}

pub(crate) fn partition(input: Media) -> Result<Vec<Media>> {
    partition_at(input, CHUNK_LIMIT)
}

fn partition_at(input: Media, limit: u64) -> Result<Vec<Media>> {
    if input.size < limit {
        return Ok(vec![input]);
    }
    let path = &input.path;
    let parent = path.parent().context("Missing audio directory")?;
    let stem = path.file_stem().context("Missing audio filename")?;
    let suffix = ext(path);
    ensure!(
        !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_alphanumeric()),
        "A media extension is required for splitting."
    );
    let staging = TempDir::new_in(parent)?;
    let mut pieces = Vec::new();
    split(&input, limit, staging.path(), &suffix, &mut pieces, 0)?;
    let folder = fresh_dir(&with_suffix(&parent.join(stem), "_chunks"))?;
    for (index, piece) in pieces.iter_mut().enumerate() {
        let dest = with_suffix(&folder.join(stem), &format!("_{index:03}.{suffix}"));
        // Hard links publish complete files without replacing another writer's output.
        if let Err(err) = publish_chunk(&piece.path, &dest) {
            for file in &pieces[..index] {
                let _ = fs::remove_file(&file.path);
            }
            let _ = fs::remove_dir(&folder);
            return Err(err).context("Cannot publish audio chunks");
        }
        piece.path = dest;
        piece.modified = piece.path.metadata()?.modified().ok();
    }
    Ok(pieces)
}

fn publish_chunk(src: &Path, dest: &Path) -> io::Result<()> {
    match fs::hard_link(src, dest) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            let mut input = fs::File::open(src)?;
            let mut output = fs::File::create_new(dest)?;
            if let Err(e) = io::copy(&mut input, &mut output) {
                let _ = fs::remove_file(dest);
                return Err(e);
            }
            Ok(())
        }
    }
}

fn split(
    input: &Media,
    limit: u64,
    staging: &Path,
    ext: &str,
    results: &mut Vec<Media>,
    depth: usize,
) -> Result<()> {
    ensure!(
        depth < 16,
        "Audio splitting exceeded the safe recursion limit"
    );
    let duration = input
        .duration
        .context("Cannot split audio without a valid duration")?;
    let seconds = segment_seconds(input.size, duration, limit)?;
    // The segment pattern is relative to a private, empty directory. User path
    // characters (including '%') cannot be interpreted as format directives.
    let dir = Builder::new().prefix("part-").tempdir_in(staging)?.keep();
    run(
        ffmpeg(&input.path)
            .current_dir(&dir)
            .args([
                "-vn",
                "-sn",
                "-dn",
                "-c:a",
                "copy",
                "-f",
                "segment",
                "-segment_time",
            ])
            .arg(seconds.to_string())
            .args(["-break_non_keyframes", "1", "-reset_timestamps", "1"])
            .arg(format!("part-%09d.{ext}")),
        "ffmpeg",
        "Error splitting audio",
    )?;
    let mut files = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    ensure!(!files.is_empty(), "FFmpeg created no audio chunks");
    files.sort();
    for file in files {
        let part = Media::inspect(&file)?;
        if part.size > limit {
            ensure!(
                part.size < input.size,
                "Unable to reduce oversized audio chunk"
            );
            split(&part, limit, staging, ext, results, depth + 1)?;
        } else {
            results.push(part);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognized_video_suffixes() {
        for ext in ["mp4", "MOV", "mKv", "AVI", "WEBM"] {
            assert!(is_video(Path::new(&format!("meeting.{ext}"))));
        }
        assert!(!is_video(Path::new("clip.mp4.wav")));
    }

    #[test]
    fn resplit_oversized_children_in_order_and_stop_when_stuck() {
        let temp = TempDir::new().unwrap();
        let wav = temp.path().join("tone.wav");
        assert!(
            Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=4.5"
                ])
                .arg(&wav)
                .status()
                .unwrap()
                .success()
        );
        let mut input = Media::inspect(&wav).unwrap();
        // Simulate an initial estimate that yields one 4 s chunk above the
        // limit followed by a short tail. Child probes use the real duration.
        input.duration = Some(14.);
        let chunks = partition_at(input, 145_000).unwrap();
        assert_eq!(chunks.len(), 5);
        for (i, c) in chunks.iter().enumerate() {
            assert!(c.path.ends_with(format!("tone_{i:03}.wav")));
            assert!(c.size <= 145_000);
            let d = c.duration.unwrap();
            assert!((d - if i == 4 { 0.5 } else { 1. }).abs() < 0.1);
        }
        let err = partition_at(Media::inspect(&wav).unwrap(), 1_000).unwrap_err();
        assert!(err.to_string().contains("Unable to reduce"), "{err}");
        // No abandoned staging folder or second published chunk directory.
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);
    }
}
