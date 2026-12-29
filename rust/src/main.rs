use anyhow::Result;
use clap::Parser;
use std::{path::PathBuf, process::ExitCode};
use voicebrief_rs::{Config, Level, Options, load_instructions, run_voicebrief};

#[cfg(feature = "desktop")]
mod desktop;

/// Transcribe audio or video to plain text, optionally producing optimized text and Markdown.
#[derive(Parser)]
#[command(name = "voicebrief-rs")]
struct Args {
    /// Audio or video source
    #[arg(required_unless_present = "gui")]
    path: Option<PathBuf>,
    /// Optional directory for transcripts
    destination: Option<PathBuf>,
    /// Force video extraction
    #[arg(short = 'v', long)]
    video: bool,
    /// Write a full Markdown transcript
    #[arg(short = 'm', long)]
    markdown: bool,
    /// Write an optimized transcript
    #[arg(short = 'o', long)]
    optimized: bool,
    /// Enable debug logging
    #[arg(short = 'V', long)]
    verbose: bool,
    /// Extra instructions for text formatting
    #[arg(long)]
    custom_instructions: Option<String>,
    /// UTF-8 file containing extra formatting instructions
    #[arg(long)]
    prompt_file: Option<PathBuf>,
    /// Override VOICEBRIEF_LOG_LEVEL
    #[arg(long, value_enum)]
    log_level: Option<Level>,
    /// Open the desktop interface. Use alone.
    #[arg(short = 'g', long, exclusive = true)]
    gui: bool,
}

fn execute(args: Args) -> Result<()> {
    if args.gui {
        #[cfg(feature = "desktop")]
        return desktop::launch();
        #[cfg(not(feature = "desktop"))]
        anyhow::bail!(
            "This CLI-only build has no GUI. Install VoiceBrief Rust with the desktop feature."
        );
    }
    let mut opts = Options::new(args.path.expect("clap requires path outside GUI"));
    opts.destination = args.destination;
    opts.force_video = args.video;
    opts.generate_optimized = args.optimized;
    opts.generate_markdown = args.markdown;
    opts.custom_instructions = load_instructions(
        args.custom_instructions.as_deref(),
        args.prompt_file.as_deref(),
    )?;
    let config = Config::load()?;
    let threshold = if args.verbose {
        Level::Debug
    } else {
        args.log_level.unwrap_or(config.log_level)
    };
    let result = run_voicebrief(&opts, &config, &|level, msg| {
        if level >= threshold {
            eprintln!("{} | {msg}", level.label());
        }
    })?;
    for raw in result.transcripts {
        println!("Transcript written to: {}", raw.text_path.display());
    }
    Ok(())
}

fn main() -> ExitCode {
    match execute(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ERROR | {e:#}");
            ExitCode::FAILURE
        }
    }
}
