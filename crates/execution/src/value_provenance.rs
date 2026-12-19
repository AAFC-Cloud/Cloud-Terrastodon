use crate::DisclosurePolicy;
use crate::FieldProvenancePath;
use crate::ProvenanceSource;
use facet::Facet;
use std::collections::BTreeMap;

/// Source lineage and disclosure restrictions for a value and its sparse field paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ValueProvenance {
    #[facet(default)]
    pub sources: Vec<ProvenanceSource>,
    #[facet(default)]
    pub disclosure: DisclosurePolicy,
    #[facet(default)]
    pub predicate_tainted: bool,
    #[facet(default)]
    pub fields: BTreeMap<FieldProvenancePath, Self>,
    /// Non-owning dependencies of a projection, including nested operands.
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub resources: Vec<crate::ResourceDescriptor>,
}

impl ValueProvenance {
    pub const fn new() -> Self {
        Self {
            sources: Vec::new(),
            disclosure: DisclosurePolicy::ModelVisible,
            predicate_tainted: false,
            fields: BTreeMap::new(),
            resources: Vec::new(),
        }
    }

    pub fn effective_disclosure(&self, path: Option<&FieldProvenancePath>) -> DisclosurePolicy {
        path.map_or(self.disclosure, |p| self.disclosure_at(p.as_str()))
    }
    fn disclosure_at(&self, path: &str) -> DisclosurePolicy {
        let mut result = self.disclosure;
        for (i, _) in path.match_indices('.') {
            if let Some(parent) = self.fields.get(&path[..i]) {
                result = result.max(parent.disclosure_at(&path[i + 1..]));
            }
        }
        self.fields
            .get(path)
            .map_or(result, |f| result.max(f.disclosure))
    }

    /// Include the enclosing value and every nested field, even when a
    /// projection has moved the restriction below a public parent.
    pub fn lineage(&self) -> impl Iterator<Item = &Self> {
        let mut pending = vec![self];
        std::iter::from_fn(move || {
            let value = pending.pop()?;
            pending.extend(value.fields.values());
            Some(value)
        })
    }

    pub fn has_hidden_content(&self) -> bool {
        self.lineage()
            .any(|value| value.disclosure == DisclosurePolicy::Hidden)
    }

    pub fn join(&self, other: &Self) -> Self {
        let mut result = Self::new().with_disclosure(self.disclosure.max(other.disclosure));
        for source in self.sources.iter().chain(&other.sources) {
            result = result.with_source(source.clone());
        }
        result.predicate_tainted = self.predicate_tainted || other.predicate_tainted;
        for resource in self.resources.iter().chain(&other.resources) {
            if !result.resources.contains(resource) {
                result.resources.push(resource.clone());
            }
        }
        result.fields = self.fields.clone();
        for (path, value) in &other.fields {
            result
                .fields
                .entry(path.clone())
                .and_modify(|v| *v = v.join(value))
                .or_insert_with(|| value.clone());
        }
        result
    }

    #[must_use]
    pub fn with_source(mut self, source: ProvenanceSource) -> Self {
        if !self.sources.contains(&source) {
            self.sources.push(source);
        }
        self
    }

    #[must_use]
    pub fn with_disclosure(mut self, d: DisclosurePolicy) -> Self {
        self.disclosure = self.disclosure.max(d);
        self
    }

    #[must_use]
    pub fn mark_hidden(self) -> Self {
        self.with_disclosure(DisclosurePolicy::Hidden)
    }

    #[must_use]
    pub fn mark_predicate_tainted(mut self) -> Self {
        self.predicate_tainted = true;
        self
    }
    /// Only call after authorization of the disclosure and its lineage.
    pub fn declassified(self, authority: impl Into<String>) -> Self {
        let mut resources = Vec::new();
        for r in self.lineage().flat_map(|v| &v.resources) {
            if !resources.contains(r) {
                resources.push(r.clone());
            }
        }
        Self {
            resources,
            sources: self
                .lineage()
                .flat_map(|value| value.sources.iter().cloned())
                .collect(),
            predicate_tainted: self.lineage().any(|value| value.predicate_tainted),
            ..Self::new()
        }
        .with_source(ProvenanceSource::Declassified {
            authority: authority.into(),
        })
    }
}
#[test]
fn enclosing_policy_survives_join() -> eyre::Result<()> {
    for invalid in ["", ".a", "a.", "a..b"] {
        assert!(FieldProvenancePath::parse(invalid).is_err());
    }
    let mut parent = ValueProvenance::new();
    parent.fields.insert(
        FieldProvenancePath::parse("a.b")?,
        ValueProvenance::new()
            .mark_hidden()
            .mark_predicate_tainted()
            .with_source(ProvenanceSource::Declassified {
                authority: "first".into(),
            }),
    );
    let released = parent.clone().declassified("second");
    assert!(released.predicate_tainted);
    assert_eq!(released.sources.len(), 2);
    assert!(!released.has_hidden_content());
    let mut child = ValueProvenance::new().mark_predicate_tainted();
    let path = FieldProvenancePath::parse("a.b.c")?;
    child.fields.insert(path.clone(), ValueProvenance::new());
    let joined = parent.join(&child);
    assert!(joined.predicate_tainted);
    assert_eq!(
        joined.effective_disclosure(Some(&path)),
        DisclosurePolicy::Hidden
    );
    Ok(())
}

cloud_terrastodon_registry::register_thing!(ValueProvenance);
