use crate::ollama_prompt_history::OllamaPromptHistory;
use crate::read_ollama_image::MAX_IMAGES_PER_MESSAGE;
use crate::read_ollama_image::read_ollama_image;
use crate::terminal_text::terminal_text;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama::OllamaConversation;
use cloud_terrastodon_ollama::OllamaToolHandler;
use cloud_terrastodon_ollama_types::OllamaImage;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaToolName;
use cloud_terrastodon_user_input::InlineTerminal;
use cloud_terrastodon_user_input::TerminalCoordinator;
use cloud_terrastodon_user_input::TerminalGuard;
use cloud_terrastodon_user_input::apply_terminal_control;
use color_eyre::owo_colors::OwoColorize;
use color_eyre::owo_colors::Stream;
use crossterm::event;
use crossterm::event::Event;
use crossterm::event::KeyCode;
use crossterm::event::KeyEvent;
use crossterm::event::KeyEventKind;
use crossterm::event::KeyModifiers;
use eyre::OptionExt;
use eyre::Result;
use ratatui::layout::Constraint;
use ratatui::layout::Layout;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use ratatui::widgets::Wrap;
use ratatui_textarea::TextArea;
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::sync::watch;
use tokio::time::MissedTickBehavior;

const VIEWPORT_HEIGHT: u16 = 10;
const REDRAW_PERIOD: Duration = Duration::from_millis(33);
const REPLY_PREVIEW_BYTES: usize = 8192;

/// Owns the conversation and draft of an inline Ollama chat.
pub(crate) struct OllamaInteractiveChat<'tools> {
    conversation: OllamaConversation,
    tools: Option<&'tools dyn OllamaToolHandler>,
    draft: TextArea<'static>,
    history: OllamaPromptHistory,
    images: Vec<OllamaImage>,
}

impl<'tools> OllamaInteractiveChat<'tools> {
    pub(crate) fn new(
        conversation: OllamaConversation,
        images: Vec<OllamaImage>,
        tools: Option<&'tools dyn OllamaToolHandler>,
    ) -> Self {
        Self {
            conversation,
            tools,
            draft: TextArea::default(),
            history: OllamaPromptHistory::default(),
            images,
        }
    }

    pub(crate) async fn run(self, executor: &CloudTerrastodonExecutor) -> Result<()> {
        let coordinator = TerminalCoordinator::try_current()
            .ok_or_eyre("interactive Ollama chat requires an application terminal session")?;
        // The caller keeps this owner pollable through terminal restoration.
        // Individual replies have their own automatically cancellable child.
        executor
            .with_async_scope(async move |owner| self.run_with_terminal(&coordinator, &owner).await)
            .await
    }

    async fn run_with_terminal(
        mut self,
        coordinator: &TerminalCoordinator,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<()> {
        let mut guard = executor
            .cancellable_scope(async |_| coordinator.acquire().await)
            .await?;
        let backend = crossterm::terminal::size()
            .map_err(eyre::Report::from)
            .and_then(|(_, rows)| InlineTerminal::new(rows.clamp(1, VIEWPORT_HEIGHT)));
        let mut terminal = match backend {
            Ok(terminal) => terminal,
            Err(error) => {
                return match guard.release().await {
                    Ok(()) => Err(error),
                    Err(release_error) => Err(error.wrap_err(format!(
                        "Ollama terminal acquisition succeeded but release failed: {release_error:#}"
                    ))),
                };
            }
        };
        let result = self.run_prompt(&mut terminal, &mut guard, executor).await;
        let restored = terminal.close().inspect_err(|error| {
            coordinator.poison(format!("could not restore Ollama chat terminal: {error}"));
        });
        let released = guard.release().await;
        result.and(restored).and(released)
    }

    async fn run_prompt(
        &mut self,
        terminal: &mut InlineTerminal,
        guard: &mut TerminalGuard,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<()> {
        let mut ticks = tokio::time::interval(REDRAW_PERIOD);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                () = executor.cancellation().cancelled() => return Ok(()),
                control = guard.next_control() => apply_terminal_control(
                    control.ok_or_eyre("Ollama terminal owner channel closed")?,
                    guard,
                    terminal,
                )?,
                _ = ticks.tick(), if terminal.is_active() => {
                    self.draw_prompt(terminal)?;
                    // Inline rendering can query the console cursor. Poll input
                    // in this loop rather than holding it with an EventStream.
                    for _ in 0..32 {
                        let Some(event) = read_event()? else {
                            break;
                        };
                        if let Event::Key(key) = &event {
                            if key.kind == KeyEventKind::Release {
                                continue;
                            }
                            if is_control(*key, 'd') {
                                return Ok(());
                            }
                            if is_control(*key, 'c') || key.code == KeyCode::Esc {
                                self.draft = TextArea::default();
                                self.history.stop_recalling();
                                continue;
                            }
                            if key.modifiers == KeyModifiers::NONE {
                                match key.code {
                                    KeyCode::Up if self.draft.cursor().0 == 0 => {
                                        self.history.previous(&mut self.draft);
                                        continue;
                                    }
                                    KeyCode::Down if self.draft.cursor().0 + 1 == self.draft.lines().len() => {
                                        self.history.next(&mut self.draft);
                                        continue;
                                    }
                                    _ => {}
                                }
                            }
                            if key.code == KeyCode::Enter {
                                if key.modifiers.contains(KeyModifiers::SHIFT) {
                                    self.draft.insert_newline();
                                    continue;
                                }
                                let line = self.draft.lines().join("\n");
                                self.draft = TextArea::default();
                                self.history.stop_recalling();
                                if self.submit(line, terminal, guard, executor).await? {
                                    return Ok(());
                                }
                                break;
                            }
                        }
                        self.draft.input(event);
                    }
                }
            }
        }
    }

