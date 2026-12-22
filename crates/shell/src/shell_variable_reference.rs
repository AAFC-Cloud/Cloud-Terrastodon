use crate::shell_selector::ShellSelector;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;

/// A workspace variable and its chain of field, index and method selectors.
pub(crate) struct ShellVariableReference<'a> {
    pub name: &'a str,
    pub selectors: Vec<ShellSelector<'a>>,
}

impl<'a> ShellVariableReference<'a> {
    pub fn assignment(source: &'a str) -> Option<(&'a str, &'a str)> {
        let (target, value) = source.split_once('=')?;
        let name = target.trim().strip_prefix('$')?;
        Self::is_name(name).then(|| (name, value.trim()))
    }

    pub fn parse(source: &'a str) -> Result<Option<Self>> {
        Self::parse_with_root(source, Self::is_name)
    }

    /// Row bindings occupy a separate namespace from workspace variables.
    pub(crate) fn parse_row_call(source: &'a str) -> Result<Option<Self>> {
        if !source.contains('(')
            || source.contains(char::is_whitespace)
            || source.contains(crate::shell_row_operator::ShellRowOperator::DELIMITERS)
        {
            return Ok(None);
        }
        Self::parse_with_root(source, |name| name == "_" || name.parse::<usize>().is_ok())
    }

    fn parse_with_root(source: &'a str, accepts: fn(&str) -> bool) -> Result<Option<Self>> {
        let Some(source) = source.strip_prefix('$') else {
            return Ok(None);
        };
        let (name, mut rest) = Self::take_name(source);
        if !accepts(name) {
            return Ok(None);
        }
        let mut selectors = Vec::new();
        while !rest.is_empty() {
            let (selector, tail) = if let Some(field) = rest.strip_prefix('.') {
                let (field, tail) = Self::take_name(field);
                ensure!(!field.is_empty(), "expected a field after '.' in ${source}");
                if let Some(tail) = tail.strip_prefix("()") {
                    ensure!(Self::is_name(field), "expected a method name in ${source}");
                    (ShellSelector::Call(field), tail)
                } else {
                    ensure!(
                        !tail.starts_with('('),
                        "registered methods take no arguments in ${source}"
                    );
                    (ShellSelector::Field(field), tail)
                }
            } else if let Some(index) = rest.strip_prefix('[') {
                let (index, tail) = index
                    .split_once(']')
                    .ok_or_else(|| eyre!("expected a closing ']' in ${source}"))?;
                ensure!(
                    !index.is_empty()
                        && index.bytes().all(|byte| byte.is_ascii_digit())
                        && index.parse::<usize>().is_ok(),
                    "expected a list index inside brackets in ${source}"
                );
                (ShellSelector::Field(index), tail)
            } else {
                bail!("unexpected variable selector {rest:?} in ${source}");
            };
            selectors.push(selector);
            rest = tail;
        }
        Ok(Some(Self { name, selectors }))
    }

    fn take_name(source: &str) -> (&str, &str) {
        source.split_at(
            source
                .find(|character: char| !Self::is_name_character(character))
                .unwrap_or(source.len()),
        )
    }

    pub(crate) fn is_name(name: &str) -> bool {
        name != "_"
            && name.starts_with(|character: char| character.is_alphabetic() || character == '_')
            && name.chars().all(Self::is_name_character)
    }

    fn is_name_character(character: char) -> bool {
        character.is_alphanumeric() || matches!(character, '-' | '_')
    }
}
