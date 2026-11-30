use crate::shell_token::ShellToken;
use eyre::Result;
use eyre::bail;
use std::iter::Peekable;
use std::str::Chars;

/// Read arguments and pipeline separators without interpreting the commands.
pub(crate) struct ShellTokenStream<'a> {
    characters: Peekable<Chars<'a>>,
}

impl<'a> ShellTokenStream<'a> {
    pub(crate) fn new(input: &'a str) -> Self {
        Self {
            characters: input.chars().peekable(),
        }
    }

    fn read_quoted(&mut self, delimiter: char, literal: &mut String) -> Result<()> {
        while let Some(character) = self.characters.next() {
            if character == delimiter {
                return Ok(());
            }
            if delimiter == '"' && character == '\\' {
                literal.push(
                    self.characters
                        .next_if(|c| matches!(c, '"' | '\\'))
                        .unwrap_or(character),
                );
            } else {
                literal.push(character);
            }
        }
        bail!("the shell command has an unclosed quote");
    }
}

impl Iterator for ShellTokenStream<'_> {
    type Item = Result<ShellToken>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.characters.next_if(|c| c.is_whitespace()).is_some() {}
        if self.characters.next_if_eq(&'|').is_some() {
            return Some(Ok(ShellToken::Pipe));
        }
        self.characters.peek()?;

        let mut literal = String::new();
        while let Some(character) = self.characters.next_if(|c| !c.is_whitespace() && *c != '|') {
            if matches!(character, '\'' | '"') {
                if let Err(error) = self.read_quoted(character, &mut literal) {
                    return Some(Err(error));
                }
            } else {
                literal.push(character);
            }
        }
        Some(Ok(ShellToken::Literal(literal)))
    }
}
