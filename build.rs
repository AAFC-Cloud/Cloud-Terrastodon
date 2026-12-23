use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

fn main() -> Result<(), Box<dyn Error>> {
    // A library consumer owns its executable metadata and Windows resources.
    if std::env::var_os("CARGO_FEATURE_ENTRYPOINT").is_none() {
        return Ok(());
    }
    add_build_script_inputs();
    add_git_revision();
    add_build_timestamp()?;
    let target = std::env::var("TARGET")?;
    if target.contains("windows") {
        add_exe_resources()?;
        // Normal release links do not need the ~214 MiB PDB (`cargo install` only
        // installs the `.exe`). Skipping `/DEBUG` roughly halves `rust-lld` link time.
        // Keep `/DEBUG` for debug builds and Tracy profiling builds so symbols resolve.
        if target.contains("msvc")
            && std::env::var("PROFILE").as_deref() == Ok("release")
            && std::env::var_os("CARGO_FEATURE_TRACY").is_none()
        {
            println!("cargo:rustc-link-arg-bin=cloud_terrastodon=/DEBUG:NONE");
        }
    }
    Ok(())
}

/// Re-run the build script when normal binary inputs change so embedded build metadata stays fresh.
fn add_build_script_inputs() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=crates");
}

/// Embeds Windows resources (like application icon) into the executable.
fn add_exe_resources() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=resources");

    embed_resource::compile_for(
        "resources/app.rc",
        ["cloud_terrastodon"],
        embed_resource::NONE,
    )
    .manifest_required()?;
    Ok(())
}

/// In your code you can now access git revision using
/// ```rust
/// let git_rev = option_env!("GIT_REVISION").unwrap_or("unknown");
/// ```
fn add_git_revision() {
    add_git_revision_inputs();

    // Try to get a short git revision; on failure, set to "unknown".
    let rev =
        git_output(&["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=GIT_REVISION={rev}");
}

/// Re-run the build script when the current git revision changes.
fn add_git_revision_inputs() {
    if let Some(head_path) = git_output(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head_path}");
    }

    if let Some(head_ref) = git_output(&["symbolic-ref", "--quiet", "HEAD"])
        && let Some(head_ref_path) = git_output(&["rev-parse", "--git-path", &head_ref])
    {
        println!("cargo:rerun-if-changed={head_ref_path}");
    }
}

fn git_output(args: &[&str]) -> Option<String> {
    Command::new("git")
        .args(args)
        .output()
        .ok()
        .and_then(|o| o.status.success().then_some(o.stdout))
        .and_then(|v| String::from_utf8(v).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Capture build time as a UTC instant so the runtime can render it in the user's local timezone.
fn add_build_timestamp() -> Result<(), std::time::SystemTimeError> {
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();

    println!("cargo:rustc-env=BUILD_TIMESTAMP_UNIX={timestamp}");
    Ok(())
}
use std::error::Error;
