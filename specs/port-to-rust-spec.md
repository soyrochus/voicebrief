# VoiceBrief proposal for parallel Python and Rust applications

**Confirmed scope · Keep the legacy Python application unchanged. Build a complete, independent Rust application alongside it in this repository.**

**Revision 3 · 28 December 2026 · Implementation details open for human review**

Users keep their existing Python commands, desktop launchers and automation. They can explicitly choose VoiceBrief Rust for the same workflows. The Rust application must run without an installed or bundled Python interpreter.

**Replacing Python is deferred.** Releasing the Rust application, matching features or meeting performance goals will not change the default, deprecate the Python application or remove any Python files. Any such change requires a separate proposal and an explicit future decision.

[Python baseline at `6ae7c88`](https://github.com/soyrochus/voicebrief/tree/6ae7c883df0151185133033c2eac9afac4c69de7) · [Current usage](../README.md) · [Desktop layout](new_form.png)

**Review guide.** Start with the [open decisions](#1-scope-and-review-decisions), then review the [Rust architecture](#2-target-architecture), [compatibility requirements](#3-compatibility-requirements), [media checks](#4-input-safety-and-audio-fidelity), [milestones](#6-rust-development-milestones) and [release checklist](#7-rust-release-and-coexistence-checks).

## 1. Scope and review decisions

**One repository, two applications.** Leave `voicebrief/`, the root Python project files, tests, dependencies, lockfiles, scripts, documentation and release process in place. All implementation work below applies to Rust. Use the existing Python behavior as a reference and document any intended differences. Do not move the legacy application into a subdirectory or require Python users to install Rust.

**Proposed layout and commands.** Keep Rust source, tests, fixtures, build metadata, packaging and documentation under a new `rust/` directory. The proposed executable name is `voicebrief-rs`. This keeps the current `voicebrief` name and its shortcuts available to Python users.

| Workflow | Legacy Python, unchanged | New Rust application, opt-in |
|---|---|---|
| Process a recording | `voicebrief meeting.mp4 -o -m` | `voicebrief-rs meeting.mp4 -o -m` |
| Open the desktop | `voicebrief --gui` | `voicebrief-rs --gui` |
| Run offline tests from the repository root | `python -B -m pytest -q -p no:cacheprovider` | `cargo test --manifest-path rust/Cargo.toml --locked` |

Keep the original Python imports and `python -m voicebrief` available. Give Rust its own library API. Installing one application must never redirect the other's commands or change file associations. Users choose which application to launch. Neither application should run the other automatically.

**Rust dependencies.** Invoke native FFmpeg and ffprobe for media work and use the configured remote service for speech and text. The proposed Rust desktop uses native GTK libraries. Their distribution is a separate decision under V6 and V7. Keep the legacy Python environment and media dependencies untouched.

| ID | Review topic | Proposed direction | Status or reviewer amendment |
|---|---|---|---|
| V1 | Input validation | Reject known documents and invalid files locally. Confirm an audio stream before uploading ambiguous inputs. Decide whether all inputs require probing. | Open |
| V2 | Audio equivalence | Preserve track choice, speech, usable duration and output formats. Set tolerances for drift, clipping and transcription differences using representative speech. | Open |
| V3 | Existing files | Keep WAV, MP3, chunks and transcripts in their current locations. Decide how to handle an existing output or a repeated run without data loss. | Open |
| V4 | Request scheduling | Keep sequential requests for the first release. Evaluate limited concurrency separately after parity. | Open |
| V5 | Application scope | Keep Python unchanged and build a full Rust application in this repository. The Rust package has no Python runtime dependency. | Confirmed |
| V6 | Platform coverage | Target the CLI on Linux, macOS and Windows. Preserve the documented GTK desktop on Linux and macOS. Decide whether Windows desktop support joins this release. | Open |
| V7 | Distribution | Compare system-installed and packaged FFmpeg, ffprobe and GTK. Verify availability, codec support, redistribution terms and installation size per platform. | Open |
| V8 | Provider configuration | Preserve the implemented OpenAI workflow. Document effective settings for Rust and review Azure support separately. | Open |
| V9 | Future substitution | Whether Rust will ever replace Python, take over its commands or become the default is outside this plan. Both applications remain available. | Deferred |

## 2. Target architecture

Use `rust/Cargo.toml` and `rust/Cargo.lock` for the Rust project. A shared Rust library powers the `voicebrief-rs` CLI and desktop. Keep the CLI usable on a headless machine. The module names and crate choices below are proposals.

| Python reference | Independent Rust implementation | Required behavior |
|---|---|---|
| [Command line](../voicebrief/__main__.py) and [logging](../voicebrief/logging_utils.py) | `cli`, `config` and `logging`, with `clap`, a dotenv reader and structured logs | Parse options, resolve settings, load prompt files and return the expected exit status. |
| [GTK application](../voicebrief/gui.py) | `desktop` using Rust GTK 4 bindings | Keep widgets on the UI thread, run work in the background and deliver status, errors and completion events. |
| [Pipeline](../voicebrief/app.py) and [transcript data](../voicebrief/data.py) | `runner`, `types` and `output` | Own source and destination paths, ordered transcripts, optional formatted outputs and the audio extraction flag. |
| [MoviePy and pydub conversion](../voicebrief/video.py) | `media::probe` and `media::extract` using Rust process APIs | Inspect streams, select the correct track, produce WAV and MP3, verify outputs and clean up failed jobs. |
| [Audio splitting](../voicebrief/audio.py) | `media::partition` | Estimate segment duration, run FFmpeg stream copy, recheck sizes and preserve chunk order. |
| [Speech and text requests](../voicebrief/gptapi.py) | Rust `speech` and `text` adapters using an HTTP client and JSON types, for example `reqwest` and `serde` | Send multipart audio and chat requests, retain model overrides, handle fallback and validate replies. |
| [Tokenization, prompts and text batching](../voicebrief/gptapi.py) | `tokenizer`, `batching` and `prompts` with a Rust tokenizer candidate such as `tiktoken-rs` | Match encoding selection and measured boundaries on saved examples. Ensure tokenizer data is available without a Python cache. |

### How one job runs

1. Resolve options and paths. Validate the media before creating an output directory or contacting a provider. Keep the optional UTF-8 prompt file separate from the media input.
2. Apply the video settings. If extraction is required, create and validate the two audio artifacts. Use the resulting MP3 as the audio source. Pass ordinary audio directly to the splitter.
3. Produce an ordered list of validated inputs. Transcribe each one and save its raw text immediately. Preserve completed raw transcripts if a later step fails.
4. Generate the optimized transcript and Markdown independently from the same raw transcripts when requested. Write each formatted file only after all of its batches have completed successfully.
5. Return the Rust equivalent of `VoicebriefResult`. Retain `source_path`, `audio_path`, ordered `transcripts`, `optimized_transcript`, `markdown_transcript` and `extracted_audio`. Each transcript carries its text and path. Both interfaces report the same results and errors.

## 3. Compatibility requirements

### Command line and desktop

- Retain the positional source and optional destination. Preserve `-v/--video`, `-m/--markdown`, `-o/--optimized`, `-V/--verbose`, `--custom-instructions`, `--prompt-file`, `--log-level`, `-g/--gui` and help. Test the distinction between lowercase `-v` and uppercase `-V`.
- Preserve exit status 0 for success, 1 for processing errors and 2 for usage errors. Test the existing cases where combining inline instructions with a prompt file returns 1 and mixing `--gui` with a media path returns 2. Help must work without credentials, a display or FFmpeg.
- Keep source and destination pickers, forced extraction off by default, automatic video detection on, log level selection, custom instructions, Start Processing and the activity log. The current GUI generates an optimized transcript and leaves Markdown off. Match that behavior.
- Follow the [layout instructions](../AGENTS.md) and [target image](new_form.png). Both path fields expand horizontally. Switches remain compact. The log below Start Processing fills the remaining height. Retain the custom instructions editor added after the reference image. Verify resizing, keyboard navigation and long paths.
- Disable repeat starts while work is active. Restore the button after success or failure. Handle a missing display with an actionable message. Test GUI launch from the desktop as well as a shell, including macOS library discovery without the Python re-execution workaround.

### Files and destinations

The current runner uses the audio chunk's directory for raw text when no destination is given. Combined output names derive from the first raw transcript. An offline two-chunk check with mock speech and text responses confirmed the following paths.

| Input or option | Expected output |
|---|---|
| Unsplit `meeting.mp3` with no formatting flags | `transcription_meeting.txt` beside the audio |
| `meeting.mp4` with extraction | `meeting.wav` and `meeting.mp3` beside the video, followed by the normal audio workflow |
| Split `meeting.mp3`, no destination | `meeting_chunks/meeting_000.mp3`, `meeting_chunks/meeting_001.mp3` and their respective `transcription_meeting_000.txt` and `transcription_meeting_001.txt` files in that directory |
| Same split input with `-o -m` | Also write `optimized_transcription_meeting_000.txt` and `full_md_transcription_meeting_000.md` in the first transcript's directory |
| Explicit destination | Put raw and formatted text there. Leave extracted audio and chunks in their normal media locations. |

Test paths containing Unicode, spaces and multiple dots. Reject a destination that is an existing file. Never overwrite the source or mistake stale chunks from an earlier run for new input. The Python and Rust naming conventions can target the same paths. Under V3, check for collisions before writing and protect earlier results. For comparative tests, copy the media into separate directories because a different transcript destination alone will not isolate extracted WAV, MP3 or chunk files.

### Configuration, requests and transcript fidelity

Treat the settings and model names below as the behavior of the pinned baseline. Keep changes to models or provider support separate from the initial Rust implementation.

| Area | Behavior to preserve and test |
|---|---|
| Configuration | Read `OPENAI_API_KEY` and `OPENAI_MODEL` from the process environment and `.env` with existing environment values taking precedence. Test file discovery from a different working directory. Retain `VOICEBRIEF_LOG_LEVEL`, explicit log level and verbose mode. |
| Speech recognition | Submit each audio file as multipart data to the transcription endpoint using `whisper-1` first. On a primary request failure, retry with `gpt-4o-mini-transcribe` from the beginning of the file. Verify the complete audio payload reaches both attempts. Distinguish provider fallback from transport retries and count actual requests. |
| Text generation | Preserve the Chat Completions request, `gpt-6-luna` default and `OPENAI_MODEL` override. The text model does not select the speech model. Preserve the separate summary helper in the Rust library without adding an automatic summary step to the CLI. |
| Instructions | Append trimmed inline or UTF-8 file instructions to each appropriate system prompt. Keep the original raw transcript intact and preserve the distinct optimized and Markdown prompts. |
| Local token budget | Use the model's encoding where known and retain the `cl100k_base` fallback. The 4,000-token input budget is a local approximation for transcript payloads, excluding prompt and protocol overhead. Preserve literal special-token-like text and Unicode character boundaries. |
| Formatting | Preserve order, blank-input behavior and preferential splitting at paragraphs and words. Recheck each final batch against the budget. Join optimized replies with `\n\n` and Markdown replies with `\n\n---\n\n`. |
| Failure handling | Reject a missing transcript list before creating a client. Blank transcripts make no formatting requests. Require nonblank content and a `stop` finish reason for each formatted batch. A failed batch must leave no partial formatted file. |

The [sample environment file](../example.env) lists Azure settings, but [the current client](../voicebrief/gptapi.py) constructs a direct OpenAI client. Under V8, document effective settings in `rust/README.md` and leave the legacy sample and `.env` unchanged. Never silently reroute an upload to a different provider. Keep credentials, request bodies, prompts and transcript contents out of logs and packaged examples.

## 4. Input safety and audio fidelity

### Prevent accidental document uploads

In an offline test, small Word, Excel and PowerPoint documents reached the mock speech client with all their original bytes. The mock made no network requests. The current runner treats inputs outside the recognized video extensions as audio, and files below 20 MiB bypass splitting. V1 addresses this risk as a proposed safeguard in the Rust application only.

1. Reject missing, empty, unreadable and non-file inputs. Reject at least `.docx`, `.xlsx` and `.pptx` case-insensitively, including when video extraction is forced or automatic detection is off. Review coverage of other document and archive types.
2. Check content locally so a renamed document such as `report.mp3` cannot pass by suffix alone. Use ffprobe for uncertain files. Probing every input would add a dependency for small audio files that currently skip splitting. If a necessary check cannot run, explain the missing tool and avoid uploading unverified data.
3. Accept only validated media in the Rust upload adapter. A file-picker filter helps users select media, but all paths, including library calls, must pass the same checks. Keep rejection outside the provider fallback logic.
4. Test with generated invalid files and a local HTTP stub. Verify zero provider requests, no new destination directory and no output files. Show a clear message such as “This is an Office document. Select an audio or video file. Nothing was uploaded.”

### Extract audio with FFmpeg in Rust

Keep case-insensitive detection of `.mp4`, `.mov`, `.mkv`, `.avi` and `.webm`. Preserve forced video extraction for other valid media. Probe stream metadata and select the same audio track as the baseline. Have Rust invoke FFmpeg with an argument list and produce WAV and 128 kbps MP3 in one pass where compatible. Honor an explicit audio output path in the library.

Write to temporary files, check both outputs and publish them under V3. On failure, clean up only this job's temporary artifacts. Test audio streams that start late or outlast their video container. Check the first and last spoken words before adopting a duration limit. If V2 requires identical decoded samples, resolve differences in the Rust implementation before release.

### Preserve partitioning and order

Use the original audio path below 20 MiB. At or above that threshold, estimate segment duration from measured size and duration using the existing 0.85 safety factor. Preserve the whole-second rounding and lower bound of one second. The existing [audio test](../tests/test_audio.py) expects 728 seconds for a 28 MiB recording lasting 1,200 seconds.

Use FFmpeg stream copy, numbered chunks and reset timestamps. Recheck each chunk's size and subdivide only oversized pieces. Keep subdivisions in place in the sequence. Fail clearly if repeated splitting makes no progress. Never upload an oversized piece.

| Test input | What reviewers should compare |
|---|---|
| Mono and stereo speech at 44.1 and 48 kHz, quiet passages and pauses | Track choice, sample rate, channels, duration, decoded alignment, missing or repeated words |
| Multiple audio tracks, variable frame rate and mismatched stream durations | Correct language and track, opening and closing speech, drift across a long recording |
| Audio just below, at and above 20 MiB, plus an oversized child chunk | Chunk sizes, order, reconstructed content and destination paths |
| Missing audio, corrupt video, absent FFmpeg or ffprobe, interrupted conversion | Clear errors, no unexpected upload, original and previous outputs preserved |
| Repeated jobs with a shorter replacement recording | Only the current recording's chunks and transcript content appear in the result |

## 5. Performance measurements and goals

The original Linux comparison used a two-minute synthetic video with a tone. Both output files were retained. Times are medians from five measured runs after one warm-up and exclude transcription and formatting.

| Extraction path | Median elapsed time |
|---|---:|
| Existing MoviePy and pydub implementation | 1,045 ms |
| Direct FFmpeg from Python, including duration probe | 651 ms |
| Same FFmpeg options through a Rust helper | 654 ms |

Direct conversion saved about 38% of extraction time. Python and Rust produced similar timings when invoking the same FFmpeg options. These experiments measured only extraction. The full Rust application has yet to be benchmarked.

An initial conversion produced 32 extra frames. Limiting duration restored the original 5,292,000 frames at 44.1 kHz, but the decoded samples still differed. At 119 seconds, a short WAV window matched after shifting 50 frames, about 1.13 ms. This tone test establishes neither speech accuracy nor an acceptable tolerance. Record the approved speech comparison and timing criteria under V2.

- **Measure complete jobs.** Separate startup, validation, extraction, partitioning, provider wait, batching, formatting and writing. Compare release builds on the same fixtures, FFmpeg versions and mock replies. Record median and slow-run latency, peak memory, output differences and provider call counts. Keep any authorized live comparisons separate.
- **Optimize text batching.** Preparing a single synthetic transcript of 4,000, 16,000 and 64,000 repeated tokens took about 2, 80 and 474 ms respectively in Python. If both output modes use the same raw input, encoder and budget, reuse measured boundaries. Never pass one mode's generated output into the other.
- **Evaluate concurrency separately under V4.** If provider waiting dominates, compare sequential execution with two in-flight requests. Force out-of-order completions and rate-limit errors in tests. Preserve input order, stop submitting work after terminal failure and account for requests already in flight and possible additional cost.

## 6. Rust development milestones

Every milestone adds to the Rust application. The Python application remains usable from the same checkout throughout development and after the Rust release. Compare the applications using separate copies of the same fixtures, isolated output directories and deterministic provider replies. Never duplicate a live request for comparison.

| Milestone | Work | Evidence needed to move on |
|---|---|---|
| M0 · Capture current behavior | Record the Python baseline commit and run the 33 existing offline tests. Generate reusable media samples, expected paths, token counts, prompt payloads, results and error cases. | Reviewers identify any intentional changes. The Rust suite can consume the fixtures without Python, user recordings or live credentials. |
| M1 · Native core and CLI | Under `rust/`, create the Cargo project, CLI, configuration reader, typed results, logging and shared runner. Use local doubles for media and provider work. | Help, argument conflicts, exit codes, paths, logging and output names match the baseline in a headless environment. |
| M2 · Media pipeline | Add source checks, FFmpeg and ffprobe integration, WAV and MP3 output, partitioning and safe cleanup. | The media matrix passes. Record V1–V3 decisions. Invalid input never reaches an upload, and valid speech meets the agreed tolerance. |
| M3 · Speech and text | Implement HTTP adapters, fallback, tokenization, prompts, summary helper and both formatting modes. | End-to-end CLI tests pass with a local HTTP stub. Compare multipart payloads, Unicode boundaries, output text, call counts and failure behavior. |
| M4 · Rust desktop | Build the Rust desktop using the shared runner. Verify layout, progress, errors and repeated use. | A reviewer completes equivalent CLI and GUI workflows on each approved desktop platform and confirms the required layout. |
| M5 · Side-by-side release | Package VoiceBrief Rust under a distinct name, with independent installation, updates and documentation. | Test Rust alone and with the legacy application installed. Verify that upgrading or uninstalling Rust leaves Python operational. |

### Independent builds and distribution

- Keep Rust formatting, linting, tests and packaging separate from [the Python checks](../devenv/run_checks.py). Use a dedicated Rust build workflow and Rust-specific artifact names. Keep the existing root manifests, lockfiles, `.python-version` and `.flake8` unchanged.
- Install `voicebrief-rs` or `voicebrief-rs.exe` in its own location with a distinct desktop application ID and “VoiceBrief Rust” shortcut. Preserve [the shell launcher](../bin/voicebrief), [PowerShell launcher](../bin/voicebrief.ps1) and PATH setup scripts. Keep the existing `voicebrief` command bound to Python.
- Verify FFmpeg, ffprobe, required encoders, native GUI libraries and tokenizer data on clean systems. Confirm the CLI operates without a graphical session. If GTK linkage prevents headless installation, provide a CLI-only build while keeping the full desktop release.
- Add independent equivalents of the [audio](../tests/test_audio.py), [CLI](../tests/test_cli.py) and [batching tests](../tests/test_gptapi_batching.py) under `rust/tests/`. Preserve coverage from the [manual validation tool](../tests/manual_luna_validation.py) and its [validation notes](../tests/LUNA_VALIDATION.md). Keep paid tests explicitly opt-in. The offline suite must run without an API account.
- Put Rust installation, usage and configuration guidance in `rust/README.md`. Read compatible environment settings without rewriting the legacy configuration. Give Rust separate settings, logs and cache locations for anything it persists. Do not copy secrets into builds or test fixtures.

## 7. Rust release and coexistence checks

- [ ] **Native build.** From `rust/`, run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked`, `cargo test --workspace --locked` and `cargo build --workspace --release --locked`. The Rust suite and fixture readers run without Python.
- [ ] **Rust without Python.** Inspect only the Rust release artifacts, linked libraries and child processes for embedded interpreters, Python DLLs, bytecode, Python subprocesses and interpreter-backed services. Test the installed Rust application with Python, uv and the Rust toolchain absent or inaccessible. Python source in the shared repository is expected.
- [ ] **Installed application.** From outside the checkout, run `voicebrief-rs --help`, transcribe short and split audio, and process video with `-o -m`. Repeat the supported desktop workflow with `voicebrief-rs --gui`. Use a controlled local service for test requests and verify the installed binary and output paths.
- [ ] **Audio fidelity and input safety.** Record the selected track, timing measurements, first and last words, chunk order, missing or repeated speech and invalid-input request counts. Have a reviewer listen to representative speech. A mock transcript cannot prove recognition quality.
- [ ] **Text fidelity.** Test 3,999, 4,000, 4,001 and 9,500 local tokens, blank input, missing transcripts, multilingual text, emoji, long unbroken text and literal special-token strings. Verify distinct prompts, custom instructions, raw transcript preservation and both separators.
- [ ] **Failure and recovery.** Exercise primary speech failure, exhausted fallback, malformed replies, rate limits, incomplete formatting, missing media tools and failed writes. Verify error messages, previous outputs, temporary file cleanup and GUI recovery. Do not silently repeat a paid job.
- [ ] **Coexistence.** Run the Python suite and verify the legacy CLI and GUI before and after installing, updating and uninstalling VoiceBrief Rust. Check that Python imports, launcher resolution, credentials and existing WAV, MP3, chunk and transcript files remain intact. Test both installation orders.
- [ ] **Release evidence.** Attach benchmark results and platform checks. Roll back only the Rust installation if needed. No failed Rust job should be replayed automatically through Python.

### Future decision on Python

Shipping VoiceBrief Rust completes this proposal. Continue to offer both applications. If a replacement is considered later, review real usage, feature gaps, performance, maintenance costs, compatibility with existing scripts and user feedback. Record any decision in a separate proposal. No switch date or retirement schedule is assumed.

## Review record

| Revision | Decision | Remaining review |
|---|---|---|
| 1 | Proposed keeping Python and optimizing media processing. Superseded. | Input safety findings and conversion measurements retained. |
| 2 | Proposed replacing Python with a complete Rust application. Superseded. | Keep the Rust functionality and compatibility goals. |
| 3 | V5 confirmed. Both implementations coexist in this repository. V9 deferred. | Review V1–V4 and V6–V8, the proposed `rust/` layout, `voicebrief-rs` name and independent release tests. |
| Next | Reviewer and date | Record accepted changes, exceptions and links to verification results here. |
