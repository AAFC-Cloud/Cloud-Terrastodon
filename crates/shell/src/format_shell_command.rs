use eyre::Result;
use figue::ToArgs;

/// Render a typed CLI leaf as a copyable platform shell invocation.
pub fn format_shell_command(mut command: String, args: &impl ToArgs) -> Result<String> {
    for arg in args.to_args()? {
        let arg = arg.to_string_lossy();
        command.push(' ');
        if arg
            .chars()
            .all(|c| c.is_alphanumeric() || "/-_.".contains(c))
        {
            command.push_str(&arg);
        } else {
            // The display command is copied into PowerShell on Windows and a POSIX shell elsewhere.
            command.push('\'');
            #[cfg(windows)]
            for c in arg.chars() {
                // PowerShell treats curly single quotes as string delimiters too.
                if matches!(c, '\'' | '‘' | '’' | '‚' | '‛') {
                    command.push(c);
                }
                command.push(c);
            }
            #[cfg(not(windows))]
            command.push_str(&arg.replace('\'', "'\\''"));
            command.push('\'');
        }
    }
    Ok(command)
}
