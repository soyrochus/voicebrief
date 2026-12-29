# VoiceBrief

VoiceBrief transcribes audio and video recordings. It saves the raw text and can also produce an edited transcript, a full Markdown document, or both.

![VoiceBrief converts audio and video to text](images/voicebrief_small.png)

This repository contains two independent applications. You can install either one or keep both. The existing `voicebrief` command still runs Python.

| Choose | Command | What you need |
| --- | --- | --- |
| [Rust desktop and CLI](#install-voicebrief-rust) | `voicebrief-rs` | Rust and Cargo to build, GTK 4, FFmpeg and ffprobe |
| [Rust CLI only](#build-the-cli-only) | `voicebrief-rs` | Rust and Cargo to build, FFmpeg and ffprobe |
| [Python desktop and CLI](#install-voicebrief-python) | `voicebrief` | Python 3.11–3.13, uv, GTK 4, FFmpeg and ffprobe |

The Rust application runs without Python or uv. Python users can continue with their current installation. See the [Rust port specification](specs/port-to-rust-spec.md) for the scope of the port and the [validation notes](rust/VALIDATION.md) for the checks completed on Linux.

## Installation

For a source installation, clone the repository and run the commands below from its root.

```sh
git clone https://github.com/soyrochus/voicebrief.git
cd voicebrief
```

If you already have a Rust release archive, follow the [package installation instructions](rust/README.md#install-a-release-archive). The archive includes the compiled executable. Install the native runtime dependencies for your platform and skip the compiler and Cargo steps.

## Install VoiceBrief Rust

### 1. Install native dependencies

**Ubuntu or Debian**

```sh
sudo apt update
sudo apt install build-essential curl ffmpeg
# Add these for the GTK desktop
sudo apt install pkg-config libgtk-4-dev
```

**macOS**

Install the Xcode Command Line Tools if needed, then use [Homebrew](https://brew.sh/).

```sh
xcode-select --install
brew install ffmpeg
# Add these for the GTK desktop
brew install pkg-config gtk4
```

**Windows**

Use the CLI-only build. Install the [Visual Studio C++ Build Tools and Windows SDK](https://rust-lang.github.io/rustup/installation/windows-msvc.html). Download a [Windows build of FFmpeg](https://ffmpeg.org/download.html#build-windows) and add its `bin` directory to `PATH` so both `ffmpeg.exe` and `ffprobe.exe` are available.

### 2. Install Rust and Cargo

Use the current stable toolchain from [rustup](https://rust-lang.org/tools/install/). On Linux or macOS, run the installer and load Cargo into the current shell.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
```

On Windows, run `rustup-init.exe` from the same download page, select the stable MSVC toolchain and reopen PowerShell. If you already manage Rust with rustup, use `rustup update stable` to update it.

Check that the compiler, package manager and media tools are available.

```sh
rustc --version
cargo --version
ffmpeg -version
ffprobe -version
```

For the desktop build, also run `pkg-config --modversion gtk4`. Rust probes every recording with ffprobe. Video extraction requires FFmpeg with the `libmp3lame` encoder. See [native dependency checks](rust/README.md#native-dependencies) for troubleshooting.

### 3. Choose one Rust build

Cargo downloads and compiles the dependencies pinned in [rust/Cargo.lock](rust/Cargo.lock). Choose one of the following builds. They write to the same executable path.

#### Build the desktop and CLI

On Linux or macOS the default build includes both interfaces. Only the desktop needs a graphical session.

```sh
cargo build --manifest-path rust/Cargo.toml --release --locked
./bin/voicebrief-rs --help
./bin/voicebrief-rs --gui
```

#### Build the CLI only

Use this on Windows or on a machine without GTK. Start with the [native dependencies and Rust toolchain](#install-voicebrief-rust) above, skipping the GTK packages. The CLI-only executable supports transcription and both formatting modes.

```sh
cargo build --manifest-path rust/Cargo.toml --release --locked --no-default-features
```

On Linux or macOS run `./bin/voicebrief-rs --help`. On Windows use PowerShell.

```powershell
.\bin\voicebrief-rs.ps1 --help
```

The [shell](bin/voicebrief-rs) and [PowerShell](bin/voicebrief-rs.ps1) launchers look in `rust/target/release` first and then `rust/target/debug`. They honor `CARGO_TARGET_DIR` and keep your working directory. If neither build exists, they use Cargo to build and run the default release, with CLI only on Windows. Rebuild explicitly after source changes or to switch variants.

### Optional user installation

To run `voicebrief-rs` from any directory without keeping the checkout on your `PATH`, install one variant directly with Cargo. You can use this in place of the build step above.

| Variant | Command from the repository root |
| --- | --- |
| Desktop and CLI | `cargo install --path rust --locked` |
| CLI only | `cargo install --path rust --locked --no-default-features` |

Cargo normally installs the executable in `~/.cargo/bin` or `%USERPROFILE%\.cargo\bin`. Check that directory is on `PATH` and run `voicebrief-rs --help`. To remove the Cargo installation, run `cargo uninstall voicebrief-rs`. The Python launcher stays in place.

## Install VoiceBrief Python

Install [uv](https://docs.astral.sh/uv/getting-started/installation/) and the native dependencies for [PyGObject](https://pygobject.gnome.org/getting_started.html), Cairo and FFmpeg. The [Python project](pyproject.toml) includes PyGObject and pycairo in its regular dependencies, so a single sync covers the CLI and desktop.

**Ubuntu or Debian** with `libgirepository-2.0-dev` available

```sh
sudo apt update
sudo apt install build-essential ffmpeg pkg-config python3-dev libcairo2-dev libgirepository-2.0-dev gir1.2-gtk-4.0
```

**macOS** with the Xcode Command Line Tools and Homebrew

```sh
brew install ffmpeg pkg-config cairo gobject-introspection gtk4
```

Sync the environment and check the Python CLI from the repository root.

```sh
uv sync --locked --python 3.13
uv run python -m voicebrief --help
uv run python -m voicebrief --gui
```

Python 3.11 and 3.12 are also supported. On Python 3.13, uv installs the `audioop-lts` backport automatically. The existing [shell launcher](bin/voicebrief) uses uv when available. The [PowerShell launcher](bin/voicebrief.ps1) uses the active Python environment. On Windows, activate it with `.\.venv\Scripts\Activate.ps1` before running `voicebrief.ps1`.

## OpenAI configuration

Both applications read `OPENAI_API_KEY` from the environment or a private `.env` file. When working from the repository root, you can share one `.env` file there. Existing process values take priority.

```dotenv
OPENAI_API_KEY=replace_with_your_key
OPENAI_MODEL=gpt-6-luna
```

`OPENAI_MODEL` is optional and selects the text model. The default is `gpt-6-luna`. Choose a model available to your account. Speech recognition uses `whisper-1` first and falls back to `gpt-4o-mini-transcribe` if the primary request fails.

When launching Rust from elsewhere, set `VOICEBRIEF_ENV_FILE` to an absolute path or use `~/.config/voicebrief-rs/env`. See [Rust settings](rust/README.md#settings) for file lookup order and endpoint configuration.

Keep your key out of version control. Transcription sends audio to the configured service. Formatting also sends the raw text and custom instructions. These requests may incur charges. Help and offline tests need no key.

## Usage

Use the repository launchers directly or add `bin/` to the current session's `PATH`. From the repository root, run `. ./setpath.sh` in a POSIX shell or `. .\setpath.ps1` in PowerShell. Use the examples for your chosen application. The `--gui` examples require a desktop build.

```sh
# Rust
voicebrief-rs audio.mp3
voicebrief-rs "meeting recording.mp4" notes -o -m
voicebrief-rs --gui

# Python
voicebrief audio.mp3
voicebrief "meeting recording.mp4" notes -o -m
voicebrief --gui
```

Both CLIs accept `SOURCE [DESTINATION]` and the following options.

| Option | Effect |
| --- | --- |
| `-v`, `--video` | Force audio extraction. MP4, MOV, MKV, AVI and WebM are detected automatically. |
| `-o`, `--optimized` | Save an edited and organized transcript. |
| `-m`, `--markdown` | Save the full transcript as Markdown. Combine with `-o` for both formats. |
| `--custom-instructions TEXT` | Append instructions to each formatting prompt. |
| `--prompt-file FILE` | Read instructions from a UTF-8 file. Choose one instruction source. |
| `-V`, `--verbose` | Enable debug logging. Lowercase `-v` controls extraction. |
| `--log-level LEVEL` | Choose `DEBUG`, `INFO`, `WARNING`, `ERROR` or `CRITICAL`. The environment setting is `VOICEBRIEF_LOG_LEVEL`. |
| `-g`, `--gui` | Open the desktop. Use this flag alone. |
| `-h`, `--help` | Show command help. |

```sh
voicebrief-rs audio.mp3 -o --custom-instructions "Preserve speaker names."
voicebrief audio.mp3 -m --prompt-file my_prompt.txt
```

The GTK desktop offers source and destination pickers, extraction settings, log level and a custom instructions editor. It writes raw and optimized transcripts. Use the CLI for Markdown.

### Output files

For `meeting.mp4`, extraction creates `meeting.wav` and `meeting.mp3` beside the video. An unsplit recording produces `transcription_meeting.txt`. With both formatting flags, it also produces `optimized_transcription_meeting.txt` and `full_md_transcription_meeting.md`.

Audio at or above 20 MiB is split into numbered files such as `meeting_chunks/meeting_000.mp3`. Each chunk gets a raw text file. Combined filenames use the first transcript's stem. An explicit destination moves only the text outputs. Otherwise text is saved beside the audio or its chunks.

Rust preserves existing outputs by adding numeric suffixes. When comparing the applications, use separate copies of the recording to keep audio and chunk files separate too.

## Development

Run the offline Rust suite from the repository root. Add `--no-default-features` for the CLI-only build.

```sh
cargo test --manifest-path rust/Cargo.toml --locked
```

The [Rust guide](rust/README.md#checks-and-packages) covers formatting, linting, GTK testing and release packages. For Python, run the tests or the complete check sequence.

```sh
uv run python -B -m pytest -q -p no:cacheprovider
uv run check-all
```

[check-all](devenv/run_checks.py) runs Black, Flake8, mypy and pytest in order and stops at the first failure. Black formats files in place. Flake8 uses [.flake8](.flake8). The Python project migrated from Poetry to uv with [poetry2uv](https://github.com/soyrochus/poetry2uv).

## Contributing & Principles of Participation

Pull requests are welcome. For major changes, please open an issue first
to discuss what you would like to change.

Please make sure to update tests as appropriate.

Everyone is welcome to open issues, propose pull requests, share ideas or improve documentation.
Participation is open to all, regardless of background or viewpoint.

This project follows the [FOSS Pluralism Manifesto](./FOSS_PLURALISM_MANIFESTO.md),
which affirms respect for people, freedom to critique ideas, and space for diverse perspectives.

## Copyright and license

Copyright © 2024,2026 Iwan van der Kleijn

Licensed under the [MIT License](LICENSE.txt).
