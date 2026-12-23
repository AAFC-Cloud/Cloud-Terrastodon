use facet::Facet;

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CtmpControlMessage {
    Cancel {
        #[facet(default)]
        reason: Option<String>,
    },
    Pause,
    Resume,
    /// Schema-validated mid-flight command (rejects reserved names `cancel`/`pause`/`resume`).
    Command {
        name: String,
        arguments_json: String,
    },
}
cloud_terrastodon_registry::register_thing!(CtmpControlMessage);

use crate::Command;
use crate::ModDescriptor;
use crate::validate_ctmp_payload;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
impl CtmpControlMessage {
    pub fn validate(&self) -> Result<()> {
        if let Self::Command { name, .. } = self {
            ensure!(
                !["cancel", "pause", "resume"]
                    .iter()
                    .any(|r| name.eq_ignore_ascii_case(r)),
                "reserved control name {name}"
            );
        }
        Ok(())
    }
    pub fn validate_for(&self, descriptor: &ModDescriptor, command: &Command) -> Result<()> {
        self.validate()?;
        match self {
            Self::Pause | Self::Resume => ensure!(
                command.supports_pause,
                "stream pause/resume unsupported by this producer"
            ),
            Self::Command {
                name,
                arguments_json,
            } => {
                validate_ctmp_payload(
                    descriptor,
                    command
                        .controls
                        .get(name)
                        .ok_or_else(|| eyre!("undeclared control {name}"))?,
                    arguments_json,
                )?;
            }
            Self::Cancel { .. } => {}
        }
        Ok(())
    }
}
#[test]
fn reserved_controls() {
    assert_eq!(crate::PROTOCOL, 3);
    for name in ["cancel", "pause", "resume", "PaUsE", "CANCEL", "ReSumE"] {
        assert!(
            CtmpControlMessage::Command {
                name: name.into(),
                arguments_json: "{}".into()
            }
            .validate()
            .is_err()
        );
    }
}
