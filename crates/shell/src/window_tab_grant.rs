use crate::WindowAction;
use cloud_terrastodon_execution::CallerPrincipal;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::Mutex;
use uuid::Uuid;

/// A local agent can only target this process. Bind the admitted request and its
/// executor identity together so a peer cannot substitute an action or caller.
/// The ordinary window token alone never establishes human or chat identity.
type PendingTabs = HashMap<String, (CallerPrincipal, WindowAction)>;
static PENDING: LazyLock<Mutex<PendingTabs>> = LazyLock::new(Default::default);
pub(crate) struct WindowTabGrant(String);
impl WindowTabGrant {
    pub(crate) fn issue(caller: &CallerPrincipal, action: WindowAction) -> Result<Self> {
        ensure!(
            !caller.is_human()
                && matches!(
                    action,
                    WindowAction::TabList
                        | WindowAction::TabShow { .. }
                        | WindowAction::TabPatch { .. }
                        | WindowAction::TabInvoke { .. }
                ),
            "Only agent tab requests can be delegated"
        );
        let id = Uuid::new_v4().to_string();
        PENDING
            .lock()
            .map_err(|_| eyre!("Window grant store unavailable"))?
            .insert(id.clone(), (caller.clone(), action));
        Ok(Self(id))
    }
    pub(crate) fn request(&self) -> WindowAction {
        WindowAction::TabDelegated {
            ticket: self.0.clone(),
        }
    }
}
impl Drop for WindowTabGrant {
    fn drop(&mut self) {
        if let Ok(mut grants) = PENDING.lock() {
            grants.remove(&self.0);
        }
    }
}
pub fn take_window_tab_grant(ticket: &str) -> Result<(CallerPrincipal, WindowAction)> {
    PENDING
        .lock()
        .map_err(|_| eyre!("Window grant store unavailable"))?
        .remove(ticket)
        .ok_or_else(|| eyre!("Unknown or expired tab request"))
}
#[test]
fn bound_once() -> Result<()> {
    let agent = CallerPrincipal::AgentChat {
        chat_id: "test".into(),
    };
    let grant = WindowTabGrant::issue(&agent, WindowAction::TabList)?;
    assert_eq!(take_window_tab_grant(&grant.0)?.0, agent);
    assert!(take_window_tab_grant(&grant.0).is_err());
    assert!(WindowTabGrant::issue(&CallerPrincipal::Human, WindowAction::TabList).is_err());
    Ok(())
}
