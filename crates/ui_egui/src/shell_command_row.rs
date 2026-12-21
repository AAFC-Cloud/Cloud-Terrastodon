use facet::Facet;

/// A discoverable command and its aliases, searchable without rendering help.
#[derive(Facet)]
pub(crate) struct ShellCommandRow {
    pub family: String,
    pub command: String,
    pub description: String,
}

impl ShellCommandRow {
    pub fn new(command: String, description: String) -> Self {
        let path = command.split(" / ").next().unwrap_or(&command);
        let family = path
            .split_once(' ')
            .map_or("Shell", |(family, _)| family)
            .to_owned();
        Self {
            family,
            command,
            description,
        }
    }

    pub fn path(&self) -> &str {
        self.command.split(" / ").next().unwrap_or(&self.command)
    }
}
