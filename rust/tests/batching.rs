use tiktoken_rs::{cl100k_base_singleton, o200k_base_singleton};
use voicebrief_rs::{
    DEFAULT_MODEL,
    batching::{TEXT_LIMIT, encoding, text_batches},
};

fn check(inputs: &[&str]) -> Vec<String> {
    let out = text_batches(inputs, DEFAULT_MODEL).unwrap();
    let enc = cl100k_base_singleton();
    assert!(
        out.iter()
            .all(|b| !b.trim().is_empty() && enc.count_ordinary(b) <= TEXT_LIMIT)
    );
    let compact = |s: String| s.split_whitespace().collect::<String>();
    assert_eq!(compact(inputs.concat()), compact(out.concat()));
    out
}

#[test]
fn token_budget_boundaries() {
    for words in [3999usize, 4000, 4001, 9500] {
        let text = " word".repeat(words);
        assert_eq!(cl100k_base_singleton().count_ordinary(text.trim()), words);
        assert_eq!(check(&[&text]).len(), words.div_ceil(TEXT_LIMIT));
    }
}

#[test]
fn unicode_and_special_looking_tokens_remain_literal() {
    let text = "R001 Élève: no se aprobó. 中文 🎉. <|endoftext|>\n\n".repeat(900);
    let out = check(&[&text]);
    assert!(out.len() > 1);
    assert!(out.iter().all(|s| s.ends_with("<|endoftext|>")));
    check(&[&"中🎉".repeat(1800)]);
}
#[test]
fn paragraph_boundaries_and_whole_chunks() {
    let first = " word".repeat(3000);
    let second = " text".repeat(2500);
    let s = format!("{first}\n\n{second}");
    assert_eq!(check(&[&s]), [first.trim(), second.trim()]);
    assert_eq!(check(&[" first ", "", "  ", "second"]), ["first\n\nsecond"]);
    check(&[
        &" first".repeat(3999),
        "",
        "second paragraph",
        &" third".repeat(4500),
    ]);
}
#[test]
fn no_payload_for_blanks_or_empty_list() {
    assert!(check(&[" ", "\n\t"]).is_empty());
    assert!(text_batches(&[], DEFAULT_MODEL).is_err());
}
#[test]
fn uses_known_model_or_cl100k_fallback() {
    assert!(std::ptr::eq(encoding("gpt-4o"), o200k_base_singleton()));
    assert!(std::ptr::eq(
        encoding("not-a-model"),
        cl100k_base_singleton()
    ));
}
