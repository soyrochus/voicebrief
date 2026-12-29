use anyhow::{Context, Result, ensure};
use reqwest::{
    blocking::{Client, Response, multipart},
    header::{AUTHORIZATION, HeaderMap, HeaderValue},
    redirect::Policy,
};
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;

use crate::{Config, Level, Progress, TranscriptFormat, media::Media};

#[cfg(test)]
mod validation;

pub(crate) const OPTIMIZE: &str = "Please verify, optionally correct and organize the following text into
a coherent and well-structured format with clear, distinct paragraphs. Each paragraph should have a logical
flow and connection to the next, maintaining consistency and clarity throughout the text. Paragraphs should
be delimited with an empty line.";

pub(crate) const MARKDOWN: &str = "You are a professional transcription formatter. Convert the provided
transcript into a well-formatted, human-readable markdown document with the highest possible fidelity
to the original content.

Guidelines:
- Preserve ALL content - do not summarize or omit anything
- Format as proper markdown with appropriate headings, lists, and emphasis
- Organize content into logical sections with clear headings
- Use proper markdown syntax for better readability
- Correct obvious transcription errors while maintaining meaning
- Add appropriate paragraph breaks for readability
- Ensure smooth reading flow while staying faithful to the source";

const SUMMARY: &str =
    "You must create a summary of the provided text. Be concise and to the point.";

fn instructions(base: &str, custom: Option<&str>) -> String {
    match custom.map(str::trim).filter(|s| !s.is_empty()) {
        Some(extra) => format!("{base}\n\nAdditional user instructions:\n{extra}"),
        None => base.into(),
    }
}

#[derive(Deserialize)]
struct Speech {
    text: String,
}
#[derive(Deserialize)]
struct Chat {
    choices: Vec<Choice>,
}
#[derive(Deserialize)]
struct Choice {
    finish_reason: Option<String>,
    message: Message,
}
#[derive(Deserialize)]
struct Message {
    content: Option<String>,
}

impl Chat {
    fn complete_text(self) -> Result<String> {
        let choice = self
            .choices
            .into_iter()
            .next()
            .context("Empty provider response")?;
        let content = choice.message.content.unwrap_or_default();
        ensure!(
            choice.finish_reason.as_deref() == Some("stop") && !content.trim().is_empty(),
            "Text formatting returned an incomplete or empty response"
        );
        Ok(content)
    }
}

pub(crate) struct Provider {
    client: Client,
    base: String,
    model: String,
}

fn checked(response: Response) -> Result<Response> {
    let status = response.status();
    // Providers can echo parts of the input in error responses. Report only
    // status and a diagnosis, never the body, request headers or endpoint.
    ensure!(status.is_success(), "Provider returned HTTP {status}");
    Ok(response)
}

impl Provider {
    pub(crate) fn new(config: &Config) -> Result<Self> {
        let base = config.endpoint()?.as_str().trim_end_matches('/').to_owned();
        let mut headers = HeaderMap::new();
        let mut token = HeaderValue::from_str(&format!("Bearer {}", config.api_key))
            .context("Invalid API key format")?;
        token.set_sensitive(true);
        headers.insert(AUTHORIZATION, token);
        let client = Client::builder()
            .default_headers(headers)
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(600))
            .connect_timeout(Duration::from_secs(20))
            .build()
            .context("Cannot initialize HTTP client")?;
        Ok(Self {
            client,
            base,
            model: config.model.clone(),
        })
    }

    pub(crate) fn transcribe(&self, media: &Media, progress: &Progress<'_>) -> Result<String> {
        // Keep one bounded snapshot. Validation and local read errors must
        // never trigger the provider fallback.
        let bytes = bytes::Bytes::from(media.upload_bytes()?);
        let filename = media
            .path
            .file_name()
            .context("Missing audio filename")?
            .to_string_lossy();
        let attempt = |model: &str| -> Result<String> {
            let file = multipart::Part::reader_with_length(
                std::io::Cursor::new(bytes.clone()),
                bytes.len() as u64,
            )
            .file_name(filename.to_string())
            .mime_str("application/octet-stream")?;
            let form = multipart::Form::new()
                .text("model", model.to_owned())
                .part("file", file);
            let response = self
                .client
                .post(format!("{}/audio/transcriptions", self.base))
                .multipart(form)
                .send()
                .map_err(|e| e.without_url())
                .context("Speech request failed")?;
            let speech = checked(response)?
                .json::<Speech>()
                .map_err(|_| anyhow::anyhow!("Malformed transcription response"))?;
            Ok(speech.text)
        };
        match attempt("whisper-1") {
            Ok(text) => Ok(text),
            Err(err) => {
                progress(
                    Level::Warning,
                    &format!("whisper-1 failed ({err}). Retrying with gpt-4o-mini-transcribe."),
                );
                attempt("gpt-4o-mini-transcribe").context("Fallback transcription failed")
            }
        }
    }

    fn chat_body(&self, system: &str, text: &str) -> serde_json::Value {
        json!({"model":self.model,"messages":[
            {"role":"system","content":system},{"role":"user","content":text}
        ]})
    }

    fn chat(&self, system: &str, text: &str) -> Result<String> {
        let body = self.chat_body(system, text);
        let response = self
            .client
            .post(format!("{}/chat/completions", self.base))
            .json(&body)
            .send()
            .map_err(|e| e.without_url())
            .context("Text request failed")?;
        let chat = checked(response)?
            .json::<Chat>()
            .map_err(|_| anyhow::anyhow!("Malformed formatting response"))?;
        chat.complete_text()
    }

    pub(crate) fn format(
        &self,
        batches: &[String],
        format: TranscriptFormat,
        custom: Option<&str>,
        progress: &Progress<'_>,
    ) -> Result<String> {
        let (prompt, separator, name) = match format {
            TranscriptFormat::Markdown => (MARKDOWN, "\n\n---\n\n", "Markdown"),
            TranscriptFormat::Optimized => (OPTIMIZE, "\n\n", "optimized"),
        };
        let system = instructions(prompt, custom);
        let mut replies = Vec::with_capacity(batches.len());
        for (i, batch) in batches.iter().enumerate() {
            progress(
                Level::Info,
                &format!("Formatting {name} batch {} of {}", i + 1, batches.len()),
            );
            replies.push(self.chat(&system, batch)?);
        }
        Ok(replies.join(separator))
    }
}

/// Standalone summary helper. The regular transcription pipeline never calls it.
pub fn summarize_text(config: &Config, text: &str, custom: Option<&str>) -> Result<String> {
    Provider::new(config)?.chat(&instructions(SUMMARY, custom), text)
}
