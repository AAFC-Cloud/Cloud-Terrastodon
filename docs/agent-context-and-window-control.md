# Agent context and window control

Work in progress on feature/ctmp. Keep a human-readable transcript and saved typed tool outputs separate from the model's working context. The Freehand paper (2612.02442v1, §3 and appendix B) motivates giving the model control over context between requests. Its results do not establish the best strategy for every local model.

## Status

- [x] Apply the chat profile during review and expose transitive effects in the permit editor. Explicit denials, stale snapshots, interactive operations and result disclosure stay independent. The existing permit snapshot checks the command and its children at dispatch. A permanent rule is a separate decision.
- [x] Add explicit working context operations. Preserve the local transcript and complete tool exchanges. Protect system instructions, user requests and final answers.
- [x] Add user-selected source root, bounded Rust source reads, local Vox listener, CLI dispatch, navigation, screenshot requests and chat export.
- [ ] Rerun focused tests after the window changes, then run the standard build. Validate against a new window with an isolated local profile. No live service calls are needed.

The first combined run passed 61 focused tests after correcting the Azure identity fixture and the catalogue's missing variable unset entry. This included grant expiry, mixed effects and explicit context removal. Later changes include the failed-preparation label, stronger identity assertions, repository access, async dispatch, the Vox listener and capture code. A separate shell-only test build pulled in a different set of features and was stopped before drive D filled up. Resume with the combined packages.

## Chat controls

In Permissions, **Read-only + Workspace Core** permits built-in reads and approved workspace operations. Choose **Command defaults** and **Permit reads for 15 minutes** for a temporary grant. It is local to this chat. Review still checks the time at each stage. A grant authorizes execution. Sharing the output has its own token ceiling and approval gate.

Model context shows the Ollama payload, including the results shared with the model. The conversation shows the local record. A successful account lookup says nothing about whether an earlier project query worked. Preparation failures are labelled for the model and no successful lookup implicitly removes them.

- `tool-result context-list` lists IDs and short previews. `tool-result context-show 3` reads the text of one exchange.
- `tool-result context-add "Found the required identity"` inserts a working note. `tool-result context-remove 3` removes a complete exchange or note. Both operations are writes subject to approval. Edits apply between a completed tool batch and the next request. Current calls cannot edit their own replies.
- `tool-result list` and `tool-result show 0` use a separate index for saved local results. Inspect smaller projections when a result exceeds the sharing budget.

## Desktop commands

Run from the same local application profile as the GUI. Use `--pid` when multiple windows are open. The listener issues a per-process token stored under the profile's temporary directory. Only use a private profile directory. Treat processes with access to that directory as trusted.

```powershell
ct agent repo set .
ct agent repo show
ct agent repo read crates/shell/src/agent_cli.rs --line 1 --count 30
ct agent window list
ct agent window navigate home
ct agent window navigate notebooks --current
ct agent window move --x 80 --y 60
ct agent window capture window.png
ct agent window capture detail.png --region 0,0,320,180
ct agent window chats
ct agent window history <chat-id> --copy
ct agent window history <chat-id> --context
```

Navigation opens a fresh tab by default. An agent can request a page in its own window. Choosing a checkout, accessing other chats, moving the window and capturing it are user actions. Source reads accept relative Rust files under `crates/` with up to 300 lines per request. Capture uses the rendered client area in physical pixels. The calling CLI creates the PNG and refuses to overwrite an existing file.

## Resume verification

```powershell
cargo test --locked --offline --message-format short -p cloud_terrastodon_ui_egui -p cloud_terrastodon_ollama -p cloud_terrastodon_shell --lib -- agent_chat_ui_tests:: agent_chat_tool_logs:: notebook_cell_logs:: chat_resource_breadcrumbs an_invalid_projection_returns_field_names_before_pipeline_approval ollama_conversation::tests:: mods_page_ portal_workspace:: agent_tool_result_budget:: chat_profile_checks agent_window:: agent_repo:: ollama_context:: agent_shell_command::tests:: window_capture:: cli_proposals_and_reviews prompt_commands_use shell_rule_test_checks
cargo build --locked --offline
```

After building, check that navigation preserves the original tab, the crop matches the requested rectangle, and the clipboard receives a test transcript. Use an empty local test profile and synthetic chat data.
