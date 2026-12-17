use facet::Facet;
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum PlaybackProgress {
    Exact {
        char_offset: usize,
        #[facet(default)]
        word_index: Option<usize>,
    },
    Bounded {
        last_completed_sentence_offset: usize,
        #[facet(default)]
        estimated_char_offset: Option<usize>,
    },
    Unknown,
}
cloud_terrastodon_registry::register_thing!(PlaybackProgress);
