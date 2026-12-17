use facet::Facet;
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]

pub struct UtteranceTimeline {
    pub records: Vec<UtteranceRecord>,
}
use super::UtteranceRecord;
use super::UtteranceTime;
use eyre::Result;
use eyre::ensure;
use jiff::Timestamp;
use std::time::Duration;
impl UtteranceTimeline {
    /// Inclusive cutoffs. Missing lower bounds sort first, with sequence as the tie breaker.
    pub fn query(
        &self,
        now: Timestamp,
        after: Option<Timestamp>,
        since: Option<Duration>,
        include_uncertain: bool,
    ) -> Result<Vec<&UtteranceRecord>> {
        ensure!(
            after.is_none() || since.is_none(),
            "choose either --since or --after"
        );
        let cutoff = match since {
            Some(d) => Some(now.checked_sub(d)?),
            None => after,
        };
        let bounds = |record: &UtteranceRecord| match record.time {
            UtteranceTime::Exact(t) => (Some(t), Some(t)),
            UtteranceTime::Bounded {
                not_before,
                not_after,
            } => (not_before, not_after),
        };
        let mut rows: Vec<_> = self
            .records
            .iter()
            .filter(|record| {
                cutoff.is_none_or(|t| {
                    let (lo, hi) = bounds(record);
                    if include_uncertain {
                        hi.is_none_or(|h| h >= t)
                    } else {
                        lo.is_some_and(|l| l >= t)
                    }
                })
            })
            .collect();
        rows.sort_by_key(|r| (bounds(r).0, r.sequence_index));
        Ok(rows)
    }
    /// One utterance per nonempty line. Headers and chimes use absolute RFC 3339 timestamps.
    pub fn from_markdown(markdown: &str, path: Option<String>) -> Result<Self> {
        let mut records: Vec<UtteranceRecord> = Vec::new();
        let mut lower = None;
        let mut start = 0;
        for line in markdown.lines().map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(anchor) = line
                .strip_prefix("# Document start: ")
                .or_else(|| line.strip_prefix("## Chime: "))
            {
                let upper = anchor.parse::<Timestamp>()?;
                ensure!(
                    lower.is_none_or(|t| t <= upper),
                    "out-of-order transcript anchor"
                );
                for record in &mut records[start..] {
                    record.time = UtteranceTime::Bounded {
                        not_before: lower,
                        not_after: Some(upper),
                    };
                }
                lower = Some(upper);
                start = records.len();
            } else if !line.starts_with('#') {
                records.push(UtteranceRecord {
                    sequence_index: records.len() as u64,
                    time: UtteranceTime::Bounded {
                        not_before: lower,
                        not_after: None,
                    },
                    text: line.trim_start_matches("- ").to_owned(),
                    document_path: path.clone(),
                });
            }
        }
        Ok(Self { records })
    }
}
#[test]
fn chime_cutoff() -> Result<()> {
    let mut timeline = UtteranceTimeline::from_markdown(
        "# Document start: 2026-01-01T14:00:00Z\na\nb\n## Chime: 2026-01-01T15:00:00Z\nc",
        None,
    )?;
    let cutoff = "2026-01-01T14:30:00Z".parse()?;
    timeline.records.push(UtteranceRecord {
        sequence_index: 3,
        text: "live".into(),
        document_path: None,
        time: UtteranceTime::Exact(cutoff),
    });
    timeline.records.reverse();
    for (after, since) in [
        (Some(cutoff), None),
        (None, Some(Duration::from_secs(1800))),
    ] {
        for uncertain in [false, true] {
            let rows = timeline.query("2026-01-01T15:00:00Z".parse()?, after, since, uncertain)?;
            assert_eq!(
                rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(),
                if uncertain {
                    vec!["a", "b", "live", "c"]
                } else {
                    vec!["live", "c"]
                }
            );
            if uncertain {
                assert_eq!(rows[0].time.to_string(), "~14:00–15:00 (chime-bounded)");
            }
        }
    }
    Ok(())
}
cloud_terrastodon_registry::register_thing!(UtteranceTimeline);
