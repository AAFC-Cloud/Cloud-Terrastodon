use eyre::Result;
use std::io::Read;
use teamy_cancellation::CancellationScope;

/// Check for cancellation between reads even when a drawing contains
/// just one enormous string. Larger documents span as many reads as needed.
pub(super) const READ_SIZE: usize = 64 * 1024;

pub(super) fn read_bytes(
    mut input: impl Read,
    scope: Option<&CancellationScope>,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    loop {
        if let Some(scope) = scope {
            scope.bail_if_cancelled()?;
        }
        let read = input
            .by_ref()
            .take(READ_SIZE as u64)
            .read_to_end(&mut bytes)?;
        if read < READ_SIZE {
            return Ok(bytes);
        }
    }
}

pub(super) fn read_text(input: impl Read, scope: Option<&CancellationScope>) -> Result<String> {
    Ok(String::from_utf8(read_bytes(input, scope)?)?)
}
