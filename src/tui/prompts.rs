pub(crate) use aw::prompts::Prompts;
use aw::terminal;

pub(crate) fn choose(
    selected: &mut Prompts,
    agent: Option<&aw::Agent>,
    args: Option<&str>,
    feedback: &mut super::feedback::Feedback,
) {
    let (filter, search) = match Prompts::query(args.unwrap_or_default()) {
        Ok(query) => query,
        Err(message) => {
            feedback.line(format_args!("{message}"));
            return;
        }
    };
    *selected = filter;
    feedback.line(format_args!(
        "{} · Ctrl+P / Ctrl+N · /prompts all to reset",
        selected.label()
    ));
    let Some(agent) = agent else {
        feedback.line(format_args!("No active Agent"));
        return;
    };
    let (recent, more) = selected.recent(
        agent.input_history(),
        agent.turns(),
        agent.actor().as_str(),
        search,
    );
    if recent.is_empty() {
        feedback.line(format_args!(
            "No matching inputs · saved history without a source is Unknown"
        ));
    } else if more {
        feedback.line(format_args!("Latest 64 matching inputs"));
    }
    let mut recent = recent.into_iter().rev().peekable();
    while let Some(input) = recent.next() {
        feedback.line(format_args!(
            "#{} {:?} · {}",
            input.turn.id,
            input.source.origin(),
            excerpt(input.text, search)
        ));
        if *selected == Prompts::UserTurns
            && recent
                .peek()
                .is_none_or(|next| next.turn_index != input.turn_index)
        {
            feedback.line(format_args!(
                "  {:?} · {} tools · {}",
                input.turn.outcome,
                input.turn.tool_records.len(),
                excerpt(&input.turn.answer, "")
            ));
        }
    }
}

pub(crate) fn excerpt(text: &str, search: &str) -> String {
    // Include the match even when it is well beyond the opening paragraph.
    let at = text.find(search).unwrap_or(0);
    let start = text[..at]
        .char_indices()
        .rev()
        .nth(11)
        .map_or(0, |(i, _)| i);
    let mut chars = text[start..].chars();
    let mut excerpt = String::new();
    if start > 0 {
        excerpt.push('…');
    }
    excerpt.extend(chars.by_ref().take(160));
    if chars.next().is_some() {
        excerpt.push('…');
    }
    terminal::safe_text(&excerpt).replace(['\n', '\t'], " ")
}
