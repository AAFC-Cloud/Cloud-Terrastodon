use crate::AgentShellCommand;
use crate::PortalTabUiPatch;
use crate::SemanticAction;
use crate::WindowAction;
use crate::agent_window::request;
use crate::window_tab_grant::WindowTabGrant;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AgentWindowTabArgs {
    #[facet(figue::subcommand)]
    pub command: AgentWindowTabCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentWindowTabCommand {
    List(crate::AgentWindowTabListArgs),
    Show(crate::AgentWindowTabShowArgs),
    Patch(crate::AgentWindowTabPatchArgs),
    Scroll(crate::AgentWindowTabScrollArgs),
    Invoke(crate::AgentWindowTabInvokeArgs),
}
impl AgentWindowTabArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentWindowTabCommand::List(a) => AgentShellCommand::for_args(a),
            AgentWindowTabCommand::Show(a) => AgentShellCommand::for_args(a),
            AgentWindowTabCommand::Patch(a) => AgentShellCommand::for_args(a),
            AgentWindowTabCommand::Scroll(a) => AgentShellCommand::for_args(a),
            AgentWindowTabCommand::Invoke(a) => AgentShellCommand::for_args(a),
        }
    }
    pub(crate) async fn invoke(
        self,
        origin: ExecutionOrigin,
        caller: Option<&CallerPrincipal>,
    ) -> Result<String> {
        let (pid, action) = match self.command {
            AgentWindowTabCommand::List(a) => (a.pid, WindowAction::TabList),
            AgentWindowTabCommand::Show(a) => (a.pid, WindowAction::TabShow { tab_id: a.tab }),
            AgentWindowTabCommand::Patch(a) => (
                a.pid,
                WindowAction::TabPatch {
                    tab_id: a.tab,
                    patch_json: a.patch,
                },
            ),
            AgentWindowTabCommand::Scroll(a) => {
                ensure!(
                    a.fraction.is_some() != a.offset_y.is_some(),
                    "choose --fraction or --offset-y"
                );
                (
                    a.pid,
                    WindowAction::TabPatch {
                        tab_id: a.tab,
                        patch_json: facet_json::to_string(&PortalTabUiPatch {
                            scroll_fraction_y: a.fraction,
                            scroll_offset_y: a.offset_y,
                            ..Default::default()
                        })?,
                    },
                )
            }
            AgentWindowTabCommand::Invoke(a) => (
                a.pid,
                WindowAction::TabInvoke {
                    tab_id: a.tab,
                    action_json: facet_json::to_string(&SemanticAction {
                        generation: a.generation,
                        revision: a.revision,
                        node_id: a.node,
                        kind: a.kind.parse()?,
                        value: a.value,
                    })?,
                },
            ),
        };
        let pid = if origin == ExecutionOrigin::Agent {
            ensure!(pid.is_none(), "agents can only control their own window");
            Some(std::process::id())
        } else {
            pid
        };
        if let Some(caller) = caller.filter(|c| !c.is_human()) {
            ensure!(origin == ExecutionOrigin::Agent, "caller origin mismatch");
            let grant = WindowTabGrant::issue(caller, action)?;
            return request(pid, grant.request(), None).await;
        }
        request(pid, action, None).await
    }
}
cloud_terrastodon_registry::register_thing!(AgentWindowTabArgs);
cloud_terrastodon_registry::register_thing!(AgentWindowTabCommand);
