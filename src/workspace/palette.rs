//! Workspace adapters use the same palette grammar, state and drawing as Minimal.
pub(super) use crate::tui::palette::*;
use ratatui::{layout::Rect, Frame};

pub(super) fn draw(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &State,
    rows: &[Row<'_>],
    ui: &aw::config::UiConfig,
    empty: &str,
) -> Geometry {
    // Session and Agent rows activate a saved binding, not a read-only Agent view.
    let hint = state
        .selected(rows.len())
        .and_then(|i| match rows[i].category {
            Category::Sessions | Category::Agents => {
                Some("Focus the current Agent or resume the selected session")
            }
            Category::Files => Some("Open the file in Workspace"),
            Category::Windows => Some("Switch to this tab"),
            Category::Terminals => Some("Open this terminal"),
            Category::Commands => crate::tui::commands::exact_slash_command(rows[i].label, true)
                .map(|spec| spec.usage),
            Category::Actions => None,
        });
    crate::tui::palette::draw(frame, area, state, rows, ui, empty, hint)
}
