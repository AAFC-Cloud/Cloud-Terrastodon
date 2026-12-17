use cloud_terrastodon_ctmp::ModDescriptor;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

/// Verify a pinned Teamy Transcriber descriptor before using the voice notebook.
/// Other providers, including older microphone mods, need not implement this contract.
pub fn verify_transcriber_manifest(descriptor: &ModDescriptor) -> Result<()> {
    let root = descriptor
        .commands
        .iter()
        .find(|c| c.spellings().any(|s| s == "transcriber"))
        .ok_or_else(|| eyre!("missing transcriber root command"))?;
    for path in [
        "recording show",
        "recording start",
        "recording stop",
        "recording toggle",
        "document list",
        "document show",
        "utterances",
        "listen",
        "window list",
        "window show",
        "window focus",
        "window hide",
    ] {
        let command = path
            .split_whitespace()
            .try_fold(root, |parent, name| parent.child(name))
            .ok_or_else(|| eyre!("missing transcriber {path}"))?;
        ensure!(
            command.contract.is_some(),
            "transcriber {path} has no invocation contract"
        );
    }
    Ok(())
}
