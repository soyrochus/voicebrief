# Verification notes for VoiceBrief Rust 0.1.0

## Linux reference run

The compatibility reference is the Python tree at `6ae7c88`. The two programs were run using separate copies of the same synthetic media. The Python suite passed all 33 tests. Rust passed 25 offline tests in each build variant plus a separate GTK workflow under Xvfb. No live provider request was made.

- The offline tests use real FFmpeg and ffprobe, local HTTP doubles and temporary outputs. They cover CLI exit codes, instructions and model settings, missing tools, invalid inputs, response rejection, complete fallback bytes, blank text, summary, ordered writes and existing output preservation. The document cases made zero requests and created no transcript directory.
- A generated MP4 uses a 300 ms picture, a 250 ms first audio track, and a one-second default audio track starting late at 48 kHz. The selected track plays through its end. Both outputs are stereo at 44.1 kHz. MP3 uses 128 kbps.
- PCM files at 20 MiB minus four bytes, exactly 20 MiB and 20 MiB plus four bytes exercise both sides of the split boundary. Tests check reconstructed length, opening and closing markers, stale directories, ordered requests, and text destinations. A separate deliberately inaccurate duration estimate produces an oversized child. An impossibly low limit exercises the no-progress error.
- The GTK test checks path widths, compact switches, resize behavior, focus navigation, a long path, disabled controls, failed jobs, recovery and a successful optimized transcript. The default desktop has Markdown off.
- Both Linux archives were extracted outside the checkout. The CLI subprocess tests ran with a PATH containing only FFmpeg and ffprobe. Neither executable linked Python and the CLI-only build had no GTK linkage. An execution trace of a local video job showed only ffprobe and FFmpeg as Rust child programs.
- The installed Linux shortcut opened the GTK application in Xvfb. Selecting a generated WAV through the native picker and pressing Start Processing made one speech and one formatting call to a local Rust stub. The job produced raw and optimized text. The Python and Rust windows could open together. The original launchers and environment file retained their checksums.
- Synthetic records in `tests/fixtures` come from the legacy manual Luna validator. The 949-word input produced one 1,300-token request. The 3,251-word input measured 4,276 tokens and split into 3,862 and 414 tokens, matching Python. The echo check verifies order, names, IDs, confirmed counts, budgets and negations. A separate test checks both formatting prompts, separators and raw preservation.

## Local timing

Ubuntu 26.04, AMD Ryzen 9 5900HX, native x86-64 release with GTK 4.22.4, FFmpeg 8.0.1 and the existing Python 3.13 environment. Timings include process startup. Each case had one warm-up and five measurements. The table shows median and maximum elapsed milliseconds, maximum resident size reported by GNU time in KiB, and requests per job.

| Case | Python median / max | Rust median / max | Python / Rust peak KiB | Calls each |
| --- | ---: | ---: | ---: | ---: |
| Help | 40 / 40 | 17 / 18 | 17,808 / 26,416 | 0 |
| Two-second WAV, raw only | 493 / 508 | 60 / 61 | 63,236 / 54,012 | 1 |
| Two-minute MP4, optimized and Markdown | 2,012 / 2,065 | 777 / 800 | 130,188 / 58,312 | 5 |

A local service returned the long fixture as speech and echoed each formatting payload. The three text files matched byte for byte. The MP4 held a 128 × 96 black image at 5 fps and a 600 Hz tone at 44.1 kHz, encoded as MPEG-4 video and AAC. Both applications used the same system FFmpeg. Each run started in a fresh directory. In one Rust video run, input validation took 35 ms, extraction including output checks 676 ms, speech 5 ms, batching 61 ms, and the two formatting stages 1 ms each. Partitioning and individual file writes each took less than 1 ms. Real network and model latency can dominate these local savings.

Rust retained 5,292,032 WAV frames where Python produced 5,292,000. The difference is 32 frames, about 0.73 ms. This implementation avoids a hard video-duration cutoff. It does not claim sample identity or establish that a given drift is acceptable for speech.

## Synthetic speech comparison

FFmpeg's Flite synthesizer generated an opening statement and a closing statement after a pause. The second started at 12 seconds and extended beyond a 14-second picture. The two applications extracted WAV from separate copies of each AAC video. The following measurements use the first channel at 44.1 kHz.

| Input | Python / Rust frames | Opening correlation | Closing correlation | Difference in last active sample |
| --- | ---: | ---: | ---: | ---: |
| 44.1 kHz mono | 647,829 / 648,192 | 1.0000 | 0.9743 | 5 frames earlier in Rust |
| 48 kHz stereo | 647,829 / 648,212 | 1.0000 | 0.9742 | 5 frames earlier in Rust |

Correlation used the opening and closing two-second windows on the Python timeline without alignment correction. Activity used an absolute magnitude above 200 on signed 16-bit samples. Both runs retained the opening and closing signal, with identical peak levels in each window. Rust retained about 8–9 ms of additional total duration. These measurements do not check word accuracy. A human listening comparison and acceptance thresholds remain open.

## Review and reproduction

Run the check targets listed in README.md. To check a packaged binary, set `VOICEBRIEF_TEST_BIN` to its absolute path and optionally set `VOICEBRIEF_TEST_PATH` to a directory containing only ffprobe and ffmpeg. Then run `cargo test --locked --test pipeline`. The CLI subprocesses run outside the checkout. The library tests still exercise the compiled library.

The paid synthetic check requires both explicit opt-in and a named existing environment file. It accepts only the default OpenAI endpoint and `gpt-6-luna`. It submits synthetic text only, allows at most three requests, checks a 15,000-token allowance using estimated input and bounded completion lengths, and disables retries. Token estimates are approximate. Execute only after deciding to incur charges.

```sh
VOICEBRIEF_LIVE_LUNA=yes VOICEBRIEF_ENV_FILE=/absolute/path/to/settings \
  cargo test --locked --lib provider::validation::live_luna -- --ignored --exact --nocapture
```

Open review items include representative speech in multiple languages, alignment and clipping on long and variable-frame-rate recordings, opening and closing words, model access and quality, and native macOS and Windows testing. Distribution currently relies on system FFmpeg and GTK. Platform packaging, signing and clean-machine compatibility need verification on each target. The Python application remains available independently.
