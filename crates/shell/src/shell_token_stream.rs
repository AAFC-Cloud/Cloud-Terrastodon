use crate::shell_token::ShellToken;
use eyre::Result;
use eyre::bail;
use std::iter::Peekable;
use std::str::CharIndices;

/// Read arguments and pipeline separators without interpreting the commands.
pub(crate) struct ShellTokenStream<'a> {
    source: &'a str,
    characters: Peekable<CharIndices<'a>>,
}

impl<'a> ShellTokenStream<'a> {
    pub(crate) fn new(input: &'a str) -> Self {
        Self {
            source: input,
            characters: input.char_indices().peekable(),
        }
    }

    pub(crate) fn remainder(&mut self) -> &'a str {
        self.characters
            .peek()
            .map_or("", |&(index, _)| &self.source[index..])
    }

    /// Read source text up to the next pipeline or statement boundary without consuming it.
    pub(crate) fn take_stage_source(&mut self) -> Result<&'a str> {
        let tail = self.remainder();
        let end = Self::new(tail)
            .scan_until_top_level(&['|', ';'])?
            .map_or(tail.len(), |(index, _)| index);
        let boundary = self.source.len() - tail.len() + end;
        while self
            .characters
            .next_if(|&(index, _)| index < boundary)
            .is_some()
        {}
        Ok(&tail[..end])
    }

    pub(crate) fn quote_argument(argument: &str) -> String {
        if !argument.is_empty()
            && !argument.starts_with("@$")
            && !argument.starts_with(['{', '['])
            && !argument
                .contains(|c: char| c.is_whitespace() || matches!(c, '|' | ';' | '\'' | '"'))
        {
            return argument.to_owned();
        }
        let escaped = argument.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    }

    /// Split a record or expression outside quoted and nested values.
    pub(crate) fn split_top_level(input: &'a str, delimiters: &[char]) -> Result<Vec<&'a str>> {
        let mut stream = Self::new(input);
        let mut start = 0;
        let mut parts = Vec::new();
        while let Some((index, delimiter)) = stream.scan_until_top_level(delimiters)? {
            parts.push(&input[start..index]);
            start = index + delimiter.len_utf8();
        }
        parts.push(&input[start..]);
        Ok(parts)
    }

    /// A quoted ampersand, a single ampersand and nested expressions remain data.
    pub(crate) fn conjunctions(input: &'a str) -> Result<Vec<&'a str>> {
        let mut stream = Self::new(input);
        let mut start = 0;
        let mut parts = Vec::new();
        while let Some((index, _)) = stream.scan_until_top_level(&['&'])? {
            if stream.characters.next_if(|&(_, ch)| ch == '&').is_some() {
                parts.push(&input[start..index]);
                start = index + 2;
            }
        }
        parts.push(&input[start..]);
        Ok(parts)
    }

    fn scan_until_top_level(&mut self, delimiters: &[char]) -> Result<Option<(usize, char)>> {
        let mut closers = Vec::new();
        while let Some((index, character)) = self.characters.next() {
            if closers.is_empty() && delimiters.contains(&character) {
                return Ok(Some((index, character)));
            }
            match character {
                '\'' | '"' => self.read_quoted(character, |_| {})?,
                '{' => closers.push('}'),
                '[' => closers.push(']'),
                '(' => closers.push(')'),
                '}' | ']' | ')' if closers.pop() != Some(character) => {
                    bail!("unexpected delimiter {character:?} in shell expression");
                }
                _ => {}
            }
            if closers.len() > 32 {
                bail!("shell nesting limit exceeded");
            }
        }
        if let Some(expected) = closers.last() {
            bail!("unclosed delimiter in shell expression, expected {expected:?}");
        }
        Ok(None)
    }

    fn read_block(&mut self, start: usize) -> Result<ShellToken> {
        let Some((end, _)) = self.scan_until_top_level(&['}'])? else {
            bail!("the shell expression has an unclosed block");
        };
        Ok(ShellToken::Block(self.source[start..end].to_owned()))
    }

    fn read_array(&mut self, start: usize) -> Result<ShellToken> {
        let Some((end, _)) = self.scan_until_top_level(&[']'])? else {
            bail!("the shell expression has an unclosed array");
        };
        Ok(ShellToken::Array(self.source[start..=end].to_owned()))
    }

    fn read_quoted(&mut self, delimiter: char, mut push: impl FnMut(char)) -> Result<()> {
        while let Some((_, character)) = self.characters.next() {
            if character == delimiter {
                return Ok(());
            }
            if delimiter == '"' && character == '\\' {
                push(
                    self.characters
                        .next_if(|(_, c)| matches!(c, '"' | '\\'))
                        .map(|(_, c)| c)
                        .unwrap_or(character),
                );
            } else {
                push(character);
            }
        }
        bail!("the shell command has an unclosed quote");
    }
}

impl Iterator for ShellTokenStream<'_> {
    type Item = Result<ShellToken>;

    fn next(&mut self) -> Option<Self::Item> {
        while self
            .characters
            .next_if(|(_, c)| c.is_whitespace())
            .is_some()
        {}
        if self.characters.next_if(|(_, c)| *c == '|').is_some() {
            return Some(Ok(ShellToken::Pipe));
        }
        if self.characters.next_if(|(_, c)| *c == ';').is_some() {
            return Some(Ok(ShellToken::Semicolon));
        }
        if let Some((index, _)) = self.characters.next_if(|(_, c)| *c == '{') {
            return Some(self.read_block(index + 1));
        }
        if let Some((index, _)) = self.characters.next_if(|(_, c)| *c == '[') {
            return Some(self.read_array(index));
        }
        self.characters.peek()?;
        if self.remainder().starts_with("$(") {
            let start = self.characters.next()?.0;
            self.characters.next();
            return Some(match self.scan_until_top_level(&[')']) {
                Ok(Some((end, _))) => Ok(ShellToken::Literal(self.source[start..=end].to_owned())),
                Ok(None) => Err(eyre::eyre!("Unclosed path expression")),
                Err(e) => Err(e),
            });
        }
        let splat = self.remainder().starts_with("@$");

        let mut literal = String::new();
        while let Some((_, character)) = self
            .characters
            .next_if(|(_, c)| !c.is_whitespace() && !matches!(*c, '|' | ';'))
        {
            if matches!(character, '\'' | '"') {
                if let Err(error) = self.read_quoted(character, |c| literal.push(c)) {
                    return Some(Err(error));
                }
            } else {
                literal.push(character);
            }
        }
        Some(Ok(if splat {
            ShellToken::Splat(literal[1..].to_owned())
        } else {
            ShellToken::Literal(literal)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_inner_syntax_in_a_block_and_preserves_literal_braces() -> Result<()> {
        let expression = r#"map { echo "}|" | % { value = "子" } } | for-each 'echo --value={}'"#;
        let mut stream = ShellTokenStream::new(expression);
        assert!(
            matches!(stream.next().transpose()?, Some(ShellToken::Literal(name)) if name == "map")
        );
        assert!(
            matches!(stream.next().transpose()?, Some(ShellToken::Block(body)) if body == r#" echo "}|" | % { value = "子" } "#)
        );
        assert!(matches!(stream.next().transpose()?, Some(ShellToken::Pipe)));
        let tail = stream.collect::<Result<Vec<_>>>()?;
        assert!(
            matches!(tail.as_slice(), [ShellToken::Literal(name), ShellToken::Literal(argument)] if name == "for-each" && argument == "echo --value={}")
        );
        for argument in ["{}", "{ x }", "[1]", "--value={}"] {
            let quoted = ShellTokenStream::quote_argument(argument);
            let mut stream = ShellTokenStream::new(&quoted);
            assert!(
                matches!(stream.next().transpose()?, Some(ShellToken::Literal(value)) if value == argument)
            );
        }
        Ok(())
    }

    #[test]
    fn retains_raw_json_for_an_array_source() -> Result<()> {
        let mut stream = ShellTokenStream::new(r#"[1, [2], "x]|", {"x": 3}] | where { true }"#);
        assert!(
            matches!(stream.next().transpose()?, Some(ShellToken::Array(json)) if json == r#"[1, [2], "x]|", {"x": 3}]"#)
        );
        assert!(matches!(stream.next().transpose()?, Some(ShellToken::Pipe)));
        assert!(ShellTokenStream::new("[1, 2").next().transpose().is_err());
        Ok(())
    }

    #[test]
    fn splits_fields_only_across_top_level_delimiters() -> Result<()> {
        let fields = r#"key = "a,b=1", next = [1, {"nested": [3, 4]}], last = (1, 2)"#;
        let parts = ShellTokenStream::split_top_level(fields, &[','])?;
        assert_eq!(
            parts,
            [
                r#"key = "a,b=1""#,
                r#" next = [1, {"nested": [3, 4]}]"#,
                " last = (1, 2)"
            ]
        );
        assert_eq!(
            ShellTokenStream::split_top_level(parts[0], &['='])?,
            ["key ", r#" "a,b=1""#]
        );
        assert!(ShellTokenStream::split_top_level("name = [1, 2)", &[',']).is_err());
        Ok(())
    }
}
