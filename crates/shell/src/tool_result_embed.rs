/// Numeric local references in assistant text. No expansion occurs in model history.
pub fn tool_result_embeds(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.split("[[tool-result:#").skip(1).filter_map(|tail| {
        let (n, _) = tail.split_once("]]")?;
        n.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| n.parse().ok())
            .flatten()
    })
}
