//! A receipt belongs to a new foreground attempt, never a projected history
//! row, a background Agent, or a presenter's destructor.
use super::terminal_session::AppScreen;
use aw::{
    config::TuiMode,
    conversation::{Outcome, Turn},
    Result,
};
use std::io::{self, Write};
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
pub(crate) struct ShellReturn {
    status: Option<&'static str>,
    answer: Option<String>,
    resume: Option<String>,
    pub custom_store: bool,
}

#[derive(PartialEq, Eq)]
enum Disclosure {
    Summary,
    Status,
    Silent,
}

impl Disclosure {
    fn configured() -> Self {
        match std::env::var("AW_TUI_RETURN").as_deref() {
            Ok("silent") => Self::Silent,
            Ok("summary") => Self::Summary,
            Err(std::env::VarError::NotPresent) if std::env::var_os("SSH_CONNECTION").is_none() => {
                Self::Summary
            }
            _ => Self::Status,
        }
    }
}

// Only whole, short prose. No decoding, prompt reconstruction, provider call,
// terminal controls, code blocks, tool records, or raw error payloads.
fn short_answer(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty()
        || text.len() > 512
        || text.contains(['`', '{', '}', '\t', '\r'])
        || text.lines().count() > 2
        || aw::presentation::safe_text(text) != text
    {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if [
        "password",
        "secret",
        "token",
        "api_key",
        "api key",
        "bearer ",
        "sk-",
        "private key",
        "-----begin",
        "://",
    ]
    .iter()
    .any(|s| lower.contains(s))
    {
        return None;
    }
    Some(text.to_string())
}

#[cfg(any(feature = "durable", feature = "jsonl"))]
fn argument(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

impl crate::Host {
    fn shell_target(&self) -> Option<String> {
        if self.shell_return.custom_store {
            return None;
        }
        #[cfg(feature = "durable")]
        if let Some(p) = &self.persistent {
            let id = p.handle.session_id();
            let branch = p.handle.branch().ok()?.id;
            return (argument(id) && argument(&branch))
                .then(|| format!("aw --session-id {id} --session-branch {branch}"));
        }
        #[cfg(all(feature = "jsonl", feature = "durable"))]
        if let Some(p) = &self.jsonl_persistent {
            let id = p.session_id();
            return argument(id).then(|| format!("aw --state-backend jsonl --session-id {id}"));
        }
        #[cfg(all(feature = "jsonl", not(feature = "durable")))]
        if let Some(id) = self.sessions.as_ref().and_then(|s| s.current_id()) {
            return argument(id).then(|| format!("aw --session-id {id}"));
        }
        None
    }

    pub(crate) fn remember_turn(&mut self, result: &Result<Turn>, mode: TuiMode) {
        #[cfg(feature = "durable")]
        let saved = self.has_persistence();
        #[cfg(all(feature = "jsonl", not(feature = "durable")))]
        let saved = self
            .sessions
            .as_ref()
            .and_then(|s| s.current_id())
            .is_some();
        #[cfg(not(any(feature = "jsonl", feature = "durable")))]
        let saved = false;
        let inspect = self
            .agent
            .as_ref()
            .is_some_and(|a| a.needs_reconciliation());
        let receipt = &mut self.shell_return;
        receipt.answer = None;
        receipt.status = match result {
            _ if inspect => Some("inspect · unconfirmed effects"),
            Err(aw::Error::BeforeDispatch(_)) => Some("not sent"),
            Err(aw::Error::Cancelled) => Some("cancelled"),
            Err(_) => Some("request failed"),
            Ok(turn) if turn.needs_reconciliation => Some("inspect · unconfirmed effects"),
            Ok(turn)
                if turn.outcome == Outcome::Failed
                    && !turn.invocations.is_empty()
                    && turn.tool_records.is_empty()
                    && turn
                        .invocations
                        .iter()
                        .all(|call| call.outcome == "not_dispatched") =>
            {
                Some("not sent")
            }
            Ok(turn) if super::agent_chrome::missing_key(turn).is_some() => {
                Some("missing provider key")
            }
            Ok(turn) => Some(match turn.outcome {
                Outcome::Cancelled => "cancelled",
                Outcome::Incomplete => "incomplete",
                Outcome::Failed => "failed",
                Outcome::Completed => {
                    if mode == TuiMode::Fullscreen
                        && Disclosure::configured() == Disclosure::Summary
                        && turn.answer.trim() != turn.prompt.trim()
                    {
                        receipt.answer = short_answer(&turn.answer);
                    }
                    if saved {
                        "completed · saved"
                    } else {
                        "completed · not saved"
                    }
                }
            }),
        };
        self.shell_return.resume = self.shell_target();
    }

    /// Only on deliberate final exit, after the presenter and any Workspace
    /// worker have settled. Dropping the guard on error restores without output.
    pub(crate) fn finish_tui(self, screen: AppScreen) -> Result<u8> {
        self.flush_config()?;
        let disclosure = Disclosure::configured();
        let mode = self.ui.tui_mode;
        // A subsequent activation or lost branch access must not reveal an
        // earlier Agent's result or suggest resuming an obsolete selection.
        let still_selected =
            self.shell_return.resume.is_none() || self.shell_return.resume == self.shell_target();
        let mut receipt = self.shell_return;
        if !still_selected {
            receipt.answer = None;
            receipt.resume = None;
        }
        if !matches!(mode, TuiMode::Fullscreen | TuiMode::Compat) {
            receipt.status = None;
        }
        drop(screen);
        let width =
            crossterm::terminal::size().map_or(0, |(w, _)| usize::from(w.saturating_sub(1)));
        let output = receipt.render(width, disclosure);
        if !output.is_empty() {
            io::stdout().lock().write_all(output.as_bytes())?;
        }
        Ok(0)
    }
}

impl ShellReturn {
    pub fn clear(&mut self) {
        self.status = None;
        self.answer = None;
        self.resume = None;
    }

    pub fn not_sent(&mut self) {
        self.status = Some("not sent");
        self.answer = None;
        self.resume = None;
    }

    fn render(&self, width: usize, disclosure: Disclosure) -> String {
        let Some(status) = self.status else {
            return String::new();
        };
        if disclosure == Disclosure::Silent || width < 4 {
            return String::new();
        }
        let mut text = super::agent_chrome::truncate_cells(&format!("aw · {status}"), width);
        text.push('\n');
        if disclosure == Disclosure::Summary {
            if let Some(answer) = &self.answer {
                let mut lines = vec![String::new()];
                for word in answer.split_whitespace() {
                    let line = lines.last_mut().unwrap();
                    if !line.is_empty() && line.width() + 1 + word.width() > width {
                        lines.push(word.to_string());
                    } else {
                        if !line.is_empty() {
                            line.push(' ');
                        }
                        line.push_str(word);
                    }
                }
                if lines.len() <= 2 && lines.iter().all(|line| line.width() <= width) {
                    text.push_str(&lines.join("\n"));
                    text.push('\n');
                }
            }
            if let Some(command) = self.resume.as_ref().filter(|c| c.len() <= width) {
                if command.len() + 8 <= width {
                    text.push_str("Resume  ");
                }
                text.push_str(command);
                text.push('\n');
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_return_is_bounded_and_never_abbreviates_a_target() {
        let mut receipt = ShellReturn::default();
        assert_eq!(receipt.render(80, Disclosure::Summary), "");
        receipt.status = Some("completed · saved");
        receipt.answer = short_answer("Labels updated. 調整済み No scheduler changes.");
        let command = "aw --session-id demo --session-branch pinned";
        receipt.resume = Some(command.into());
        for width in 1..120 {
            let text = receipt.render(width, Disclosure::Summary);
            assert!(text.lines().all(|l| l.width() <= width));
            assert!(text.lines().count() <= 4);
            assert!(!text.contains("Resume") || text.contains(command));
        }
        assert!(receipt.render(80, Disclosure::Summary).contains(command));
        assert_eq!(
            receipt.render(80, Disclosure::Status),
            "aw · completed · saved\n"
        );
        assert_eq!(receipt.render(80, Disclosure::Silent), "");
        receipt.not_sent();
        assert_eq!(receipt.render(80, Disclosure::Summary), "aw · not sent\n");
    }
    #[test]
    fn skip_non_prose_instead_of_guessing_an_excerpt() {
        for text in [
            "",
            "line 1\n2\n3",
            "```\n",
            "token: ABC",
            "a\x1b]0;evil",
            "f\u{202e}x",
        ] {
            assert!(short_answer(text).is_none());
        }
    }
}
