//! VoiceBrief Rust. Both front ends use the same synchronous, sequential runner.
pub mod batching;
mod config;
mod media;
mod output;
mod provider;

use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

pub use config::{Config, DEFAULT_MODEL, Level, expand_home};
pub use media::{CHUNK_LIMIT, segment_seconds, video_to_audio};
pub use provider::summarize_text;

use media::Media;
use output::write_transcript;
use provider::Provider;

pub type Progress<'a> = dyn Fn(Level, &str) + 'a;

#[derive(Debug, Clone)]
pub struct Options {
    pub source: PathBuf,
    pub destination: Option<PathBuf>,
    pub force_video: bool,
    pub auto_detect_video: bool,
    pub generate_markdown: bool,
    pub generate_optimized: bool,
    pub custom_instructions: Option<String>,
}

impl Options {
    pub fn new(source: impl Into<PathBuf>) -> Self {
        Self {
            source: source.into(),
            destination: None,
            force_video: false,
            auto_detect_video: true,
            generate_markdown: false,
            generate_optimized: false,
            custom_instructions: None,
        }
    }
}

#[derive(Debug)]
pub struct Transcript {
    pub text: String,
    pub text_path: PathBuf,
}

#[derive(Debug)]
pub struct VoicebriefResult {
    pub source_path: PathBuf,
    pub audio_path: PathBuf,
    pub transcripts: Vec<Transcript>,
    pub optimized_transcript: Option<Transcript>,
    pub markdown_transcript: Option<Transcript>,
    pub extracted_audio: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TranscriptFormat {
    Optimized,
    Markdown,
}

/// Format existing raw text without uploading audio again. No HTTP client
/// is created until the nonempty list has been checked and batched.
pub fn format_transcripts(
    texts: &[&str],
    format: TranscriptFormat,
    instructions: Option<&str>,
    config: &Config,
    progress: &Progress<'_>,
) -> Result<String> {
    let batches = batching::text_batches(texts, &config.model)?;
    if batches.is_empty() {
        return Ok(String::new());
    }
    Provider::new(config)?.format(&batches, format, instructions, progress)
}

fn timed<T>(progress: &Progress<'_>, stage: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let start = Instant::now();
    let result = f();
    progress(
        Level::Debug,
        &format!("{stage} took {:.3}s", start.elapsed().as_secs_f64()),
    );
    result
}

/// Run one recording. On failure, already completed transcripts remain available.
/// Each progress event is delivered synchronously on the calling thread.
pub fn run_voicebrief(
    options: &Options,
    config: &Config,
    progress: &Progress<'_>,
) -> Result<VoicebriefResult> {
    let start = Instant::now();
    progress(Level::Info, "Checking media locally");
    let source = timed(progress, "Validation", || Media::inspect(&options.source))?;
    let source_path = source.path.clone();
    let dest = options.destination.as_deref().map(expand_home);
    if let Some(dir) = &dest {
        ensure!(
            !dir.exists() || dir.is_dir(),
            "Destination must be a directory: {}",
            dir.display()
        );
    }
    let provider = Provider::new(config)?;
    if let Some(dir) = &dest {
        fs::create_dir_all(dir)
            .with_context(|| format!("Cannot create destination {}", dir.display()))?;
    }
    let extracted_audio =
        options.force_video || (options.auto_detect_video && media::is_video(&source_path));
    let audio = if extracted_audio {
        progress(Level::Info, "Extracting WAV and MP3 audio");
        let audio = timed(progress, "Extraction", || media::extract(&source, None))?;
        progress(
            Level::Info,
            &format!("Audio extracted to {}", audio.path.display()),
        );
        audio
    } else {
        source
    };
    let audio_path = audio.path.clone();
    let chunks = timed(progress, "Partitioning", || media::partition(audio))?;
    let mut transcripts = Vec::with_capacity(chunks.len());
    for (i, chunk) in chunks.iter().enumerate() {
        progress(
            Level::Info,
            &format!("Transcribing chunk {} of {}", i + 1, chunks.len()),
        );
        let text = timed(progress, "Transcription", || {
            provider.transcribe(chunk, progress)
        })?;
        let dir = dest
            .as_deref()
            .unwrap_or(chunk.path.parent().context("Missing chunk directory")?);
        let raw = timed(progress, "Saving transcript", || {
            write_transcript(dir, &chunk.path, "transcription_", ".txt", text)
        })?;
        progress(
            Level::Info,
            &format!("Transcript written to: {}", raw.text_path.display()),
        );
        transcripts.push(raw);
    }

    let mut optimized_transcript = None;
    let mut markdown_transcript = None;
    if options.generate_optimized || options.generate_markdown {
        let first = &transcripts
            .first()
            .context("No transcripts generated")?
            .text_path;
        let dir = first.parent().context("Missing transcript directory")?;
        let inputs = transcripts
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>();
        let batches = timed(progress, "Text batching", || {
            batching::text_batches(&inputs, &config.model)
        })?;
        let format = |kind: TranscriptFormat| -> Result<Transcript> {
            let (label, prefix, suffix) = match kind {
                TranscriptFormat::Optimized => ("Optimized", "optimized_", ".txt"),
                TranscriptFormat::Markdown => ("Markdown", "full_md_", ".md"),
            };
            let text = timed(progress, label, || {
                provider.format(
                    &batches,
                    kind,
                    options.custom_instructions.as_deref(),
                    progress,
                )
            })?;
            let saved = timed(progress, "Saving formatted transcript", || {
                write_transcript(dir, first, prefix, suffix, text)
            })?;
            progress(
                Level::Info,
                &format!(
                    "{label} transcript written to: {}",
                    saved.text_path.display()
                ),
            );
            Ok(saved)
        };
        if options.generate_optimized {
            optimized_transcript = Some(format(TranscriptFormat::Optimized)?)
        }
        if options.generate_markdown {
            markdown_transcript = Some(format(TranscriptFormat::Markdown)?)
        }
    }
    progress(
        Level::Info,
        &format!(
            "Processing complete in {:.2}s",
            start.elapsed().as_secs_f64()
        ),
    );
    Ok(VoicebriefResult {
        source_path,
        audio_path,
        transcripts,
        optimized_transcript,
        markdown_transcript,
        extracted_audio,
    })
}

/// Resolve either inline instructions or a separate UTF-8 prompt file.
pub fn load_instructions(inline: Option<&str>, file: Option<&Path>) -> Result<Option<String>> {
    ensure!(
        inline.is_none() || file.is_none(),
        "Use either --custom-instructions or --prompt-file, not both."
    );
    let text = if let Some(file) = file {
        let path = expand_home(file);
        ensure!(
            path.is_file(),
            "Prompt file does not exist or is not a file: {}",
            path.display()
        );
        fs::read_to_string(path).context("Cannot read UTF-8 prompt file")?
    } else {
        inline.unwrap_or_default().into()
    };
    Ok((!text.trim().is_empty()).then(|| text.trim().to_owned()))
}
