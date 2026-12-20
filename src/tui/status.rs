use super::{agent_chrome::truncate_cells, theme::Palette};
use aw::config::StatusItem;
use ratatui::{
    style::Style,
    text::{Line, Span},
};

/// Bounded presentation snapshot exposed to built-in UI extensions.
/// It contains labels/status only; no credentials, tool handles or execution authority.
#[derive(Clone, Debug, Default)]
pub struct StatusContext {
    pub model: String,
    pub profile: String,
    pub provider: String,
    pub effort: String,
    pub directory: String,
    pub agent: String,
    pub branch: String,
    pub tools: String,
    pub session: String,
    pub state: String,
    pub session_tps: Option<f64>,
}

pub(super) type Field = (StatusItem, Span<'static>);

fn group_width(fields: &[Field]) -> usize {
    fields.iter().map(|(_, span)| span.width()).sum::<usize>() + fields.len().saturating_sub(1) * 3
}

fn group(fields: Vec<Field>, width: usize, palette: Palette) -> Line<'static> {
    let mut line = Line::default();
    let separator = if palette.plain() { " | " } else { " · " };
    let mut remaining = width;
    for (_, mut span) in fields {
        if !line.spans.is_empty() {
            if remaining <= 3 {
                break;
            }
            line.spans.push(Span::styled(separator, palette.faint));
            remaining -= 3;
        }
        if span.width() > remaining {
            if remaining != 0 {
                span.content = format!("{}…", truncate_cells(&span.content, remaining - 1)).into();
                line.spans.push(span);
            }
            break;
        }
        remaining -= span.width();
        line.spans.push(span);
    }
    line
}

/// Keep custom groups in their configured order. On stock rows give up
/// decoration and secondary fields before clipping the model or tool mode.
pub(super) fn balanced_line(
    mut left: Vec<Field>,
    mut right: Vec<Field>,
    width: usize,
    palette: Palette,
    stock: bool,
) -> Line<'static> {
    use StatusItem::*;
    let margin = if stock && width >= 40 { 2 } else { 0 };
    let available = width - 2 * margin;
    let both = |left: &[Field], right: &[Field]| !left.is_empty() && !right.is_empty();
    let has = |items: &[Field], key| items.iter().any(|(item, _)| *item == key);
    let needed = |left: &[Field], right: &[Field]| {
        group_width(left) + group_width(right) + if both(left, right) { 3 } else { 0 }
    };
    if stock {
        let directory = has(&left, Directory);
        if width < 65 && directory {
            left.retain(|(key, _)| *key != Agent);
            if has(&right, Model) {
                right.retain(|(key, _)| *key != Provider);
            }
        }
        for key in [SessionTps, Provider, Effort, Agent, Directory] {
            if needed(&left, &right) <= available {
                break;
            }
            if left.len() > 1 {
                left.retain(|(item, _)| *item != key);
            }
            if right.len() > 1 {
                right.retain(|(item, _)| *item != key);
            }
        }
        // Inspection/recovery must not disappear behind a long name or model.
        if has(&left, State) && group_width(&left) > available {
            left.retain(|(key, _)| *key == State);
        }
    }
    let quiet = Style::default().fg(palette.faint);
    let mut line = Line::default();
    if margin != 0 {
        line.spans.push(Span::raw(" ".repeat(margin)));
    }
    let brand =
        stock && has(&left, Directory) && width >= 72 && needed(&left, &right) + 7 <= available;
    let mut room = available;
    if brand {
        line.spans
            .push(Span::styled("aw", palette.user_marker_style()));
        line.spans.push(Span::styled("  /  ", quiet));
        room -= 7;
    }
    let right_width = group_width(&right);
    let left_width = group_width(&left);
    let priority_fills_row = stock
        && ((has(&left, State) && left_width >= room)
            || (has(&right, State) && right_width >= room));
    let budget = room - usize::from(both(&left, &right) && room > 2 && !priority_fills_row);
    let left_limit = if stock && has(&right, State) {
        budget.saturating_sub(right_width)
    } else if stock && (has(&left, State) || has(&left, Tools)) {
        left_width.min(budget)
    } else {
        left_width.min(budget.div_ceil(2).max(budget.saturating_sub(right_width)))
    };
    let left = group(left, left_limit, palette);
    let right = group(right, budget - left_limit, palette);
    let space = room - left.width() - right.width();
    line.spans.extend(left.spans);
    if space != 0 {
        line.spans.push(Span::raw(" ".repeat(space)));
    }
    line.spans.extend(right.spans);
    if margin != 0 {
        line.spans.push(Span::raw(" ".repeat(margin)));
    }
    line
}
