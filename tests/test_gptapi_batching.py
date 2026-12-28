"""Offline regression tests for VoiceBrief's text formatting paths."""
import re
from types import SimpleNamespace

import pytest
import tiktoken

from voicebrief import gptapi
from voicebrief.data import Transcript

ENC = tiktoken.get_encoding("cl100k_base")
LIMIT = 4000
FORMATS = [gptapi.optimize_transcriptions, gptapi.generate_markdown_transcript]


def compact(text):
    return re.sub(r"\s+", "", text)


def run_formatter(monkeypatch, tmp_path, formatter, texts):
    calls = []

    def echo(**kwargs):
        calls.append(kwargs)
        return SimpleNamespace(
            choices=[SimpleNamespace(
                message=SimpleNamespace(content=kwargs["messages"][1]["content"]),
                finish_reason="stop",
            )]
        )

    monkeypatch.setattr(gptapi, "_get_client", lambda: SimpleNamespace(
        chat=SimpleNamespace(completions=SimpleNamespace(create=echo))
    ))
    monkeypatch.setattr(gptapi, "_get_model", lambda: "gpt-6-luna")
    monkeypatch.setattr(gptapi, "_get_encoding", lambda _: ENC)
    transcripts = [
        Transcript.to_file(text, tmp_path / f"raw-{i}.txt")
        for i, text in enumerate(texts)
    ]
    outcome = formatter(transcripts, tmp_path, "Preserve the record IDs.")
    payloads = [c["messages"][1]["content"] for c in calls]

    assert all(p.strip() and len(ENC.encode(p, disallowed_special=())) <= LIMIT for p in payloads)
    assert compact("".join(payloads)) == compact("".join(texts))
    assert all(c["model"] == "gpt-6-luna" for c in calls)
    assert all("Preserve the record IDs." in c["messages"][0]["content"] for c in calls)
    separator = "\n\n---\n\n" if formatter is gptapi.generate_markdown_transcript else "\n\n"
    assert outcome.text == separator.join(payloads)
    assert outcome.text_path.read_text() == outcome.text
    assert all(t.text_path.read_text() == s for t, s in zip(transcripts, texts))
    return payloads


@pytest.mark.parametrize("formatter", FORMATS)
@pytest.mark.parametrize("words", [3999, 4000, 4001, 9500])
def test_single_transcript_boundary(monkeypatch, tmp_path, formatter, words):
    text = (" word" * words).strip()
    assert len(ENC.encode(text)) == words
    calls = run_formatter(monkeypatch, tmp_path, formatter, [text])
    assert len(calls) == (words + LIMIT - 1) // LIMIT


@pytest.mark.parametrize("formatter", FORMATS)
def test_whole_chunks_and_separators(monkeypatch, tmp_path, formatter):
    texts = [" ".join(["first"] * 3999), "", " ", "second paragraph", " ".join(["third"] * 4500)]
    run_formatter(monkeypatch, tmp_path, formatter, texts)


@pytest.mark.parametrize("formatter", FORMATS)
def test_unicode_and_special_token_like_text(monkeypatch, tmp_path, formatter):
    text = ("R001 Élève: no se aprobó. 中文 🎉. <|endoftext|>\n\n" * 1400)
    run_formatter(monkeypatch, tmp_path, formatter, [text])


@pytest.mark.parametrize("formatter", FORMATS)
def test_oversized_unbroken_unicode(monkeypatch, tmp_path, formatter):
    run_formatter(monkeypatch, tmp_path, formatter, ["中🎉" * 1800])


@pytest.mark.parametrize("formatter", FORMATS)
def test_blank_input_no_request(monkeypatch, tmp_path, formatter):
    assert run_formatter(monkeypatch, tmp_path, formatter, ["  ", "\n\t"]) == []


@pytest.mark.parametrize("formatter", FORMATS)
def test_missing_transcripts_rejected_before_client(monkeypatch, tmp_path, formatter):
    def fail():
        pytest.fail("Client should not be created for missing transcripts")
    monkeypatch.setattr(gptapi, "_get_client", fail)
    with pytest.raises(ValueError, match="transcript"):
        formatter([], tmp_path)


def test_luna_default_and_explicit_override(monkeypatch):
    monkeypatch.setattr(gptapi, "load_dotenv", lambda: None)
    monkeypatch.delenv("OPENAI_MODEL", raising=False)
    assert gptapi._get_model() == "gpt-6-luna"
    monkeypatch.setenv("OPENAI_MODEL", "custom-model")
    assert gptapi._get_model() == "custom-model"


@pytest.mark.parametrize("formatter", FORMATS)
@pytest.mark.parametrize("finish_reason,content", [("length", "Partial"), ("stop", None), ("stop", " ")])
def test_incomplete_response_does_not_save_output(monkeypatch, tmp_path, formatter, finish_reason, content):
    result = SimpleNamespace(choices=[SimpleNamespace(
        message=SimpleNamespace(content=content), finish_reason=finish_reason,
    )])
    monkeypatch.setattr(gptapi, "_get_client", lambda: SimpleNamespace(
        chat=SimpleNamespace(completions=SimpleNamespace(create=lambda **_: result))
    ))
    monkeypatch.setattr(gptapi, "_get_model", lambda: "gpt-6-luna")
    monkeypatch.setattr(gptapi, "_get_encoding", lambda _: ENC)
    raw = Transcript.to_file("This is an original transcript.", tmp_path / "source.txt")
    with pytest.raises(RuntimeError, match="incomplete or empty"):
        formatter([raw], tmp_path)
    assert list(tmp_path.iterdir()) == [raw.text_path]
