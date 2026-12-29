//! One explicit submission at a time, independently of the running Turn.
//! Keep the editable draft until the original owner confirms publication.
use aw::{Error, Result};
use aw_editor::Editor;
use std::thread::{Scope, ScopedJoinHandle};

pub type Publish = dyn Fn(&str, &str) -> Result<String> + Send + Sync;
pub type Publisher = std::sync::Arc<Publish>;

pub(crate) fn split(line: &str) -> Option<(&str, &str)> {
    let (action, args) = line.split_once(char::is_whitespace)?;
    matches!(action, "/queue" | "/steer" | "/interrupt").then(|| (action, args.trim()))
}

#[derive(Default)]
pub(super) struct Publication<'scope> {
    worker: Option<ScopedJoinHandle<'scope, (String, Result<String>)>>,
}

impl<'scope> Publication<'scope> {
    pub fn submit(
        &mut self,
        scope: &'scope Scope<'scope, '_>,
        publisher: &'scope Option<Publisher>,
        editor: &Editor,
    ) -> Option<&'static str> {
        let publish = publisher.as_ref()?;
        let (action, _) = split(editor.text())?;
        if self.worker.is_some() {
            return Some("Waiting for the previous Input receipt · draft kept");
        }
        let line = editor.text().to_owned();
        let split = action.len();
        self.worker = Some(scope.spawn(move || {
            let (action, args) = line.split_at(split);
            let result = publish(action, args.trim());
            (line, result)
        }));
        Some("Publishing Input · waiting for receipt")
    }

    pub fn pending(&self) -> bool {
        self.worker.is_some()
    }

    pub fn poll(&mut self, editor: &mut Editor) -> Option<String> {
        if !self.worker.as_ref()?.is_finished() {
            return None;
        }
        let result = self
            .worker
            .take()?
            .join()
            .map_err(|_| Error::Storage("Input publication worker stopped"))
            .and_then(|(line, result)| {
                let message = result?;
                if editor.text() == line {
                    *editor = Editor::default();
                }
                Ok(message)
            });
        Some(result.unwrap_or_else(|error| {
            format!(
                "aw: {} · check /pending and /agent-inputs-list before retry",
                crate::terminal::safe_text(&error.to_string())
            )
        }))
    }
}
