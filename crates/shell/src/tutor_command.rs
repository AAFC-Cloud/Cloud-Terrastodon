use crate::AgentPromptShowArgs;
use crate::TutorTopic;
use cloud_terrastodon_app::CliOutput;
use facet::Facet;
#[derive(Facet)]
pub struct TutorCommand {
    /// Choose shell, pipes, core-commands, context-rewriting, files, search, capabilities, azure or notebooks.
    #[facet(figue::positional)]
    pub topic: TutorTopic,
}
impl TutorCommand {
    pub(crate) fn invoke(&self) -> CliOutput {
        let guide = match self.topic {
            TutorTopic::Shell => {
                "Run one CT expression without a ct prefix. Separate statements with ; and bind typed values with $name = command. Try scope push; $x = echo hello; $x | chars; scope pop"
            }
            TutorTopic::Pipes => {
                "Pass typed values with |. Try help list --short | find chat | limit 5. Inspect stored results with tool-result show 0 | shape before selecting fields."
            }
            TutorTopic::CoreCommands => {
                "Discover commands with help list --short and inspect one with help COMMAND. Use repo list for checkouts and get-path config for the application directory."
            }
            TutorTopic::ContextRewriting => {
                "Check agent chat context usage CHAT_ID. Use agent chat context create CHAT_ID, then edit, diff and commit with CHAT_ID DRAFT_ID. Commit replaces the entire working context. Preserve user instructions and paired tool calls and replies."
            }
            TutorTopic::Files => {
                r#"Configure the checkout with repo set PATH. Use absolute paths. List directories with files list $(repo show) (optional --extension EXT and --recursive).
Try scope push; $f = open $(path join $(repo show) "Cargo.toml"); $f | read --line 1 --count 20; scope pop
Use --mode create-new to create a file without overwriting an existing file, --mode append for write --text, or --mode write for write --text TEXT --truncate. Scope pop releases local handles.
Scope rules with permit --read-under DIR or permit --create-new-under DIR (optionally narrowed with --name-prefix PREFIX)."#
            }
            TutorTopic::Search => {
                r#"Filter incoming text with lines | find TERM. For records use where name == "example" | select name | limit 5. Use last 5 for the end."#
            }
            TutorTopic::Capabilities => {
                r#"Preview with safety preflight 'repo show'. Check both permission decisions with repo show | safety test. A location grants no access. Request only the needed open mode and release the handle with scope pop."#
            }
            TutorTopic::Azure => {
                "Start with account list. Specify --account and --tenant. For pipelines inspect help azure dev-ops build definition list and specify --org and --project."
            }
            TutorTopic::Notebooks => {
                "Use notebook list to identify the notebook and help notebook for cell commands. Only use cells shared with the agent. Keep temporary variables inside scope push and scope pop."
            }
        };
        AgentPromptShowArgs::output(guide.to_owned())
    }
}
cloud_terrastodon_registry::register_thing!(TutorCommand);
cloud_terrastodon_registry::register_agent_command!(TutorCommand, effects = []);