    fn draw_prompt(&self, terminal: &mut InlineTerminal) -> Result<()> {
        terminal.draw(|frame| {
            let [prompt, status] =
                Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
            let [marker, input] =
                Layout::horizontal([Constraint::Length(4), Constraint::Fill(1)]).areas(prompt);
            frame.render_widget(Line::from(">>>"), marker);
            frame.render_widget(&self.draft, input);
            let hints = if self.images.is_empty() {
                "/image   /clear   /bye".to_owned()
            } else {
                format!("Images attached: {}   /clear   /bye", self.images.len())
            };
            frame.render_widget(Line::from(hints), status);
        })
    }

    async fn submit(
        &mut self,
        line: String,
        terminal: &mut InlineTerminal,
        guard: &mut TerminalGuard,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<bool> {
        let prompt = line.trim();
        match prompt {
            "/bye" | "/exit" => return Ok(true),
            "/clear" => {
                self.conversation.clear();
                self.images.clear();
                write_transcript(terminal, "Conversation cleared.")?;
            }
            "/help" | "/?" => write_transcript(
                terminal,
                "Enter sends a message. Shift+Enter adds a line. Ctrl+C stops the reply.\nUp and Down recall prompts at the first and last lines of the editor.\n/image <path> attaches an image to the next message. /clear resets the conversation. /bye exits.",
            )?,
            "/image" => write_transcript(terminal, "Use /image <path> to attach an image.")?,
            _ => {
                if let Some(path) = prompt.strip_prefix("/image ") {
                    self.attach_image(path, terminal, executor).await?;
                } else if !prompt.is_empty() || !self.images.is_empty() {
                    self.history.remember(&line);
                    let mut user = OllamaMessage::new(OllamaMessageRole::User, line);
                    user.images = std::mem::take(&mut self.images);
                    self.generate(user, terminal, guard, executor).await?;
                }
            }
        }
        Ok(false)
    }

    async fn attach_image(
        &mut self,
        input: &str,
        terminal: &mut InlineTerminal,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<()> {
        if self.images.len() == MAX_IMAGES_PER_MESSAGE {
            return write_transcript(terminal, "The next message already has four images.");
        }
        let path = input.trim();
        let path = path
            .strip_prefix('"')
            .and_then(|quoted| quoted.strip_suffix('"'))
            .unwrap_or(path);
        match read_ollama_image(Path::new(path), executor).await {
            Ok(image) => {
                self.images.push(image);
                write_transcript(terminal, "Image attached.")
            }
            Err(error) => write_transcript(terminal, &format!("{error:#}")),
        }
    }

    async fn generate(
        &mut self,
        user: OllamaMessage,
        terminal: &mut InlineTerminal,
        guard: &mut TerminalGuard,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<()> {
        let marker = ">>>".if_supports_color(Stream::Stderr, |text| text.cyan());
        let content = terminal_text(&user.content);
        let sent = if user.images.is_empty() {
            format!("{marker} {content}")
        } else {
            format!("{marker} {content} [images: {}]", user.images.len())
        };
        terminal.print_logs(&[sent])?;
        let (deltas, preview) = watch::channel(String::new());
        let (tool_requests, mut requested_tools) = mpsc::unbounded_channel();
        let (cancel, reply) = executor.cancellable_child_scope(async |child| {
            self.conversation
                .send(user, &child, self.tools, move |chunk| {
                    for call in &chunk.message.tool_calls {
                        tool_requests.send(call.function.name.clone())?;
                    }
                    deltas.send_modify(|preview| {
                        preview.push_str(&chunk.message.content);
                        if preview.len() > 2 * REPLY_PREVIEW_BYTES {
                            let start =
                                preview.floor_char_boundary(preview.len() - REPLY_PREVIEW_BYTES);
                            preview.drain(..start);
                        }
                    });
                    Ok(())
                })
                .await
        });
        tokio::pin!(reply);
        let mut ticks = tokio::time::interval(REDRAW_PERIOD);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let result = async {
            loop {
                tokio::select! {
                    result = &mut reply => break eyre::Ok(result),
                    control = guard.next_control() => apply_terminal_control(
                        control.ok_or_eyre("Ollama terminal owner channel closed")?,
                        guard,
                        terminal,
                    )?,
                    _ = ticks.tick(), if terminal.is_active() => {
                        write_tool_requests(terminal, &mut requested_tools)?;
                        draw_reply(terminal, &preview.borrow())?;
                        for _ in 0..32 {
                            match read_event()? {
                                Some(Event::Key(key))
                                    if key.kind != KeyEventKind::Release
                                        && (is_control(key, 'c') || key.code == KeyCode::Esc) =>
                                {
                                    cancel.request_cancel("Ollama reply interrupted");
                                    break;
                                }
                                Some(_) => {}
                                None => break,
                            }
                        }
                    }
                }
            }
        }
        .await;
        let response = match result {
            Ok(response) => response,
            Err(error) => {
                cancel.request_cancel("Ollama chat terminal failed");
                let _ = reply.await;
                return Err(error);
            }
        };
        while !terminal.is_active() {
            tokio::select! {
                () = executor.cancellation().cancelled() => return Ok(()),
                control = guard.next_control() => apply_terminal_control(
                    control.ok_or_eyre("Ollama terminal owner channel closed")?,
                    guard,
                    terminal,
                )?,
            }
        }
        write_tool_requests(terminal, &mut requested_tools)?;
        match response {
            Ok(response) => write_transcript(terminal, &response.message.content),
            Err(_) if cancel.is_cancelled() => write_transcript(terminal, "Reply interrupted."),
            Err(error) => write_transcript(terminal, &format!("{error:#}")),
        }
    }
}

fn read_event() -> Result<Option<Event>> {
    if event::poll(Duration::ZERO)? {
        Ok(Some(event::read()?))
    } else {
        Ok(None)
    }
}

fn is_control(key: KeyEvent, character: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char(character)
}

fn write_transcript(terminal: &mut InlineTerminal, text: &str) -> Result<()> {
    if !text.is_empty() {
        terminal.print_logs(&[terminal_text(text).into_owned()])?;
    }
    Ok(())
}

fn write_tool_requests(
    terminal: &mut InlineTerminal,
    requested_tools: &mut mpsc::UnboundedReceiver<OllamaToolName>,
) -> Result<()> {
    let mut records = Vec::new();
    while let Ok(tool) = requested_tools.try_recv() {
        let label = "Tool requested:".if_supports_color(Stream::Stderr, |text| text.yellow());
        records.push(format!("{label} {}", terminal_text(tool.as_str())));
    }
    terminal.print_logs(&records)
}

fn draw_reply(terminal: &mut InlineTerminal, preview: &str) -> Result<()> {
    let preview = terminal_text(preview);
    terminal.draw(|frame| {
        let [reply, status] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
        let paragraph = Paragraph::new(preview.as_ref()).wrap(Wrap { trim: false });
        let rows = paragraph.line_count(reply.width);
        let scroll = rows.saturating_sub(usize::from(reply.height));
        frame.render_widget(
            paragraph.scroll((scroll.min(u16::MAX.into()) as u16, 0)),
            reply,
        );
        frame.render_widget(Line::from("Generating…  Ctrl+C to stop"), status);
    })
}
