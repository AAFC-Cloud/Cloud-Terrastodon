use facet::Facet;

/// Text supplied to the demonstration echo tool.
#[derive(Debug, Facet)]
#[facet(deny_unknown_fields)]
pub(crate) struct OllamaEchoInput {
    pub text: String,
}

impl From<OllamaEchoInput> for String {
    fn from(input: OllamaEchoInput) -> Self {
        input.text
    }
}

cloud_terrastodon_registry::register_thing!(OllamaEchoInput);
cloud_terrastodon_registry::register_from!(OllamaEchoInput => String, associated = REGISTERED_ECHO);
