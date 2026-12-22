use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;

/// Roles in a shell source listing. The renderer chooses the palette.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShellSyntax {
    Plain,
    Command,
    Keyword,
    Variable,
    Option,
    Literal,
    Operator,
    Delimiter,
}

impl ShellSyntax {
    /// Visit original spellings, including whitespace. Incomplete input in an
    /// editor must still round-trip so cursor positions and selection stay valid.
    pub fn visit(source: &str, emit: &mut impl FnMut(Self, &str)) {
        let mut tokens = ShellTokenStream::new(source);
        let mut command = true;
        loop {
            let tail = tokens.remainder();
            let rest = tail.trim_start();
            if tail.len() > rest.len() {
                emit(Self::Plain, &tail[..tail.len() - rest.len()]);
            }
            let Some(next) = tokens.next() else { return };
            let Ok(token) = next else {
                emit(Self::Plain, rest);
                return;
            };
            let raw = &rest[..rest.len() - tokens.remainder().len()];
            let role = match token {
                ShellToken::Block(_) => {
                    emit(Self::Delimiter, "{");
                    Self::visit(&raw[1..raw.len() - 1], emit);
                    emit(Self::Delimiter, "}");
                    command = false;
                    continue;
                }
                ShellToken::Pipe | ShellToken::Semicolon => Self::Delimiter,
                ShellToken::Array(_) => Self::Literal,
                ShellToken::Splat(_) => Self::Variable,
                ShellToken::Literal(_) if raw.starts_with(['\'', '"']) => Self::Literal,
                ShellToken::Literal(_) if raw.starts_with('$') => {
                    // Keep field names with the variable and give method names
                    // the same color as the command in a written-out pipeline.
                    let mut rest = raw;
                    while let Some((prefix, tail)) = rest.split_once("()")
                        && let Some((receiver, method)) = prefix.rsplit_once('.')
                        && !method.is_empty()
                    {
                        emit(Self::Variable, &prefix[..receiver.len() + 1]);
                        emit(Self::Command, method);
                        emit(Self::Delimiter, "()");
                        rest = tail;
                    }
                    if !rest.is_empty() {
                        emit(Self::Variable, rest);
                    }
                    command = false;
                    continue;
                }
                ShellToken::Literal(_) if raw.starts_with("--") => Self::Option,
                ShellToken::Literal(_) => match raw {
                    "if" | "else" | "permit" | "deny" | "require-review" => Self::Keyword,
                    "==" | "!=" | ">" | ">=" | "<" | "<=" | "not" | "&&" => Self::Operator,
                    "true" | "false" | "null" | "unset" | "pat" => Self::Literal,
                    _ if raw.contains("::") || raw.parse::<f64>().is_ok() => Self::Literal,
                    _ if command => Self::Command,
                    _ => Self::Plain,
                },
            };
            command = matches!(token, ShellToken::Pipe | ShellToken::Semicolon);
            emit(role, raw);
        }
    }
}

#[test]
fn syntax_preserves_nested_unicode_and_incomplete_edits() {
    let mut parts = Vec::new();
    let methods = "$request.effective_caller().chat_id()";
    ShellSyntax::visit(methods, &mut |role, text| {
        parts.push((role, text.to_owned()))
    });
    assert_eq!(
        parts
            .iter()
            .map(|(_, text)| text.as_str())
            .collect::<String>(),
        methods
    );
    assert_eq!(
        parts
            .iter()
            .filter_map(|(role, text)| (*role == ShellSyntax::Command).then_some(text.as_str()))
            .collect::<Vec<_>>(),
        ["effective_caller", "chat_id"]
    );
    for source in [
        r#" if { $request.origin | is ExecutionOrigin::Agent } {} else { deny --reason "λ; }" } "#,
        r#"if { $request.arguments.auth_source | is not pat } { deny --reason "λ"#,
    ] {
        let mut output = String::new();
        let mut variables = Vec::new();
        ShellSyntax::visit(source, &mut |kind, spelling| {
            output.push_str(spelling);
            if kind == ShellSyntax::Variable {
                variables.push(spelling.to_owned());
            }
        });
        assert_eq!(output, source);
        assert_eq!(variables.len(), 1);
    }
}
