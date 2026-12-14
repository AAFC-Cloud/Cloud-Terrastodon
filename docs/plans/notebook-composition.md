# From live voice to a conversation

Design proposal. The [live voice example](../../crates/ui_egui/assets/live-voice.notebook.json)
currently starts an independent request per utterance. Keep it as the simplest
example. Add the following examples as separate, editable copies once their
operations are available.

## Voice with memory

Try two turns. Say “Remember the word juniper” and then “Which word did I ask
you to remember?” The second request must include both the first question and
the assistant's answer. The current `map --stable` preserves delivery order but
can start the second request before the first reply exists.

1. Let `ollama run` accept a typed conversation and a user message. Keep its
   existing text input for single prompts. Reuse [OllamaMessage](../../crates/ollama_types/src/ollama_message.rs)
   and [OllamaConversation](../../crates/ollama/src/ollama_conversation.rs).
   Expose completed turns as Facet values. Keep pending turns and connection
   state inside the running operation. Encode JSON only at the API boundary.
2. Add a serial stream accumulator, often called `scan`. Each step reads one
   successful transcript and the last committed conversation, calls the model
   once, and emits a turn with its reply and new state. Playback consumes the
   reply. The transcript viewer consumes the messages. Use shared immutable
   prefixes or turn deltas so retaining N turns costs linear space.
3. Commit a turn only after the final assistant reply. On failure, show the
   error and retain the previous state. Keep the full transcript inspectable
   even when the model context window requires trimming whole turns. Rereading
   a saved output must never send a request. A fresh run starts fresh unless
   the author explicitly supplies a previous conversation.

## Voice with tools

Extract the execution logic behind [AgentChatToolHandler](../../crates/ui_egui/src/agent_chat/agent_chat_tool_handler.rs)
for use by both views. A notebook chooses which tool definitions to offer.
Every requested call keeps Agent origin, explicit identity checks, mod
permissions, argument constraints and the existing approval flow. Suspend
the turn during approval. Resume the same pending call once, preserving its
ID, result or denial. Record any side effects even if generation later fails.
Only send the final assistant text to speech.

Test with a local read-only operation, a denied operation and a cancelled
approval. Inspect the model-visible messages alongside the full local trace.
Reopening a cell or replaying its history must never repeat a tool call.

## Notebook-defined inputs and operations

Start with one typed constructor for a registered shape. A Facet form and a
script should validate against the same fields, required values and variants.
Try constructing the initial system message from both. Then add a registry
scoped to a notebook for named expressions with declared input and output
shapes. Check collisions and recursion before activation. Bind running jobs
to the definitions they started with. Keep privileges on each invoked operation.
An imported notebook can describe forms and expressions without running them.
Revisit runtime type declarations after testing which compositions really need them.

## Live playback controls

Keep `tts say` as a convenience. Separately expose synthesis as typed audio
chunks and playback as a job. A slider updates the player's current gain.
Pause and resume operate on that same player, and cancellation stops it.
Changing volume must never replay synthesis, repeat a prompt, or change the
system volume. Start with latest-value state for gain and explicit control
actions for pause and resume. Test by adjusting volume midway through a long
utterance, pausing and resuming in place, then cancelling while paused.
