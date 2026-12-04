use std::convert::Infallible;
use teamy_cancellation::CancellationScope;

/// Read text from an HTML fragment without loading embedded content.
///
/// Text retains its whitespace. Paragraphs, lists and explicit breaks separate
/// lines, and common named and numeric character references are decoded.
pub fn html_fragment_to_text(html: &str, scope: &CancellationScope) -> eyre::Result<String> {
    convert_html(html, false, || scope.bail_if_cancelled()).map_err(Into::into)
}

/// Produce a compact local preview of an HTML fragment, including list markers.
pub fn html_preview_text(html: &str) -> String {
    match convert_html::<Infallible>(html, true, || Ok(())) {
        Ok(text) => text,
        Err(never) => match never {},
    }
}

fn convert_html<E>(
    mut html: &str,
    preview: bool,
    checkpoint: impl Fn() -> Result<(), E>,
) -> Result<String, E> {
    let mut output = String::with_capacity(html.len());
    let mut preformatted = false;
    while let Some(offset) = html.find('<') {
        checkpoint()?;
        append_text(
            &mut output,
            &html[..offset],
            !preview || preformatted,
            &checkpoint,
        )?;
        html = &html[offset + 1..];
        if let Some(comment) = html.strip_prefix("!--") {
            html = comment
                .split_once("-->")
                .map_or("", |(_, remaining)| remaining);
            continue;
        }
        let tag = html.strip_prefix('/').unwrap_or(html);
        let name_end = tag
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(tag.len());
        let Some(end) = tag
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
            .then(|| tag_end(html))
            .flatten()
        else {
            output.push('<');
            continue;
        };
        let name = tag[..name_end].to_ascii_lowercase();
        let closing = html.starts_with('/');
        html = &html[end + 1..];
        match name.as_str() {
            "script" | "style" if !closing => {
                let end_tag = format!("</{name}");
                html = html
                    .as_bytes()
                    .windows(end_tag.len())
                    .position(|bytes| bytes.eq_ignore_ascii_case(end_tag.as_bytes()))
                    .map_or("", |offset| &html[offset..]);
            }
            "br" | "div" | "p" | "ul" | "ol" | "table" | "tr" | "blockquote" | "hr" | "h1"
            | "h2" | "h3" | "h4" | "h5" | "h6" => line_break(&mut output),
            "pre" => {
                line_break(&mut output);
                preformatted = !closing;
            }
            "li" => {
                line_break(&mut output);
                if preview && !closing {
                    output.push_str("• ");
                }
            }
            "td" | "th" if closing && !output.ends_with(char::is_whitespace) => output.push(' '),
            _ => {}
        }
    }
    append_text(&mut output, html, !preview || preformatted, &checkpoint)?;
    if preview {
        output.truncate(output.trim_end().len());
    }
    Ok(output)
}

fn tag_end(html: &str) -> Option<usize> {
    let mut quote = None;
    for (offset, c) in html.char_indices() {
        match quote {
            Some(delimiter) if c == delimiter => quote = None,
            None if c == '\'' || c == '"' => quote = Some(c),
            None if c == '>' => return Some(offset),
            _ => {}
        }
    }
    None
}

fn line_break(output: &mut String) {
    output.truncate(output.trim_end_matches(' ').len());
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
}

fn append_text<E>(
    output: &mut String,
    mut text: &str,
    preserve_whitespace: bool,
    checkpoint: &impl Fn() -> Result<(), E>,
) -> Result<(), E> {
    let mut until_checkpoint = 0;
    while let Some(c) = text.chars().next() {
        if until_checkpoint == 0 {
            checkpoint()?;
            until_checkpoint = 1024;
        }
        until_checkpoint -= 1;
        text = &text[c.len_utf8()..];
        let c = if c == '&'
            && let Some(end) = text.find(['&', ';'])
            && text.as_bytes()[end] == b';'
            && let Some(decoded) = decode_entity(&text[..end])
        {
            text = &text[end + 1..];
            decoded
        } else {
            c
        };
        if preserve_whitespace || !c.is_whitespace() {
            output.push(c);
        } else if !output.is_empty() && !output.ends_with(char::is_whitespace) {
            output.push(' ');
        }
    }
    Ok(())
}

fn decode_entity(entity: &str) -> Option<char> {
    Some(match entity {
        "amp" => '&',
        "apos" => '\'',
        "gt" => '>',
        "lt" => '<',
        "nbsp" => ' ',
        "quot" => '"',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        entity => {
            let number = entity.strip_prefix('#')?;
            let codepoint = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(codepoint)?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn html_preview_preserves_text_structure_without_loading_embedded_content() {
        let html = "<div>First &amp; <b>second</b></div>\n<ul><li>One<br>Two</li>\
            <li><a href='https://example.test/?x=>'>Read</a> &#x2603;</li></ul>\
            <script>do_not_render()</script><img src='https://example.test/icon.png'>\
            <pre>x\n  y</pre>";
        assert_eq!(
            html_preview_text(html),
            "First & second\n• One\nTwo\n• Read ☃\nx\n  y"
        );
    }

    #[test]
    fn plain_text_preserves_line_breaks_and_strips_markup() -> eyre::Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let html = "<div><span>first&#64;example.test<br></span>\
                <div> <b>second@example.test</b><br> </div>\
                <ul><li>third@example.test</li></ul><!-- ignore me -->\
                <style>ignore me</style><script>ignore_me()</script></div>";
            assert_eq!(
                html_fragment_to_text(html, &scope)?
                    .lines()
                    .map(str::trim)
                    .collect::<Vec<_>>(),
                [
                    "first@example.test",
                    "second@example.test",
                    "third@example.test"
                ]
            );
            let plain = "first@example.test\r\n\r\n  second@example.test \n";
            assert_eq!(html_fragment_to_text(plain, &scope)?, plain);
            Ok(())
        })
    }
}
