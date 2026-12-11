use tracing::Metadata;

/// Parsed `--stop-after` matcher supporting tracing span names, event messages,
/// and `file:line` source locations (matching `teamy-cancellation`'s `StopAfterLayer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopedStopAfterSpec {
    event_name: Option<String>,
    location: Option<(String, u32)>,
}

impl ScopedStopAfterSpec {
    pub fn parse(raw: &str) -> Self {
        let normalized = Self::normalize_copied_value(raw);
        let location = Self::parse_location(&normalized).or_else(|| Self::parse_location(raw));
        let event_name = if location.is_some() {
            None
        } else {
            let name = Self::strip_tracy_fields(&normalized).trim();
            (!name.is_empty()).then(|| name.to_owned())
        };
        Self {
            event_name,
            location,
        }
    }

    pub fn matches(&self, metadata: &Metadata<'_>) -> bool {
        if self
            .event_name
            .as_deref()
            .is_some_and(|span_name| metadata.name() == span_name)
        {
            return true;
        }
        let Some((target_file, target_line)) = &self.location else {
            return false;
        };
        let Some(file) = metadata.file() else {
            return false;
        };
        if metadata.line() != Some(*target_line) {
            return false;
        }
        let metadata_file = Self::normalize_path(file);
        metadata_file.ends_with(target_file) || target_file.ends_with(&metadata_file)
    }

    pub fn matches_message(&self, message: &str) -> bool {
        self.event_name
            .as_deref()
            .is_some_and(|expected| message == expected)
    }

    fn normalize_copied_value(raw: &str) -> String {
        raw.trim()
            .trim_matches('`')
            .trim_matches('"')
            .trim_matches('\'')
            .trim()
            .to_owned()
    }

    fn strip_tracy_fields(raw: &str) -> &str {
        raw.split_once('{').map_or(raw, |(name, _)| name)
    }

    fn parse_location(raw: &str) -> Option<(String, u32)> {
        let cleaned = Self::normalize_copied_value(Self::strip_tracy_fields(raw));
        let (file, line) = cleaned.rsplit_once(':')?;
        let line = line.parse::<u32>().ok()?;
        let file = Self::normalize_path(file);
        (!file.is_empty()).then_some((file, line))
    }

    fn normalize_path(path: &str) -> String {
        path.replace('\\', "/").to_ascii_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::ScopedStopAfterSpec;

    #[test]
    fn parses_tracy_span_names_locations_and_messages() {
        let span = ScopedStopAfterSpec::parse("`execute_request{operation=list}`");
        assert_eq!(span.event_name.as_deref(), Some("execute_request"));
        assert!(span.location.is_none());

        let loc = ScopedStopAfterSpec::parse(r"crates\shell\src\info_command.rs:14");
        assert_eq!(
            loc.location,
            Some(("crates/shell/src/info_command.rs".to_owned(), 14))
        );
        assert!(loc.event_name.is_none());

        let msg = ScopedStopAfterSpec::parse("checkpoint reached");
        assert!(msg.matches_message("checkpoint reached"));
        assert!(!msg.matches_message("other"));
    }
}
