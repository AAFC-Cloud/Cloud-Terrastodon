use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use std::fmt;
use std::process::ExitStatus;
use std::process::Output;

/// Safe diagnostics from a failed Azure CLI credential subprocess.
///
/// Retains the process status, numeric error code, and admitted authentication
/// selection when available. See the
/// [Microsoft Entra error reference](https://learn.microsoft.com/en-us/entra/identity-platform/reference-error-codes).
#[derive(Debug)]
pub struct AzureCliCredentialError {
    pub status: ExitStatus,
    pub aadsts_code: Option<u64>,
    pub(crate) selection: Option<AzureBearerAuthenticationSelection>,
}

impl AzureCliCredentialError {
    const SIGN_IN_FREQUENCY: u64 = 70043;

    pub(crate) fn from_output(output: &Output) -> Self {
        Self {
            status: output.status,
            aadsts_code: Self::find_aadsts_code(&output.stderr)
                .or_else(|| Self::find_aadsts_code(&output.stdout)),
            selection: None,
        }
    }

    /// Whether the reported code identifies a failure that requires interactive sign-in.
    pub fn requires_reauthentication(&self) -> bool {
        self.aadsts_code == Some(Self::SIGN_IN_FREQUENCY)
    }

    fn find_aadsts_code(output: &[u8]) -> Option<u64> {
        output
            .split(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_')
            .find_map(|word| {
                let digits = word.strip_prefix(b"AADSTS")?;
                if !digits.iter().all(u8::is_ascii_digit) {
                    return None;
                }
                std::str::from_utf8(digits).ok()?.parse().ok()
            })
    }
}

impl fmt::Display for AzureCliCredentialError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "Azure CLI credential operation failed ({})",
            self.status
        )?;
        if let Some(code) = self.aadsts_code {
            write!(formatter, " with AADSTS{code}")?;
        }
        if self.requires_reauthentication() {
            formatter.write_str(
                ". The refresh token expired or became invalid due to Conditional Access sign-in frequency. ",
            )?;
            if let Some(selection) = self.selection {
                write!(
                    formatter,
                    "To sign in again for tenant {}, run `ct account login azure {} --source azure-cli --reauthenticate`.",
                    selection.tenant_id, selection.account_id,
                )
            } else {
                formatter.write_str(
                    "Sign in again for the selected account using Azure CLI authentication.",
                )
            }
        } else {
            formatter.write_str(". Credential output was suppressed.")
        }
    }
}

impl std::error::Error for AzureCliCredentialError {}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;

    fn failure_status() -> ExitStatus {
        #[cfg(unix)]
        return ExitStatus::from_raw(1 << 8);
        #[cfg(windows)]
        return ExitStatus::from_raw(1);
    }

    #[test]
    fn sign_in_frequency_reports_the_diagnosis_without_credential_output() {
        let output = Output {
            status: failure_status(),
            stdout: b"eySyntheticToken".to_vec(),
            stderr: b"SubError: token_expired V2Error: invalid_grant AADSTS70043: Trace ID: synthetic-trace-id".to_vec(),
        };
        let mut error = AzureCliCredentialError::from_output(&output);
        error.selection = Some(AzureBearerAuthenticationSelection {
            account_id: "11111111-1111-1111-1111-111111111111".parse().unwrap(),
            auth_source: AzureBearerAuthSource::AzureCli,
            tenant_id: "22222222-2222-2222-2222-222222222222".parse().unwrap(),
        });
        assert_eq!(error.status.code(), Some(1));
        assert_eq!(error.aadsts_code, Some(70043));
        assert!(error.requires_reauthentication());
        for diagnostic in [error.to_string(), format!("{error:?}")] {
            assert!(!diagnostic.contains("eySyntheticToken"));
            assert!(!diagnostic.contains("synthetic-trace-id"));
        }
        let message = error.to_string();
        assert!(message.contains("AADSTS70043"));
        assert!(message.contains("Conditional Access sign-in frequency"));
        assert!(message.contains("tenant 22222222-2222-2222-2222-222222222222"));
        assert!(message.contains(
            "ct account login azure 11111111-1111-1111-1111-111111111111 --source azure-cli --reauthenticate"
        ));
    }

    #[test]
    fn other_error_codes_are_reported_without_a_reauthentication_diagnosis() {
        let output = Output {
            status: failure_status(),
            stdout: b"{\"message\":\"AADSTS123456: synthetic error\"}".to_vec(),
            stderr: b"AADSTS70043suffix AADSTS-70043 prefix_AADSTS70043".to_vec(),
        };
        let error = AzureCliCredentialError::from_output(&output);
        assert_eq!(error.aadsts_code, Some(123456));
        assert!(!error.requires_reauthentication());
        assert!(error.to_string().contains("AADSTS123456"));
        assert!(!error.to_string().contains("Sign in again"));

        let error = AzureCliCredentialError::from_output(&Output {
            stdout: b"no error code available".to_vec(),
            ..output
        });
        assert_eq!(error.aadsts_code, None);
        assert!(!error.to_string().contains("Sign in again"));
    }
}
