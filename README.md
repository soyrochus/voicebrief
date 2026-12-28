# Voicebrief

Converts video / audio conversations to text and subsequently provides a summary into a manageable report.


![Voicebrief converts video / audio conversations to text ](images/voicebrief_small.png)

Note: this project was miograted from using Poetry to [uv](https://github.com/astral-sh/uv) with [poetry2uv](https://github.com/soyrochus/poetry2uv)

## Installation


Clone the repository. Use the fast Python package manager [uv](https://github.com/astral-sh/uv) to install all the dependencies of Voicebrief.

Voicebrief currently supports Python 3.11-3.13.

```bash
uv sync
```

**Note:** Before running `uv sync`, install platform-specific dependencies. See the [System Dependencies](#system-dependencies) section below for details.

If your default interpreter is Python 3.14+, run `uv sync --python 3.13`.

## Configuration for usage with OpenAI

Create a text file _".env"_ in the root of the project. This will contain the "OPENAI_API_KEY" environment variable used by the application to obtain the token associated to a valid OpenAI account when calling the API. 

```bash
OPENAI_API_KEY=sk-A_seCR_et_key_GENERATED_foryou_by_OPENAI
OPENAI_MODEL=gpt-6-luna  # Optional: default text formatting and summary model
```
The key is loaded into the execution context of the application when run from the command line or run in the debugger.

Alternatively, if the file is not present, then 'voicebrief' will look for the environment variable "OPENAI_API_KEY".

You can also specify a different OpenAI model by setting the `OPENAI_MODEL` environment variable (for example, "gpt-6-luna" or another supported text model). This does not select the speech recognition model.


## Tests, checks etc


Voicebrief uses the following tools to test and verify the code:

- [pytest](pytest.org/): my favourite Python testing tool
- [mypy](https://mypy-lang.org/): Optional static type checking for Python
- [flake8](https://flake8.pycqa.org/): lightweight linting tool/style enforcer (PEP8)
- [black](https://github.com/psf/black): Python code formatter

You can run each tool with:

```bash
uv run tool-name [path]
```

for example:

```bash
uv run mypy voicebrief
```

or run all tools automatically with:

```bash
uv run check-all
```
In this case, the 'check-all' command stops running the commands if one fails.


Note that the 'flake8' tool obtains its settings from the '.flake8' config file, not pyproject.toml.

The 'check-all' command is implemented in the dev_env/runchecks.py script. You can run it directly with:

```bash
uv run python devenv/run_checks.py
```


## Usage

Usage of the tool:

```bash
voicebrief -h
usage: voicebrief [-h] [-v] [-m] [-o] [-V] [--custom-instructions CUSTOM_INSTRUCTIONS]
                  [--prompt-file PROMPT_FILE] [--log-level {CRITICAL,ERROR,WARNING,INFO,DEBUG}] [-g]
                  [path] [destination]

Voicebrief - Converts video / audio conversations to text and subsequently provides a summary into a manageable report.

positional arguments:
  path         Path to the media file
  destination  Optional destination directory (default: directory of "path" parameter)

options:
  -h, --help            show this help message and exit
  -v, --video           Consider "path" to be a video and extract the audio
  -m, --markdown        Generate a full human-readable markdown transcript with highest fidelity
  -o, --optimized       Generate optimized transcript (processed and structured version)
  -V, --verbose         Enable verbose debug logging (same as --log-level DEBUG)
  --custom-instructions CUSTOM_INSTRUCTIONS
                        Append additional instructions to the built-in LLM prompt.
  --prompt-file PROMPT_FILE
                        Read additional LLM instructions from a UTF-8 text file.
  --log-level LEVEL     Set log level. Env fallback: VOICEBRIEF_LOG_LEVEL.
  -g, --gui             Launch the GTK interface (requires the optional `gui` extra)

```

When dealing with audio files larger than 20Mb, the audio file will be "split" into different files, stored in the sub-directoty "chunks" of the _destination_ path. For each audio file a transcript text will be saved (stored with the prefix "transcript"). 

### Output Options

Voicebrief provides flexible output options:

- **Raw transcripts** (always generated): Original transcriptions from OpenAI Whisper, saved with prefix "transcription_"
- **Optimized transcript** (`-o, --optimized`): AI-processed and structured version with improved organization and paragraph formatting, saved with prefix "optimized_"
- **Markdown transcript** (`-m, --markdown`): Full human-readable markdown document with highest fidelity to original content, formatted with proper headings and structure, saved as "full_md_*.md"

You can use `-m` and `-o` together to generate both versions, or neither to get only raw transcripts.

**Examples:**
```bash
# Generate only raw transcripts
voicebrief audio.mp3

# Generate raw transcripts + optimized version
voicebrief audio.mp3 -o

# Generate raw transcripts + markdown version
voicebrief audio.mp3 -m

# Generate all versions (raw + optimized + markdown)
voicebrief audio.mp3 -o -m

# Process video with markdown output
voicebrief video.mp4 -v -m
```

To use the GUI, install the optional dependencies with `uv sync --extra gui` (Linux GNOME and macOS are supported). The GTK window provides file pickers and toggles for all CLI parameters.

### Custom LLM Instructions

You can append your own instructions to the built-in post-processing prompt used for optimized and markdown transcript generation.

```bash
# Inline extra instructions
voicebrief audio.mp3 -o --custom-instructions "Preserve speaker names and add a short action-items section."

# Load extra instructions from a file
voicebrief audio.mp3 -m --prompt-file my_prompt.txt
```

The GUI provides the same capability through the `Custom LLM instructions` text box.

### Logging

- Set a log level via flag:
  - `voicebrief --log-level DEBUG <path>`
  - or shorthand: `voicebrief -V <path>`
- Or via environment variable:
  - `VOICEBRIEF_LOG_LEVEL=DEBUG voicebrief <path>`
- Logs include steps for video->audio extraction, ffmpeg chunking, transcription calls, and summary writing.


## Development
[Activate the Python virtual environment](https://github.com/astral-sh/uv#usage) with

```bash
uv venv
source .venv/bin/activate
```

## LEFT TO(BE)DO(NE)

### Prompt engineering (COULD HAVE)

The summary should have certain guarantees related with the key-points and perhaps some meta-data: key participants, tone of conversation etc. 

## System Dependencies

### Why FFmpeg?

'Voicebrief' utilizes the `moviepy` library for extensive video editing operations. `moviepy` itself relies on `FFmpeg`, a powerful multimedia framework capable of handling a vast array of video and audio formats. This dependency is crucial as `FFmpeg` performs the encoding and decoding of media, allowing 'voicebrief' to manipulate video and audio data effectively.

### Verifying FFmpeg Installation

Before using 'voicebrief', ensure that `FFmpeg` is installed and accessible from your system's command line interface (CLI). Here's how you can verify the installation of `FFmpeg` on different operating systems:

#### Windows

1. Open the Command Prompt.
2. Type `ffmpeg -version` and press Enter.
3. If `FFmpeg` is installed, you will see the version information.
4. If you get an error saying 'ffmpeg' is not recognized, it is not installed.

#### Linux

1. Open a Terminal window.
2. Type `ffmpeg -version` and press Enter.
3. If `FFmpeg` is installed, you will see the version information.
4. If it's not installed, you might see a command suggestion for installation or an error message.

#### macOS

1. Open the Terminal app.
2. Type `ffmpeg -version` and press Enter.
3. If `FFmpeg` is installed, the version information will be displayed.
4. If it's not installed, you'll receive an error message indicating it's not found.

### Installing FFmpeg

If `FFmpeg` is not installed, follow the instructions below for your operating system:

#### Windows

1. Download the `FFmpeg` build from https://ffmpeg.org/download.html#build-windows.
2. Extract the downloaded ZIP file.
3. Add the `bin` folder within the extracted folder to your system's Environment Variables in the Path section.
4. Verify the installation by following the verification steps above.

#### Linux (Ubuntu/Debian)

1. Update your package list: `sudo apt-get update`.
2. Install `FFmpeg` by running: `sudo apt-get install ffmpeg`.
3. Verify the installation using the steps provided in the verification section.

#### macOS

1. Install Homebrew, if it's not already installed, with: `/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"`.
2. Install required system dependencies:
   ```bash
   brew install pkg-config cairo ffmpeg
   ```
   - `pkg-config` and `cairo` are required for building pycairo (GTK dependency)
   - `ffmpeg` is required by moviepy/pydub
3. Verify the FFmpeg installation using the steps provided in the verification section.

**Note:** On Python 3.13+, the stdlib `audioop` was removed. Voicebrief declares the `audioop-lts` backport automatically for 3.13, so a normal `uv sync` installs it; no extra steps needed.

Ensure that `FFmpeg` is correctly installed and configured before proceeding with the usage of 'voicebrief'.


## Contributing & Principles of Participation

Pull requests are welcome. For major changes, please open an issue first
to discuss what you would like to change.

Please make sure to update tests as appropriate.

Everyone is invited and welcome to contribute: open issues, propose pull requests, share ideas, or help improve documentation.  
Participation is open to all, regardless of background or viewpoint.  

This project follows the [FOSS Pluralism Manifesto](./FOSS_PLURALISM_MANIFESTO.md),  
which affirms respect for people, freedom to critique ideas, and space for diverse perspectives.  

## Copyright and license

Copyright © 2024,2026 Iwan van der Kleijn

Licensed under the MIT License 
[MIT](https://choosealicense.com/licenses/mit/)
