use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;

/// A workspace variable and any fields or list indices selected from it.
pub(crate) struct ShellVariableReference<'a> {
    pub name: &'a str,
    pub selectors: Vec<&'a str>,
}

impl<'a> ShellVariableReference<'a> {
    pub fn assignment(source: &'a str) -> Option<(&'a str, &'a str)> {
        let (target, value) = source.split_once('=')?;
        let name = target.trim().strip_prefix('$')?;
        Self::is_name(name).then(|| (name, value.trim()))
    }

    pub fn parse(source: &'a str) -> Result<Option<Self>> {
        let Some(source) = source.strip_prefix('$') else {
            return Ok(None);
        };
        let (name, mut rest) = Self::take_name(source);
        if !Self::is_name(name) {
            return Ok(None);
        }
        let mut selectors = Vec::new();
        while !rest.is_empty() {
            let (selector, tail) = if let Some(field) = rest.strip_prefix('.') {
                let (field, tail) = Self::take_name(field);
                ensure!(!field.is_empty(), "expected a field after '.' in ${source}");
                (field, tail)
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
                (index, tail)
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

    fn is_name(name: &str) -> bool {
        name != "_"
            && name.starts_with(|character: char| character.is_alphabetic() || character == '_')
            && name.chars().all(Self::is_name_character)
    }

    fn is_name_character(character: char) -> bool {
        character.is_alphanumeric() || matches!(character, '-' | '_')
    }
}
