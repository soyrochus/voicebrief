//! Text requests are budgeted in ordinary content tokens. Prompts are separate.
use anyhow::{Result, ensure};
use tiktoken_rs::{CoreBPE, bpe_for_model, cl100k_base_singleton};

pub const TEXT_LIMIT: usize = 4000;

pub fn encoding(model: &str) -> &'static CoreBPE {
    bpe_for_model(model).unwrap_or_else(|_| cl100k_base_singleton())
}

/// Split on measured Unicode prefixes. Token IDs cannot safely be sliced and
/// decoded independently because a token can end inside a UTF-8 character.
fn next_piece<'a>(s: &'a str, bpe: &CoreBPE) -> Result<(&'a str, &'a str)> {
    let fits = |t: &str| bpe.count_ordinary(t) <= TEXT_LIMIT;
    // Grow the search window only when necessary. Avoid repeatedly encoding
    // the whole remainder of a long recording for each successive request.
    let mut end = s.len().min(TEXT_LIMIT * 8);
    loop {
        end = s.floor_char_boundary(end);
        if !fits(&s[..end]) {
            break;
        }
        if end == s.len() {
            return Ok((s, ""));
        }
        end = (end * 2).min(s.len());
    }
    let offsets: Vec<_> = s[..end].char_indices().map(|(i, _)| i).collect();
    let (mut lo, mut hi) = (0, offsets.len());
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if fits(&s[..offsets[mid]]) {
            lo = mid
        } else {
            hi = mid
        }
    }
    ensure!(lo != 0, "A transcript character exceeds the text budget");
    let prefix = &s[..offsets[lo]];
    let lower = offsets[lo / 2];
    let tail = &prefix[lower..];
    let paragraph = tail.rfind("\n\n");
    let space = tail
        .rfind(char::is_whitespace)
        .map(|pos| tail[..pos].trim_end().len());
    for idx in [paragraph, space]
        .into_iter()
        .flatten()
        .filter(|idx| *idx > 0)
    {
        let cut = lower + idx;
        let piece = s[..cut].trim_end();
        if !piece.is_empty() && fits(piece) {
            return Ok((piece, s[cut..].trim_start()));
        }
    }
    let trimmed = prefix.trim_end();
    Ok((
        if fits(trimmed) { trimmed } else { prefix },
        s[prefix.len()..].trim_start(),
    ))
}

/// Combine ordered raw transcripts. Blank inputs require no formatting requests.
pub fn text_batches(texts: &[&str], model: &str) -> Result<Vec<String>> {
    ensure!(!texts.is_empty(), "At least one transcript is required");
    if texts.iter().all(|text| text.trim().is_empty()) {
        return Ok(Vec::new());
    }
    let bpe = encoding(model);
    let mut batches = Vec::new();
    let mut current = String::new();
    for raw in texts {
        let mut rest = raw.trim();
        while !rest.is_empty() {
            let (piece, remaining) = next_piece(rest, bpe)?;
            if !current.is_empty() {
                let before = current.len();
                current.push_str("\n\n");
                current.push_str(piece);
                if bpe.count_ordinary(&current) > TEXT_LIMIT {
                    current.truncate(before);
                    batches.push(std::mem::take(&mut current));
                    current.push_str(piece);
                }
            } else {
                current.push_str(piece);
            }
            rest = remaining;
        }
    }
    if !current.is_empty() {
        batches.push(current)
    }
    for batch in &batches {
        ensure!(
            !batch.trim().is_empty() && bpe.count_ordinary(batch) <= TEXT_LIMIT,
            "Invalid transcript batch"
        );
    }
    Ok(batches)
}
