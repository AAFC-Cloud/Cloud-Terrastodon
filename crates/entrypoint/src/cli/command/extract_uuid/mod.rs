use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::io::Read;
use std::io::Write;
use uuid::Uuid;

/// Extract UUIDs from text input
#[derive(Facet, Debug, Clone)]
pub struct ExtractUuidArgs {
    /// Input string or '-' to read from stdin
    #[facet(figue::positional)]
    pub input: String,
}

impl ExtractUuidArgs {
    pub async fn invoke(self, _cancellation: &CancellationScope) -> Result<()> {
        // read input
        let data = if self.input == "-" {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            s
        } else {
            self.input
        };

        let results = extract_uuids(&data);

        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        for uuid in results {
            writeln!(out, "{}", uuid)?;
        }

        Ok(())
    }
}

impl Operation for ExtractUuidArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Uuid>;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            eyre::ensure!(
                self.input != "-",
                "reading from stdin is not supported for non-interactive operation invocation"
            );
            Ok(extract_uuid_values(&self.input))
        })
    }
}

cloud_terrastodon_registry::register_thing!(ExtractUuidArgs);

cloud_terrastodon_registry::register_operation!(
    ExtractUuidArgs,
    cli {
        ask_by_default: true,
    },
);

/// Return unique UUIDs found in `data` in order of first appearance
pub fn extract_uuids(data: &str) -> Vec<String> {
    extract_uuid_values(data)
        .into_iter()
        .map(|uuid| uuid.to_string())
        .collect()
}

fn extract_uuid_values(data: &str) -> Vec<Uuid> {
    let bytes = data.as_bytes();
    let mut seen = std::collections::HashSet::new();
    let mut results = Vec::new();

    // Try both hyphenated (36) and non-hyphenated (32) forms
    for start in 0..bytes.len() {
        for &len in &[36usize, 32usize] {
            if start + len > bytes.len() {
                continue;
            }
            let slice = &bytes[start..start + len];
            // skip slices that contain nul or control characters
            if slice.iter().any(|b| *b == 0 || (*b as char).is_control()) {
                continue;
            }
            if let Ok(s) = std::str::from_utf8(slice)
                && let Ok(u) = Uuid::parse_str(s)
                && seen.insert(u)
            {
                results.push(u);
            }
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::extract_uuids;

    #[test]
    fn find_hyphenated_and_non_hyphenated() {
        let input = "Some text 550e8400-e29b-41d4-a716-446655440000 and 550e8400e29b41d4a716446655440001 somewhere";
        let found = extract_uuids(input);
        assert_eq!(found.len(), 2);
        assert!(found[0].starts_with("550e8400-e29b-41d4-a716-446655440000"));
        assert!(found[1].starts_with("550e8400-e29b-41d4-a716-446655440001"));
    }

    #[test]
    fn deduplicates_preserving_order() {
        let input = "x 550e8400-e29b-41d4-a716-446655440000 y 550e8400-e29b-41d4-a716-446655440000";
        let found = extract_uuids(input);
        assert_eq!(found.len(), 1);
    }
}
