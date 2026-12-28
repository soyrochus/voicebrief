#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
Voicebrief - Converts video / audio conversations to text and subsequently
provides a summary into a manageable report.
@copyright: Copyright © 2024 Iwan van der Kleijn
@license: MIT
"""

# from moviepy.editor import AudioFileClip
from typing import Iterator, List
from openai import OpenAI, OpenAIError
from pathlib import Path
from dotenv import load_dotenv
import tiktoken
import os

from voicebrief.data import Transcript
import logging
import re


_TEXT_BATCH_TOKENS = 4000


def _compose_system_prompt(base_prompt: str, custom_instructions: str | None = None) -> str:
    """Append optional user instructions to the built-in system prompt."""
    instructions = (custom_instructions or "").strip()
    if not instructions:
        return base_prompt
    return (
        f"{base_prompt.rstrip()}\n\n"
        "Additional user instructions:\n"
        f"{instructions}"
    )


def _get_client() -> OpenAI:
    """Create an OpenAI client on demand.

    Avoids importing credentials during module import so `--help` works cleanly.
    """
    # Load from .env if present
    load_dotenv()
    api_key = os.environ.get("OPENAI_API_KEY")
    if not api_key:
        raise RuntimeError(
            "OPENAI_API_KEY not set. Set it in environment or .env file."
        )
    try:
        logging.getLogger("voicebrief.gptapi").debug("Initializing OpenAI client")
        return OpenAI(api_key=api_key)
    except OpenAIError as e:
        raise RuntimeError(f"Failed to initialize OpenAI client: {e}")


def _get_model() -> str:
    """Get the OpenAI model to use from environment variable.
    
    Reads from OPENAI_MODEL environment variable with fallback to gpt-6-luna.
    """
    load_dotenv()
    model = os.environ.get("OPENAI_MODEL", "gpt-6-luna")
    return model


def _get_encoding(model: str):
    """Get the tiktoken encoding for a model with fallback.
    
    If the model is not recognized by tiktoken, falls back to cl100k_base
    as an approximate local payload budget, not the provider's exact tokenizer.
    """
    log = logging.getLogger("voicebrief.gptapi")
    try:
        return tiktoken.encoding_for_model(model)
    except KeyError:
        log.warning(
            "Model '%s' not recognized by tiktoken. Using cl100k_base for approximate local token counts.", model
        )
        return tiktoken.get_encoding("cl100k_base")


def _token_count(text: str, encoding) -> int:
    # Treat literal strings resembling special tokens as ordinary transcript text.
    return len(encoding.encode(text, disallowed_special=()))


def _split_oversized_text(text: str, encoding, limit: int) -> Iterator[str]:
    """Yield measured, Unicode-safe pieces, preferring paragraph/word boundaries."""
    remainder = text.strip()
    while remainder:
        if _token_count(remainder, encoding) <= limit:
            yield remainder
            return

        # Search Unicode character offsets rather than slicing token bytes: a
        # token boundary can occur inside the UTF-8 bytes of a single character.
        # Token counts need not be monotonic, so always retain a measured fit.
        low, high, fit = 1, len(remainder), 0
        while low <= high:
            middle = (low + high) // 2
            if _token_count(remainder[:middle], encoding) <= limit:
                fit = middle
                low = middle + 1
            else:
                high = middle - 1
        if not fit:
            raise ValueError("Transcript character exceeds the text batch token limit")

        # Prefer a complete paragraph or word if reasonably near the limit.
        # Re-measure the exact prefix after choosing a natural boundary.
        cut = fit
        lower = fit // 2
        paragraph_cut = remainder.rfind("\n\n", lower, fit)
        if paragraph_cut > lower and _token_count(remainder[:paragraph_cut].rstrip(), encoding) <= limit:
            cut = paragraph_cut
        else:
            boundaries = list(re.finditer(r"\s+", remainder[lower:fit]))
            if boundaries:
                word_cut = lower + boundaries[-1].start()
                if word_cut > lower and _token_count(remainder[:word_cut].rstrip(), encoding) <= limit:
                    cut = word_cut
        piece = remainder[:cut].rstrip()
        # The unmodified, measured prefix remains a safe fallback.
        if not piece or _token_count(piece, encoding) > limit:
            cut = fit
            piece = remainder[:cut]
        if not piece.strip() or _token_count(piece, encoding) > limit:
            raise ValueError("Unable to split transcript into a nonempty bounded batch")
        yield piece
        remainder = remainder[cut:].lstrip()


def _iter_text_batches(
    transcripts: List[Transcript], encoding, limit: int = _TEXT_BATCH_TOKENS
) -> Iterator[str]:
    """Pack ordered transcripts into nonempty payloads bounded by the local encoder."""
    if limit <= 0:
        raise ValueError("Text batch token limit must be positive")
    batch = ""
    for transcript in transcripts:
        text = transcript.text.strip()
        if not text:
            continue
        for piece in _split_oversized_text(text, encoding, limit):
            candidate = f"{batch}\n\n{piece}" if batch else piece
            if _token_count(candidate, encoding) <= limit:
                batch = candidate
            else:
                if batch:
                    yield batch
                batch = piece
    if batch:
        yield batch


def _format_text_batches(
    transcripts: List[Transcript], base_prompt: str, custom_instructions: str | None
) -> List[str]:
    if not transcripts:
        raise ValueError("At least one transcript is required")
    if not any(t.text.strip() for t in transcripts):
        return []

    model = _get_model()
    encoding = _get_encoding(model)
    client = _get_client()
    system_prompt = _compose_system_prompt(base_prompt, custom_instructions)
    responses = []
    log = logging.getLogger("voicebrief.gptapi")
    for batch in _iter_text_batches(transcripts, encoding):
        log.debug("Formatting text batch (local tokens=%d)", _token_count(batch, encoding))
        response = client.chat.completions.create(
            model=model,
            messages=[
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": batch},
            ],
        )
        choice = response.choices[0]
        if choice.finish_reason != "stop" or not (choice.message.content or "").strip():
            raise RuntimeError("Text formatting returned an incomplete or empty response")
        responses.append(choice.message.content)
    return responses


def speech_to_text(audio_path):
    """Transcribe an audio file using OpenAI.

    Uses a binary file handle (not Path) to avoid request parsing errors.
    Tries Whisper first, then falls back to GPT-4o Mini Transcribe.
    """
    client = _get_client()
    audio_path = Path(audio_path)
    if not audio_path.exists() or audio_path.stat().st_size == 0:
        raise FileNotFoundError(f"Audio file not found or empty: {audio_path}")

    log = logging.getLogger("voicebrief.gptapi")
    size = audio_path.stat().st_size
    log.debug("Preparing transcription upload: %s (size=%d bytes)", audio_path, size)
    with audio_path.open("rb") as f:
        try:
            response = client.audio.transcriptions.create(
                model="whisper-1", file=f
            )
            log.debug("Transcribed with model=whisper-1")
        except Exception as e:
            # Retry with newer model if Whisper is unavailable/retired or on server error
            log.warning("Primary transcription failed (%s). Falling back to gpt-4o-mini-transcribe.", type(e).__name__)
            f.seek(0)
            response = client.audio.transcriptions.create(
                model="gpt-4o-mini-transcribe", file=f
            )
            log.debug("Transcribed with model=gpt-4o-mini-transcribe (fallback)")
    return response.text


def summarize_text(text, custom_instructions: str | None = None):
    client = _get_client()
    model = _get_model()
    response = client.chat.completions.create(
        model=model,
        messages=[
            {
                "role": "system",
                "content": _compose_system_prompt(
                    "You must create a summary of the provided text. "
                    "Be concise and to the point.",
                    custom_instructions,
                ),
            },
            {"role": "user", "content": text},
        ],
    )

    return response.choices[0].message.content


def transcribe_audio(audio_path: Path, destination_dir_path=None) -> Transcript:

    if destination_dir_path is None:
        destination_dir_path = audio_path.parent

    destination_path = Path(destination_dir_path) / ("transcription_" + audio_path.name)

    audio_path = Path(audio_path)

    text = speech_to_text(audio_path)
    transcription_path = destination_path.with_suffix(".txt")

    transcript = Transcript.to_file(text, transcription_path)
    print(f"Transcript written to: {transcript.text_path}")
    return transcript


def generate_markdown_transcript(
    transcripts: List[Transcript],
    destination_path: Path | None = None,
    custom_instructions: str | None = None,
) -> Transcript:
    """Generate a high-fidelity human-readable markdown transcript.
    
    Processes the transcript in chunks if necessary to ensure the best possible
    formatting and readability while preserving all content with maximum fidelity.
    """
    log = logging.getLogger("voicebrief.gptapi")
    base_prompt = """You are a professional transcription formatter. Convert the provided
