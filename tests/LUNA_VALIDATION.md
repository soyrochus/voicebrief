# GPT-6 Luna text model migration validation — 2026-12-28

Workstation: iwk-HX90; baseline 0db8024; existing Python virtual environment and
OpenAI SDK 1.97.0. No runtime, dependencies or credentials changed.

| Test | Result |
| --- | --- |
| Offline suite (both formatting paths and existing tests) | 33 passed |
| 949-word multilingual synthetic source | 12/12 record checks, order retained |
| Single 3,251-word synthetic transcript | 31/31 record checks, order retained |
| Oversized input mock, before repair | 0 and 4,276 local payload tokens |
| Same mock, after repair | 3,862 and 414 local payload tokens |
| Markdown & summary, short synthetic input | Both returned complete responses preserving checked facts |

The repaired optimizer's three live requests consumed 10,866 tokens.
Additional Markdown and summary requests used 347 tokens. Total for the entire
investigation (including previous runs): 22,332 tokens. Live calls explicitly
disabled retries and capped completion lengths. No source audio was submitted.

The checks establish selected facts and record order, not semantic equivalence for
all possible transcripts. The installed tokenizer does not yet know the Luna
model, so the 4,000-token input payload budget is measured using the existing
cl100k_base approximation, excluding prompt and protocol overhead. Raw speech
recognition migration is separate and not tested.

Reproduce offline with the chosen Python interpreter:

    PYTHONPATH=. python -B -m pytest -q -p no:cacheprovider

To reproduce the larger synthetic test, specify an existing environment file and
a new output directory. Without --live the script uses only a local echo mock:

    PYTHONPATH=. python -B tests/manual_luna_validation.py --out /tmp/voicebrief-luna-mock

For a paid run, explicitly add --live and --env-file PATH. The script refuses
unexpected model/endpoint selection and caps the number of completion requests.

Local, untracked test artifacts: test-results/luna-2026-12-28 and
test-results/luna-2026-12-28-repaired.
