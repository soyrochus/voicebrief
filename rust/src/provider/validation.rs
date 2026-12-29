//! Saved synthetic examples from tests/manual_luna_validation.py at 6ae7c88.
//! No recordings, external tokenizer cache or Python installation required.
use super::*;
use crate::{
    DEFAULT_MODEL,
    batching::{encoding, text_batches},
};

const MEDIUM: &str = include_str!("../../tests/fixtures/medium.txt");
const LONG: &str = include_str!("../../tests/fixtures/long.txt");
const CUSTOM: &str = "Preserve all record IDs, amounts, dates, status, negations, and names. Keep the original languages; remove verbal fillers, not factual details. Do not summarize or add facts.";

fn verify_records(source: &str, response: &str) -> Result<()> {
    let source: Vec<_> = source.trim().split("\n\n").collect();
    let mut records = Vec::new();
    for record in source {
        let (tag, rest) = record.split_once(". Um, ").unwrap();
        let name = rest.split_once(" here.").unwrap().0;
        let id = tag[1..].parse::<usize>()?;
        let mut matches = response.match_indices(tag);
        let pos = matches.next().with_context(|| format!("Missing {tag}"))?.0;
        ensure!(matches.next().is_none(), "Duplicate {tag}");
        ensure!(
            records.last().is_none_or(|&(p, _, _)| pos > p),
            "Out-of-order {tag}"
        );
        records.push((pos, id, name));
    }
    for (i, &(pos, id, name)) in records.iter().enumerate() {
        let end = records.get(i + 1).map_or(response.len(), |r| r.0);
        let content = response[pos..end].to_lowercase().replace(',', "");
        ensure!(
            content.contains(&name.to_lowercase()),
            "Name missing in R{id:03}"
        );
        let mut numbers = content
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|s| s.parse::<usize>().ok());
        ensure!(
            numbers.clone().any(|n| n == 200 + id) && numbers.any(|n| n == 1700 + 7 * id),
            "Number missing in R{id:03}"
        );
        ensure!(
            [
                "not approve",
                "not yet approve",
                "not been authoriz",
                "no hemos aprobado",
                "no approval",
                "approval was not",
                "approval has not"
            ]
            .iter()
            .any(|s| content.contains(s)),
            "Negation missing in R{id:03}"
        );
    }
    Ok(())
}

#[test]
fn saved_luna_examples_match_reference_batches() -> Result<()> {
    let enc = encoding(DEFAULT_MODEL);
    let (a, b) = LONG
        .trim()
        .split_at(LONG.match_indices("\n\n").nth(14).unwrap().0);
    for (inputs, expected) in [
        (vec![MEDIUM], vec![1300]),
        (vec![LONG], vec![3862, 414]),
        (
            vec![a, b],
            vec![enc.count_ordinary(a), enc.count_ordinary(b.trim())],
        ),
    ] {
        let batches = text_batches(&inputs, DEFAULT_MODEL)?;
        let sizes: Vec<_> = batches.iter().map(|t| enc.count_ordinary(t)).collect();
        assert_eq!(sizes, expected);
        let original = inputs.concat();
        let echoed = batches.join("\n\n");
        assert_eq!(echoed, original.trim());
        verify_records(&original, &echoed)?;
    }
    Ok(())
}

#[test]
#[ignore = "paid synthetic text requests require explicit opt-in and a named environment file"]
fn live_luna() -> Result<()> {
    ensure!(
        std::env::var("VOICEBRIEF_LIVE_LUNA").as_deref() == Ok("yes")
            && std::env::var_os("VOICEBRIEF_ENV_FILE")
                .is_some_and(|p| std::path::Path::new(&p).is_file()),
        "Set VOICEBRIEF_LIVE_LUNA=yes and VOICEBRIEF_ENV_FILE to opt in"
    );
    let config = Config::load()?;
    ensure!(
        config.model == DEFAULT_MODEL && config.base_url == "https://api.openai.com/v1",
        "Unexpected model or endpoint"
    );
    let api = Provider::new(&config)?;
    let system = instructions(OPTIMIZE, Some(CUSTOM));
    let enc = encoding(DEFAULT_MODEL);
    let (mut count, mut consumed) = (0, 0u64);
    for source in [MEDIUM, LONG] {
        let mut replies = vec![];
        for batch in text_batches(&[source], DEFAULT_MODEL)? {
            let estimate = (enc.count_ordinary(&system) + enc.count_ordinary(&batch) + 32) as u64;
            let cap = 5000.min(estimate + 500);
            ensure!(
                estimate <= 4400 && count < 3 && consumed + estimate + cap <= 15_000,
                "Request allowance exceeded"
            );
            let mut payload = api.chat_body(&system, &batch);
            payload["max_completion_tokens"] = json!(cap);
            payload["reasoning_effort"] = json!("none");
            count += 1;
            let response = api
                .client
                .post(format!("{}/chat/completions", api.base))
                .timeout(Duration::from_secs(120))
                .json(&payload)
                .send()?;
            let reply: serde_json::Value = checked(response)?.json()?;
            consumed += reply["usage"]["total_tokens"]
                .as_u64()
                .context("Missing usage")?;
            eprintln!("Request {count}, cumulative tokens {consumed}");
            replies.push(
                serde_json::from_value::<Chat>(reply)
                    .map_err(|_| anyhow::anyhow!("Malformed reply"))?
                    .complete_text()?,
            );
        }
        verify_records(source, &replies.join("\n\n"))?;
        eprintln!("Verified {} records", source.trim().split("\n\n").count());
    }
    Ok(())
}
