# VoiceBrief Rust

`voicebrief-rs` transcribes recordings from a terminal or a GTK 4 desktop. It runs independently of the Python application. Both can stay installed. No Python interpreter, Python package manager, tokenizer cache, or running Python service is required. The existing `voicebrief` command, launchers and file associations stay in place.

## Quick start from source

If you extracted a release archive, skip the build and follow [Install a release archive](#install-a-release-archive). For a source build, install the [native dependencies](#native-dependencies) and choose one of the following commands from the **repository root**.

**Desktop and CLI on Linux or macOS**

```sh
cargo build --manifest-path rust/Cargo.toml --release --locked
./bin/voicebrief-rs --help
./bin/voicebrief-rs --gui
```

**CLI only on Linux, macOS or Windows**

```sh
cargo build --manifest-path rust/Cargo.toml --release --locked --no-default-features
```

Check the result with `./bin/voicebrief-rs --help` in a POSIX shell or `.\bin\voicebrief-rs.ps1 --help` in Windows PowerShell. The compiled executable is `rust/target/release/voicebrief-rs` (`.exe` on Windows). Both builds use the same path. Rerun the desired build command to switch variants or pick up source changes.

The checkout's launchers look for a release build, then a debug build, under `rust/target` or `CARGO_TARGET_DIR`. If both are missing, they run Cargo with the desktop feature on Linux and macOS and without it on Windows. Build the CLI explicitly before first use on a machine without GTK. The launchers keep your current working directory for relative paths and settings lookup.

To install directly into Cargo's executable directory, run `cargo install --path rust --locked` from the repository root. Add `--no-default-features` for the CLI only. Run `voicebrief-rs --help` to verify the installation. Use `cargo uninstall voicebrief-rs` to remove a Cargo installation.

Processing sends audio to the configured OpenAI service. Optional formatting also sends the raw text and any custom instructions. These calls may incur charges. Use recordings you are authorized to submit. Help and offline tests require no account.

## Native dependencies

All installations need FFmpeg and ffprobe on `PATH` for the full media workflow. A desktop executable also needs the GTK 4 runtime. The archives use system libraries and media tools.

For source builds install the current stable Rust toolchain using [rustup](https://rust-lang.org/tools/install/). It includes Cargo. Open a new shell and verify `rustc --version` and `cargo --version`. Cargo reads the dependencies from `rust/Cargo.toml` and uses the versions in `rust/Cargo.lock`. To prepare for an offline build, run `cargo fetch --manifest-path rust/Cargo.toml --locked` while connected.

| Platform | Build and runtime requirements |
| --- | --- |
| Ubuntu or Debian | Run `sudo apt update` and `sudo apt install build-essential ffmpeg`. For the desktop add `sudo apt install pkg-config libgtk-4-dev`. |
| macOS | Install the Xcode Command Line Tools with `xcode-select --install` if needed. Use `brew install ffmpeg` and, for the desktop, `brew install pkg-config gtk4`. The app launcher adds standard Homebrew directories to its search path. |
| Windows | Install the [MSVC build tools and Windows SDK](https://rust-lang.github.io/rustup/installation/windows-msvc.html). Add the `bin` directory of a [Windows FFmpeg build](https://ffmpeg.org/download.html#build-windows) to `PATH`. Use the CLI-only build. |

Only `--gui` needs a display. The full executable still links GTK when used from the terminal. The CLI-only build has no GTK dependency.

| Check | What to look for |
| --- | --- |
| `ffprobe -version` and `ffmpeg -version` | Both commands print a version. Rust uses ffprobe before every upload. |
| `ffmpeg -hide_banner -encoders` | `pcm_s16le` and `libmp3lame` for WAV and MP3 extraction |
| `ffmpeg -hide_banner -muxers` | `segment` for splitting large recordings |
| `pkg-config --modversion gtk4` | A GTK 4 version for desktop source builds. If this fails, check the GTK development package and the `pkg-config` search path. |

## Settings

Export `OPENAI_API_KEY` or store it in a private environment file. Keep credentials outside source control. The desktop can read `~/.config/voicebrief-rs/env` when launched without a shell. Use one `NAME=value` assignment per line. Protect the file so only your account can read it.

1. Process values take priority over file values.
2. `VOICEBRIEF_ENV_FILE` selects a specific file. Otherwise the app looks for the nearest `.env` from the current working directory up through its parents.
3. When no such file exists, it looks in `~/.config/voicebrief-rs/env`. It reads one file and never rewrites it. Launching from an unrelated directory does not implicitly load a checkout's settings.

| Setting | Meaning |
| --- | --- |
| `OPENAI_API_KEY` | Required for actual speech or text requests |
| `OPENAI_MODEL` | Chat model, default `gpt-6-luna` to match the Python baseline. Choose a model available to your account. |
| `VOICEBRIEF_LOG_LEVEL` | CLI threshold. Defaults to `INFO`. Explicit `--log-level` overrides it and `-V` selects `DEBUG`. |
| `OPENAI_BASE_URL` | Defaults to `https://api.openai.com/v1`. A different endpoint must be exported in the process environment. Use only a trusted endpoint. HTTPS is required except for loopback HTTP test servers. |

The client uses direct OpenAI endpoints. Azure settings in the legacy sample have no effect. Redirects and automatic transport retries are disabled. Each chunk goes to `whisper-1` first. On request failure the full audio is submitted once more to `gpt-4o-mini-transcribe`. This is a separate, potentially billable request. A local validation or file read error never triggers this fallback. All requests run sequentially.

## Using the application

After installation, run the following examples with `voicebrief-rs` on `PATH`. From a checkout, you can substitute `./bin/voicebrief-rs` or `.\bin\voicebrief-rs.ps1`.

```sh
voicebrief-rs meeting.wav
voicebrief-rs "meeting recording.mp4" notes -o -m
voicebrief-rs meeting.mkv -o --custom-instructions "Preserve speaker names"
voicebrief-rs meeting.mp3 notes -m --prompt-file instructions.txt
voicebrief-rs --gui
```

| Argument | Behavior |
| --- | --- |
| `SOURCE [DESTINATION]` | Recording and optional transcript directory. A missing directory is created for valid input. |
| `-v`, `--video` | Force extraction. Automatic detection covers MP4, MOV, MKV, AVI and WebM, case-insensitively. |
| `-o`, `--optimized` | Organize and correct the text while keeping the raw transcript. |
| `-m`, `--markdown` | Produce full Markdown independently from the raw transcript. |
| `--custom-instructions` or `--prompt-file` | Add trimmed inline or UTF-8 file instructions to each formatting request. Choose one. |
| `-V`, `--verbose` | Show debug timings for each stage. Logs omit credentials, prompts, request bodies and transcript contents. Paths are visible. |
| `--log-level` | One of `DEBUG`, `INFO`, `WARNING`, `ERROR`, `CRITICAL`. |
| `-g`, `--gui` | Launch VoiceBrief Rust. Use alone. |
| `-h`, `--help` | Display usage without reading settings or opening a display. |

Exit codes are 0 for success, 1 for processing failures or conflicting instruction sources, and 2 for usage errors. The CLI reports raw transcript paths on stdout and progress on stderr.

On the desktop, choose a recording and optionally a directory. The clear icon restores the default destination. Force extraction starts off and automatic detection starts on. The desktop produces raw and optimized text. Use the CLI for Markdown. During processing, the worker sends progress to the activity log. The form becomes available again on success or error.

### Files and recovery

- The app rejects missing, empty and non-file sources, common document and archive extensions, and recognizable Office, ZIP and PDF signatures. It probes for an audio stream locally before creating the destination or submitting anything.
- Video extraction uses FFmpeg's automatic audio stream selection. A single pass produces 44.1 kHz stereo WAV and 128 kbps MP3 beside the source. It decodes the available audio through the end, even if the picture ends earlier. Both files are checked before publication.
- Below 20 MiB the original audio goes to transcription. Larger files and files exactly at the threshold use numbered stream-copy segments, initially targeting 85% of the limit. Each piece is checked. Oversized pieces are subdivided in place, with an error on lack of progress.
- For `meeting.mp3`, expect `transcription_meeting.txt`, optionally `optimized_transcription_meeting.txt` and `full_md_transcription_meeting.md`. A split recording produces `meeting_chunks/meeting_000.mp3` and subsequent segments. Its combined outputs use the first transcript's stem. Text stays beside the audio or chunks unless a destination is specified.
- Existing files and chunk directories get left in place. The new job uses suffixes such as `_1`, `_2`. A WAV and MP3 pair share the suffix. For comparisons use separate copies of the input because both applications use the same default names, and Python retains its existing write behavior.
- Raw text is saved immediately after each successful speech response. Each formatted file appears only after every batch succeeds. Earlier successful results remain after a failure. Repeating a CLI job can incur new charges.
- Text batches use up to 4,000 ordinary content tokens, excluding prompts and protocol overhead. Known models select their tokenizer. Unknown models use the embedded `cl100k_base` approximation. Blank content skips formatting calls. Optimized and Markdown jobs share measured boundaries and receive the same raw content. Only nonblank replies ending with `stop` are accepted.

## Library

The synchronous `voicebrief_rs` library exposes `Options::new`, `Config::load`, `run_voicebrief` and `VoicebriefResult`. Pass a callback receiving `(Level, &str)` for progress. Each transcript includes its text and output path. Use `format_transcripts` with `TranscriptFormat::Optimized` or `TranscriptFormat::Markdown` for saved text, `summarize_text` for a separate summary request and `video_to_audio` for local extraction with an optional WAV path. No summary runs automatically.

## Checks and packages

From `rust/`, select the Make targets for your build. The check targets use Cargo tests and Clippy. The full check also runs rustfmt. If needed, install these components with `rustup component add clippy rustfmt`.

| Task | Command from `rust/` |
| --- | --- |
| Check the default build | `make check` |
| Check the CLI-only build | `make check-cli` |
| Exercise the desktop in a graphical session | `make check-desktop` |
| Exercise the desktop under Xvfb on Linux | `xvfb-run -a env GDK_BACKEND=x11 GSK_RENDERER=cairo make check-desktop` |
| Package the desktop and CLI together on Linux or macOS | `make package` |
| Package the CLI only on Linux or macOS | `make package-cli` |
| Package the CLI on Windows | `.\packaging\package-windows.ps1` |

Without Make, use `cargo test --locked` or `cargo test --locked --no-default-features` from `rust/`. Tests generate temporary recordings and use loopback HTTP servers with dummy keys. They require local socket access, FFmpeg and ffprobe. Regular tests skip the desktop test and the paid validation. See [validation notes](VALIDATION.md) for measurements and the separately gated synthetic model test.

The packaging scripts write archives to `rust/dist/`. Archives contain the Rust release executable, applicable launchers, documentation and license.

## Install a release archive

Choose the archive for your operating system and architecture. Prebuilt packages need no Rust toolchain. Extract the archive into its own directory and install the runtime dependencies for your platform.

| Platform | CLI | Additional desktop dependency |
| --- | --- | --- |
| Ubuntu or Debian | `sudo apt install ffmpeg` | `sudo apt install libgtk-4-1` |
| macOS | `brew install ffmpeg` | `brew install gtk4` |
| Windows | Add the FFmpeg directory containing `ffmpeg.exe` and `ffprobe.exe` to `PATH`. | CLI only |

On Linux, run these commands **from the extracted directory**. The archive's `bin/voicebrief-rs` is the compiled program. The file with the same name in a source checkout is a launcher that needs the rest of the checkout.

```sh
install -Dm755 bin/voicebrief-rs "$HOME/.local/bin/voicebrief-rs"
# Desktop package only
install -Dm644 share/applications/org.soyrochus.VoiceBriefRust.desktop \
  "$HOME/.local/share/applications/org.soyrochus.VoiceBriefRust.desktop"
```

Make sure the graphical session can find `~/.local/bin` on PATH. Alternatively, set the installed shortcut's `Exec` to the absolute path followed by `--gui`. On macOS copy `VoiceBrief Rust.app` to Applications and put the separate `bin/voicebrief-rs` on PATH as needed. On Windows add the extracted directory containing `voicebrief-rs.exe` to your user PATH.

To update, close VoiceBrief Rust and repeat the same installation. To remove it, delete only the installed `voicebrief-rs` executable and the Rust shortcut or app bundle. Keep recordings, transcripts and settings. Do not change the existing Python launcher or its PATH entries.