transcript into a well-formatted, human-readable markdown document with the highest possible fidelity
to the original content.

Guidelines:
- Preserve ALL content - do not summarize or omit anything
- Format as proper markdown with appropriate headings, lists, and emphasis
- Organize content into logical sections with clear headings
- Use proper markdown syntax for better readability
- Correct obvious transcription errors while maintaining meaning
- Add appropriate paragraph breaks for readability
- Ensure smooth reading flow while staying faithful to the source"""
    
    responses = _format_text_batches(transcripts, base_prompt, custom_instructions)

    text = "\n\n---\n\n".join(responses)
    
    transcript_ = transcripts[0]
    if destination_path is None:
        destination_path = transcript_.text_path.parent / (
            "full_md_" + transcript_.text_path.stem + ".md"
        )
    else:
        destination_path = Path(destination_path) / (
            "full_md_" + transcript_.text_path.stem + ".md"
        )

    markdown_transcript = Transcript.to_file(text, destination_path)
    log.info("Markdown transcript written to: %s", markdown_transcript.text_path)
    return markdown_transcript


def optimize_transcriptions(
    transcripts: List[Transcript],
    destination_path: Path | None = None,
    custom_instructions: str | None = None,
) -> Transcript:
    """Optimize transcript text using bounded, ordered batches."""
    base_prompt = """Please verify, optionally correct and organize the following text into
a coherent and well-structured format with clear, distinct paragraphs. Each paragraph should have a logical
flow and connection to the next, maintaining consistency and clarity throughout the text. Paragraphs should
be delimited with an empty line."""
    responses = _format_text_batches(transcripts, base_prompt, custom_instructions)

    text = "\n\n".join(responses)

    transcript_ = transcripts[0]
    if destination_path is None:
        destination_path = transcript_.text_path.parent / (
            "optimized_" + transcript_.text_path.name
        )
    else:
        destination_path = Path(destination_path) / (
            "optimized_" + transcript_.text_path.name
        )

    optimized_transcript = Transcript.to_file(text, destination_path)
    return optimized_transcript
