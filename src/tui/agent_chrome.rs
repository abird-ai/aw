use super::{
    agent_resources::LoadedResourceSummary, extensions, markdown, performance::PerformanceStats,
    status::StatusContext, theme::Palette,
};
use aw_ui_extension::Slot;
use ratatui::{
    style::Style,
    text::{Line, Span},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderMode {
    Full,
    Hidden,
    #[cfg(feature = "workspace")]
    Embedded,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentHeader {
    pub resources: LoadedResourceSummary,
}

impl AgentHeader {
    pub fn from_resources(resources: &LoadedResourceSummary) -> Self {
        Self {
            resources: resources.clone(),
        }
    }
}

pub struct LiveProjection<'a> {
    pub answer: &'a str,
    pub tools: &'a [aw_agent_core::ToolRecord],
}

pub struct TranscriptProjection<'a> {
    pub header: &'a AgentHeader,
    pub header_mode: HeaderMode,
    pub turns: &'a [aw::conversation::Turn],
    pub pending: Option<&'a str>,
    pub live: Option<&'a LiveProjection<'a>>,
    pub ui: &'a aw::config::UiConfig,
    pub width: usize,
    pub padding_x: u8,
    pub last_performance: Option<&'a PerformanceStats>,
    pub highlight_code: bool,
}

fn filled_line(text: String, style: Style, width: usize) -> Line<'static> {
    let mut line = Line::styled(text, style);
    if width > 0 {
        let used = line.width();
        if used < width {
            line.spans
                .push(Span::styled(" ".repeat(width - used), style));
        }
    }
    line
}

pub(crate) fn filled_block(
    mut body: Vec<String>,
    style: Style,
    width: usize,
) -> Vec<Line<'static>> {
    if body.is_empty() {
        body.push(String::new());
    }
    let mut out = Vec::with_capacity(body.len() + 2);
    out.push(filled_line(String::new(), style, width));
    out.extend(body.into_iter().map(|line| filled_line(line, style, width)));
    out.push(filled_line(String::new(), style, width));
    out
}

pub fn header_lines(
    header: &AgentHeader,
    mode: HeaderMode,
    ui: &aw::config::UiConfig,
) -> Vec<Line<'static>> {
    let p = super::theme::palette_for(ui);
    let mut out = Vec::new();
    if mode == HeaderMode::Hidden {
        return out;
    }
    const MAX_SECTION_ITEMS: usize = 8;
    let context = header.resources.context();
    let skills = header.resources.skills();
    if !context.is_empty() {
        out.push(Line::styled("[Context]", p.markdown_heading_style()));
        if context.len() <= MAX_SECTION_ITEMS {
            out.extend(context.iter().map(|v| {
                Line::styled(
                    format!("  {}", aw::presentation::safe_text(&v.label())),
                    p.text_style(),
                )
            }));
        } else {
            out.push(Line::styled(
                format!("  {}", aw::presentation::safe_text(&context[0].label())),
                p.text_style(),
            ));
            let tail = MAX_SECTION_ITEMS.saturating_sub(1);
            let omitted = context.len().saturating_sub(1 + tail);
            out.push(Line::styled(
                format!(
                    "  … {omitted} earlier loaded context resource{}",
                    if omitted == 1 { "" } else { "s" }
                ),
                Style::default().fg(p.muted),
            ));
            out.extend(context[context.len() - tail..].iter().map(|v| {
                Line::styled(
                    format!("  {}", aw::presentation::safe_text(&v.label())),
                    p.text_style(),
                )
            }));
        }
        out.push(Line::default());
    }
    if !skills.is_empty() {
        out.push(Line::styled("[Skills]", p.markdown_heading_style()));
        out.extend(skills.iter().take(MAX_SECTION_ITEMS).map(|v| {
            Line::styled(
                format!("  {}", aw::presentation::safe_text(&v.label())),
                p.text_style(),
            )
        }));
        if skills.len() > MAX_SECTION_ITEMS {
            out.push(Line::styled(
                format!(
                    "  … {} more loaded skills",
                    skills.len() - MAX_SECTION_ITEMS
                ),
                Style::default().fg(p.muted),
            ));
        }
        out.push(Line::default());
    }
    out
}

// Keep two cells for text even beside a wide grapheme on narrow terminals.
fn body_width(width: usize) -> usize {
    if width >= 4 {
        width - 2
    } else {
        width.max(1)
    }
}

fn marked(mut rows: Vec<Line<'static>>, marker: Span<'static>, width: usize) -> Vec<Line<'static>> {
    if width >= 4 {
        let mut first = Some(marker);
        for row in &mut rows {
            if row.width() > 0 {
                row.spans
                    .insert(0, first.take().unwrap_or_else(|| Span::raw("  ")));
            }
        }
    }
    rows
}

fn plain_rows(text: &str, style: Style, marker: Span<'static>, width: usize) -> Vec<Line<'static>> {
    let safe = aw::presentation::safe_text(text).replace('\t', "    ");
    let rows = safe
        .split('\n')
        .flat_map(|line| wrap_cells(line, body_width(width)))
        .map(|line| Line::from(Span::styled(line, style)))
        .collect();
    marked(rows, marker, width)
}

pub fn prompt_lines(prompt: &str, ui: &aw::config::UiConfig, width: usize) -> Vec<Line<'static>> {
    let p = super::theme::palette_for(ui);
    plain_rows(
        prompt,
        p.user_prompt_style(),
        Span::styled(p.prompt_marker(), p.user_marker_style()),
        width,
    )
}

/// Ignore synthetic padding and rules when restoring a passage after reflow.
pub(crate) fn passage_units(line: &Line<'_>) -> usize {
    line.spans
        .iter()
        .flat_map(|span| span.content.chars())
        .filter(|c| !c.is_whitespace() && *c != '─')
        .count()
}

/// Recognize only the provider's concrete configuration diagnostic. This is
/// a presentation hint, never evidence about dispatch, billing or retry safety.
pub(crate) fn missing_key(turn: &aw::conversation::Turn) -> Option<&str> {
    if turn.outcome != aw::conversation::Outcome::Failed || turn.needs_reconciliation {
        return None;
    }
    let name = turn
        .error
        .as_deref()?
        .strip_prefix("configuration: set the environment variable ")?
        .strip_suffix(" before sending")?;
    (!name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    .then_some(name)
}

pub fn turn_lines(
    turn: &aw::conversation::Turn,
    stats: &PerformanceStats,
    ui: &aw::config::UiConfig,
    width: usize,
    highlight_code: bool,
    mut tool_start: impl FnMut(usize, usize),
) -> Vec<Line<'static>> {
    let p = super::theme::palette_for(ui);
    let mut lines = Vec::new();
    let thinking = stats.first_token.unwrap_or(stats.elapsed);
    let render_markdown = |text: &str| {
        let rows = if highlight_code {
            markdown::render(text, p, ui.theme, body_width(width))
        } else {
            markdown::render_plain(text, p, ui.theme, body_width(width))
        };
        marked(
            rows,
            Span::styled(p.assistant_marker(), p.text_style()),
            width,
        )
    };
    if !thinking.is_zero() {
        let label = if ui.show_thinking {
            format!("Thinking {:.1}s", thinking.as_secs_f64())
        } else {
            "Thinking · hidden".into()
        };
        lines.extend(plain_rows(
            &label,
            p.thinking_style(),
            Span::styled("· ", Style::default().fg(p.muted)),
            width,
        ));
    }
    let fallback = aw::presentation::settled_answer_fallback(turn);
    let mut assistant = false;
    let mut prose = false;
    for m in turn.context_messages.iter().skip(1) {
        match m.role {
            aw_agent_core::Role::Assistant => {
                if !m.content.trim().is_empty() {
                    assistant = true;
                    prose = true;
                    paragraph_break(&mut lines);
                    lines.extend(render_markdown(&m.content));
                }
                for call in &m.tool_calls {
                    if prose {
                        paragraph_break(&mut lines);
                        prose = false;
                    }
                    let mut matches = turn
                        .tool_records
                        .iter()
                        .enumerate()
                        .filter(|(_, record)| record.call.id == call.id);
                    let record = matches.next();
                    if let Some((index, record)) = record {
                        if record.authored.is_none() && matches.next().is_none() {
                            tool_start(index, lines.len());
                        }
                    }
                    lines.extend(tool_heading(call, record.map(|(_, r)| r), ui, p, width));
                }
            }
            aw_agent_core::Role::Tool if ui.show_tool_calls => {
                lines.extend(tool_output(&m.content, p, width));
            }
            _ => {}
        }
    }
    append_authored_tool_lines(&mut lines, turn, ui, p, width, tool_start);
    if let Some(f) = fallback {
        paragraph_break(&mut lines);
        lines.extend(render_markdown(&f));
        assistant = true;
    }
    if turn.outcome != aw::conversation::Outcome::Completed {
        paragraph_break(&mut lines);
        let detail = turn
            .error
            .as_deref()
            .unwrap_or("model turn did not complete with visible output");
        if let Some(name) = missing_key(turn) {
            lines.extend(plain_rows(
                &format!("Missing {name}."),
                p.text_style(),
                Span::styled("! ", p.error_style()),
                width,
            ));
            lines.extend(plain_rows(
                "Set it in your shell and restart aw, or switch providers in /settings.",
                Style::default().fg(p.muted),
                Span::raw("  "),
                width,
            ));
        } else {
            lines.extend(plain_rows(
                detail,
                p.text_style(),
                Span::styled("! ", p.error_style()),
                width,
            ));
        }
    } else if !assistant {
        paragraph_break(&mut lines);
        lines.extend(plain_rows(
            "completed turn contained no visible assistant output",
            p.text_style(),
            Span::styled("! ", p.error_style()),
            width,
        ));
    }
    let perf = extensions::project(Slot::AfterTurn, ui, &StatusContext::default(), Some(stats));
    if !perf.is_empty() {
        lines.push(Line::default());
        lines.extend(perf);
    }
    lines.push(Line::default());
    lines
}

#[cfg(feature = "workspace")]
pub fn progress_indicator(
    elapsed: std::time::Duration,
) -> (&'static str, &'static str, &'static str) {
    const FRAMES: [(&str, &str, &str); 4] = [
        ("▪", "▫", "▫"),
        ("▫", "▪", "▫"),
        ("▫", "▫", "▪"),
        ("▫", "▪", "▫"),
    ];
    FRAMES[((elapsed.as_millis() / 260) as usize) % FRAMES.len()]
}

fn elapsed_label(elapsed: std::time::Duration) -> String {
    let seconds = elapsed.as_secs();
    if seconds < 60 {
        format!("{seconds}s")
    } else {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    }
}

pub fn activity_border_line(
    width: u16,
    elapsed: std::time::Duration,
    _border_color: ratatui::style::Color,
    theme: aw::config::ThemeMode,
) -> Line<'static> {
    activity_line(width, elapsed, super::theme::palette(theme))
}

pub(super) fn activity_line(width: u16, elapsed: std::time::Duration, p: Palette) -> Line<'static> {
    let width = usize::from(width);
    if width == 0 {
        return Line::default();
    }
    let glyphs = if p.plain() {
        ["-", "\\", "|", "/"]
    } else {
        ["◒", "◐", "◓", "◑"]
    };
    let glyph = glyphs[(elapsed.as_millis() / 260 % 4) as usize];
    let muted = Style::default().fg(p.muted);
    let key = Style::default().fg(p.tool_neutral_foreground);
    let mut line = Line::from(Span::styled(glyph, p.user_marker_style()));
    let time = format!("  {}", elapsed_label(elapsed));
    if width >= 9 + time.len() {
        line.spans.push(Span::styled(" Working", p.text_style()));
    }
    if line.width() + time.len() <= width {
        line.spans.push(Span::styled(time, muted));
    }
    for (shortcut, action) in [("Ctrl+C", " cancel"), ("F7", " tool details")] {
        if line.width() + 5 + shortcut.len() + action.len() > width {
            break;
        }
        line.spans.extend([
            Span::styled(if p.plain() { "  |  " } else { "  ·  " }, muted),
            Span::styled(shortcut, key),
            Span::styled(action, muted),
        ]);
    }
    let gap = width.saturating_sub(line.width() + "F1 palette".len());
    if gap >= 3 {
        line.spans.push(Span::raw(" ".repeat(gap)));
        line.spans
            .extend([Span::styled("F1", key), Span::styled(" palette", muted)]);
    }
    line
}

#[cfg(feature = "workspace")]
pub fn auxiliary_lines(
    label: &str,
    text: &str,
    ui: &aw::config::UiConfig,
    width: usize,
) -> Vec<Line<'static>> {
    let palette = super::theme::palette_for(ui);
    let mut lines = vec![Line::from(vec![
        Span::styled(
            aw::presentation::safe_text(label),
            palette.markdown_heading_style(),
        ),
        Span::styled(
            " · out-of-band; not added to Agent history",
            Style::default().fg(palette.muted),
        ),
    ])];
    lines.push(Line::default());
    lines.extend(markdown::render(
        &aw::presentation::safe_text(text),
        palette,
        ui.theme,
        width.max(1),
    ));
    lines
}

/// Text is the authoritative outcome, even in monochrome/16-color terminals.
/// A misleading "succeeded" tool status with an error output is a failure.
pub(crate) fn factual_tool_status(record: &aw_agent_core::ToolRecord) -> &'static str {
    use aw_agent_core::ToolStatus::*;
    match record.status {
        Denied => "denied",
        Interrupted => "interrupted",
        Failed => "failed",
        _ if record.output.as_ref().is_some_and(|output| output.is_error) => "failed",
        Running => "running",
        Succeeded => "succeeded",
    }
}

fn paragraph_break(lines: &mut Vec<Line<'static>>) {
    if lines.last().is_some_and(|line| line.width() > 0) {
        lines.push(Line::default());
    }
}

fn tool_heading(
    call: &aw_agent_core::ToolCall,
    record: Option<&aw_agent_core::ToolRecord>,
    ui: &aw::config::UiConfig,
    p: Palette,
    width: usize,
) -> Vec<Line<'static>> {
    let status = record.map(factual_tool_status).unwrap_or("unknown");
    let tone = aw::presentation::tool_tone(record);
    let quiet = Style::default().fg(p.muted);
    let title = if ui.show_tool_calls {
        record.map_or_else(
            || aw::presentation::safe_text(&format!("{}  {}", call.name, call.arguments)),
            aw::presentation::tool_title,
        )
    } else {
        let label = record
            .map(aw::presentation::tool_label)
            .unwrap_or_else(|| call.name.as_str().into());
        format!("tool {}", aw::presentation::safe_text(&label))
    }
    .replace(['\n', '\t'], " ");
    // Only use a past-tense verb for a confirmed, successful stock-shaped call.
    let verb = if ui.show_tool_calls
        && status == "succeeded"
        && record.is_some_and(|r| r.authored.is_none())
    {
        match call.name.as_str() {
            "bash" => title.strip_prefix("$ ").map(|s| ("Ran ", s)),
            "read" => title.strip_prefix("read  ").map(|s| ("Read ", s)),
            "edit" => title.strip_prefix("edit  ").map(|s| ("Edited ", s)),
            "write" => title.strip_prefix("write  ").map(|s| ("Wrote ", s)),
            _ => None,
        }
    } else {
        None
    };
    let mut spans = Vec::new();
    if let Some((label, target)) = verb {
        spans.push(Span::styled(
            label,
            Style::default().fg(p.tool_neutral_foreground),
        ));
        spans.push(Span::styled(target.to_owned(), quiet));
    } else {
        spans.push(Span::styled(title, quiet));
    }
    if p.plain() {
        spans.push(Span::styled(format!("  [{status}]"), p.tool_style(tone)));
    } else {
        spans.push(Span::styled(" · ", Style::default().fg(p.faint)));
        spans.push(Span::styled(status, p.tool_style(tone)));
    }
    if !ui.show_tool_calls {
        spans.push(Span::styled(
            if p.plain() { " [hidden]" } else { " · hidden" },
            quiet,
        ));
    }
    let marker = Span::styled(if p.plain() { "  " } else { "· " }, quiet);
    if spans.iter().map(Span::width).sum::<usize>() <= body_width(width) {
        return marked(vec![Line::from(spans)], marker, width);
    }
    markdown::wrap_with_prefix(vec![marker], spans, width, true)
}

fn tool_output(content: &str, p: Palette, width: usize) -> Vec<Line<'static>> {
    const MAX: usize = 12;
    let safe = aw::presentation::safe_text(content).replace('\t', "    ");
    let inset = if width >= 6 { 4 } else { 0 };
    let mut rows = std::collections::VecDeque::with_capacity(MAX);
    let mut omitted = 0;
    for line in safe.lines() {
        for row in wrap_cells(line, width.saturating_sub(inset)) {
            if rows.len() == MAX {
                rows.pop_front();
                omitted += 1;
            }
            rows.push_back(row);
        }
    }
    if omitted > 0 {
        rows.push_front(truncate_cells(
            &format!("… ({omitted} earlier rows omitted)"),
            width.saturating_sub(inset),
        ));
    }
    rows.into_iter()
        .enumerate()
        .map(|(i, row)| {
            let prefix = if inset == 0 {
                ""
            } else if i == 0 {
                if p.plain() {
                    "  ` "
                } else {
                    "  └ "
                }
            } else {
                "    "
            };
            Line::from(vec![
                Span::styled(prefix, Style::default().fg(p.faint)),
                Span::styled(row, Style::default().fg(p.tool_neutral_foreground)),
            ])
        })
        .collect()
}

/// Authored receipts have no provider Tool message. Both terminal views retain
/// their facts independently of the model trace, including recovery.
pub(super) fn append_authored_tool_lines(
    lines: &mut Vec<Line<'static>>,
    turn: &aw::conversation::Turn,
    ui: &aw::config::UiConfig,
    p: super::theme::Palette,
    width: usize,
    mut tool_start: impl FnMut(usize, usize),
) {
    let mut records = turn
        .tool_records
        .iter()
        .enumerate()
        .filter(|(_, record)| record.authored.is_some())
        .peekable();
    if records.peek().is_some() {
        paragraph_break(lines);
    }
    for (index, record) in records {
        tool_start(index, lines.len());
        lines.extend(factual_tool_lines(record, ui, p, width));
    }
}

fn factual_tool_lines(
    record: &aw_agent_core::ToolRecord,
    ui: &aw::config::UiConfig,
    p: super::theme::Palette,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = tool_heading(&record.call, Some(record), ui, p, width);
    if ui.show_tool_calls {
        if let Some(output) = &record.output {
            lines.extend(tool_output(&output.content, p, width));
        }
    }
    lines
}

pub fn live_lines(
    live: &LiveProjection<'_>,
    ui: &aw::config::UiConfig,
    width: usize,
) -> Vec<Line<'static>> {
    let p = super::theme::palette_for(ui);
    let mut lines = Vec::new();
    if !live.answer.is_empty() {
        lines.extend(plain_rows(
            live.answer,
            p.text_style(),
            Span::styled(p.assistant_marker(), p.text_style()),
            width,
        ));
    }
    if !live.tools.is_empty() {
        paragraph_break(&mut lines);
    }
    for record in live.tools {
        lines.extend(factual_tool_lines(record, ui, p, width));
    }
    lines
}

pub fn transcript_lines(state: TranscriptProjection<'_>) -> Vec<Line<'static>> {
    transcript_with_offsets(state, |_, _, _| {})
}

/// Report turn and optional tool record indices in rendered row coordinates.
pub(crate) fn transcript_with_offsets(
    state: TranscriptProjection<'_>,
    mut start: impl FnMut(usize, Option<usize>, usize),
) -> Vec<Line<'static>> {
    let TranscriptProjection {
        header,
        header_mode,
        turns,
        pending,
        live,
        ui,
        width,
        padding_x,
        last_performance,
        highlight_code,
    } = state;
    let padding = usize::from(padding_x).min(width.saturating_sub(2) / 2);
    let content_width = width.saturating_sub(padding.saturating_mul(2)).max(1);
    // Resource inspection is explicit, never a startup banner in an Agent pane.
    let mut out = if header_mode == HeaderMode::Full {
        header_lines(header, header_mode, ui)
    } else {
        Vec::new()
    };
    let mut hist = ui.clone();
    hist.show_performance = false;
    hist.show_ttft = false;
    hist.show_waterfall = false;
    let zero = PerformanceStats::default();
    for (index, turn) in turns.iter().enumerate() {
        if !out.is_empty() {
            out.push(Line::default());
        }
        start(index, None, out.len());
        out.extend(prompt_lines(&turn.prompt, ui, content_width));
        out.push(Line::default());
        let stats = if index + 1 == turns.len() {
            last_performance.unwrap_or(&zero)
        } else {
            &zero
        };
        let base = out.len();
        out.extend(turn_lines(
            turn,
            stats,
            &hist,
            content_width,
            highlight_code,
            |record, row| start(index, Some(record), base + row),
        ));
    }
    if let Some(prompt) = pending {
        if !out.is_empty() {
            out.push(Line::default());
        }
        out.extend(prompt_lines(prompt, ui, content_width));
        out.push(Line::default());
        if let Some(live) = live {
            out.extend(live_lines(live, ui, content_width));
        }
    }
    inset_lines(&mut out, padding as u8);
    out
}

pub fn inset_lines(lines: &mut [Line<'static>], padding_x: u8) {
    let padding = usize::from(padding_x);
    if padding == 0 {
        return;
    }
    let spaces = " ".repeat(padding);
    for line in lines {
        let style = line.style;
        line.spans.insert(0, Span::styled(spaces.clone(), style));
        line.spans.push(Span::styled(spaces.clone(), style));
    }
}

fn wrap_cells(text: &str, max: usize) -> Vec<String> {
    use unicode_segmentation::UnicodeSegmentation;
    use unicode_width::UnicodeWidthStr;

    let max = max.max(1);
    if text.is_empty() {
        return vec![String::new()];
    }

    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0usize;
    for grapheme in UnicodeSegmentation::graphemes(text, true) {
        let width = UnicodeWidthStr::width(grapheme).max(1);
        if !line.is_empty() && used.saturating_add(width) > max {
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
        line.push_str(grapheme);
        used = used.saturating_add(width);
        // A single indivisible wide grapheme may exceed an extremely narrow
        // viewport. Keep it intact and let the terminal crop that one cell
        // rather than dropping prompt data or looping forever.
        if used >= max {
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

pub(super) fn truncate_cells(text: &str, max: usize) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    use unicode_width::UnicodeWidthStr;
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for g in UnicodeSegmentation::graphemes(text, true) {
        let w = UnicodeWidthStr::width(g);
        if used.saturating_add(w) > max {
            break;
        }
        out.push_str(g);
        used = used.saturating_add(w);
    }
    out
}

pub fn composer_placeholder(width: u16, busy: bool, _editing: bool) -> String {
    let text = if busy {
        "Draft the next message…"
    } else {
        "Ask anything…"
    };
    truncate_cells(text, usize::from(width))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plain(lines: &[Line<'_>]) -> String {
        markdown::plain_lines(lines).join("\n")
    }
    #[cfg(feature = "workspace")]
    #[test]
    fn provenance_is_available_on_request_but_not_a_transcript_banner() {
        let ui = aw::config::UiConfig::default();
        let mut resources =
            super::super::agent_resources::LoadedResourceSummary::with_system_prompt(
                super::super::agent_resources::SystemPromptOrigin::BuiltIn,
                128,
            );
        resources.add_instruction_file("./AGENTS.md", 42);
        let h = AgentHeader::from_resources(&resources);
        let full = plain(&header_lines(&h, HeaderMode::Full, &ui));
        let embedded = plain(&header_lines(&h, HeaderMode::Embedded, &ui));
        for token in [
            "[Context]",
            "system prompt · built-in · 128 B",
            "instructions · ./AGENTS.md · 42 B",
        ] {
            assert!(full.contains(token));
            assert!(embedded.contains(token));
        }
        assert!(!full.contains("[Skills]") && !full.contains("none loaded"));
        assert!(!full.contains("F1 palette") && !full.contains("aw v"));
        for header_mode in [HeaderMode::Embedded, HeaderMode::Hidden] {
            let lines = transcript_lines(TranscriptProjection {
                header: &h,
                header_mode,
                turns: &[],
                pending: None,
                live: None,
                ui: &ui,
                width: 80,
                padding_x: 0,
                last_performance: None,
                highlight_code: false,
            });
            assert!(lines.is_empty());
        }
    }

    #[cfg(feature = "workspace")]
    #[test]
    fn embedded_header_is_quiet_when_empty_and_never_hides_loaded_resources() {
        let ui = aw::config::UiConfig::default();
        let none = AgentHeader::default();
        assert!(header_lines(&none, HeaderMode::Embedded, &ui).is_empty());
        assert!(header_lines(&none, HeaderMode::Hidden, &ui).is_empty());
        assert!(header_lines(&none, HeaderMode::Full, &ui).is_empty());

        let mut resources = super::super::agent_resources::LoadedResourceSummary::default();
        resources.add_skill("review", "./SKILL.md", 100);
        let skills_only = plain(&header_lines(
            &AgentHeader::from_resources(&resources),
            HeaderMode::Embedded,
            &ui,
        ));
        assert!(!skills_only.contains("[Context]"));
        assert!(skills_only.contains("[Skills]"));
        assert!(skills_only.contains("review"));

        resources.add_instruction_file("./AGENTS.md", 42);
        let both = plain(&header_lines(
            &AgentHeader::from_resources(&resources),
            HeaderMode::Embedded,
            &ui,
        ));
        assert!(both.contains("[Context]") && both.contains("[Skills]"));
        assert!(both.contains("./AGENTS.md"));
    }

    #[test]
    fn native_tool_blocks_include_factual_status_words_in_all_color_modes() {
        use aw_agent_core::{ToolCall, ToolEffect, ToolOutput, ToolRecord, ToolStatus};
        let make = |name: &str, status, output| ToolRecord {
            authored: None,
            call: ToolCall {
                id: name.to_owned(),
                name: name.to_owned(),
                arguments: serde_json::json!({}),
            },
            effect: ToolEffect::Process,
            execution_site: "synthetic".into(),
            status,
            output,
        };
        let records = vec![
            make("inflight", ToolStatus::Running, None),
            make("finished", ToolStatus::Succeeded, None),
            make("denied", ToolStatus::Denied, None),
            make("interrupted", ToolStatus::Interrupted, None),
            make("failure", ToolStatus::Failed, None),
            make(
                "inconsistent",
                ToolStatus::Succeeded,
                Some(ToolOutput::error("not a success")),
            ),
        ];
        let monochrome =
            factual_tool_lines(&records[1], &Default::default(), Palette::default(), 60);
        assert_eq!(plain(&monochrome), "  finished  [succeeded]");
        for mode in [
            aw::config::ThemeMode::System,
            aw::config::ThemeMode::Light,
            aw::config::ThemeMode::Dark,
        ] {
            let ui = aw::config::UiConfig {
                theme: mode,
                ..aw::config::UiConfig::default()
            };
            let view = LiveProjection {
                answer: "",
                tools: &records,
            };
            let rows = live_lines(&view, &ui, 80);
            assert_eq!(rows.len(), records.len() + 1);
            let full = plain(&rows);
            assert!(full.ends_with("  └ not a success"));
            for label in [
                "inflight · running",
                "finished · succeeded",
                "denied · denied",
                "interrupted · interrupted",
                "failure · failed",
                "inconsistent · failed",
            ] {
                assert!(full.contains(label), "missing factual status: {label}");
            }
            let mut hidden = ui.clone();
            hidden.show_tool_calls = false;
            let summary = plain(&live_lines(&view, &hidden, 80));
            assert!(summary.contains("tool denied · denied · hidden"));
            assert!(summary.contains("tool inconsistent · failed · hidden"));
            assert!(!summary.contains("not a success"));
        }
    }

    #[test]
    fn authored_tool_receipt_survives_settlement_without_provider_tool_message() {
        use aw_agent_core::{
            tool::AuthoredToolOrigin, Message, Role, ToolCall, ToolEffect, ToolOutput, ToolRecord,
            ToolSourceEvidence, ToolStatus,
        };
        let parent = ToolCall {
            id: "parent-1".into(),
            name: "parent".into(),
            arguments: serde_json::json!({}),
        };
        let record = ToolRecord {
            authored: Some(Box::new(AuthoredToolOrigin {
                parent_call_id: parent.id.clone(),
                source: ToolSourceEvidence::trusted_host(),
            })),
            call: ToolCall {
                id: "child-1".into(),
                name: "read".into(),
                arguments: serde_json::json!({}),
            },
            effect: ToolEffect::Read,
            execution_site: "local".into(),
            status: ToolStatus::Succeeded,
            output: Some(ToolOutput::text("factual child output")),
        };
        let mut assistant = Message::text(2, Role::Assistant, "");
        assistant.tool_calls.push(parent);
        let mut turn = aw_agent_core::TurnRecord {
            id: 1,
            prompt: "hello".into(),
            answer: "answer".into(),
            model: "fixture".into(),
            profile: "fixture".into(),
            outcome: aw_agent_core::Outcome::Completed,
            meta: None,
            error: None,
            actor: None,
            tool_records: vec![record],
            invocations: vec![],
            context_messages: vec![
                Message::text(1, Role::User, "hello"),
                assistant,
                Message::text(3, Role::Assistant, "answer"),
            ],
            needs_reconciliation: false,
        };
        let mut ui = aw::config::UiConfig::default();
        let stats = PerformanceStats::default();
        let label = "read · authored child of parent-1 · succeeded";
        let live = LiveProjection {
            answer: "",
            tools: &turn.tool_records,
        };
        assert!(plain(&live_lines(&live, &ui, 100)).contains(label));
        let settled = plain(&turn_lines(&turn, &stats, &ui, 100, false, |_, _| {}));
        assert_eq!(settled.matches(label).count(), 1);
        assert!(settled.contains("factual child output"));
        // Recovery need not retain provider context.
        turn.context_messages.clear();
        let recovered = plain(&turn_lines(&turn, &stats, &ui, 100, false, |_, _| {}));
        assert_eq!(recovered.matches(label).count(), 1);
        ui.show_tool_calls = false;
        let hidden = plain(&turn_lines(&turn, &stats, &ui, 100, false, |_, _| {}));
        assert!(hidden.contains(&format!("tool {label} · hidden")));
        assert!(!hidden.contains("factual child output"));
    }

    #[test]
    fn prompt_and_assistant_share_a_hanging_gutter_without_bands() {
        let ui = aw::config::UiConfig {
            theme: aw::config::ThemeMode::Dark,
            ..aw::config::UiConfig::default()
        };
        let palette = super::super::theme::palette_for(&ui);
        let lines = prompt_lines("hello", &ui, 20);
        assert_eq!(plain(&lines), "› hello");
        assert_eq!(lines[0].spans[0].style.fg, Some(palette.accent));
        assert_eq!(lines[0].spans[1].style.bg, Some(palette.background));
        assert!(lines[0].spans[1]
            .style
            .add_modifier
            .contains(ratatui::style::Modifier::BOLD));
        let live = LiveProjection {
            answer: "**raw**\n🐦here",
            tools: &[],
        };
        assert_eq!(plain(&live_lines(&live, &ui, 12)), "• **raw**\n  🐦here");
    }

    #[test]
    fn user_prompt_wraps_without_dropping_prompt_text() {
        let ui = aw::config::UiConfig {
            theme: aw::config::ThemeMode::Dark,
            ..aw::config::UiConfig::default()
        };
        let lines = prompt_lines("abc🐦defghij", &ui, 6);
        assert_eq!(plain(&lines), "› abc\n  🐦de\n  fghi\n  j");
        assert!(lines.iter().all(|line| line.width() <= 6));
    }

    #[test]
    fn standalone_output_padding_is_symmetric_and_consumed_by_transcript_projection() {
        let ui = aw::config::UiConfig {
            output_padding: 2,
            ..aw::config::UiConfig::default()
        };
        let header = AgentHeader::default();
        let lines = transcript_lines(TranscriptProjection {
            header: &header,
            header_mode: HeaderMode::Hidden,
            turns: &[],
            pending: Some("hello"),
            live: None,
            ui: &ui,
            width: 20,
            padding_x: ui.output_padding,
            last_performance: None,
            highlight_code: false,
        });
        let prompt = lines
            .iter()
            .find(|line| {
                line.spans
                    .iter()
                    .any(|span| span.content.as_ref().contains("hello"))
            })
            .expect("prompt line");
        let visible = prompt
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>();
        assert_eq!(visible, "  › hello  ");
        assert!(prompt.width() <= 20);
    }

    #[test]
    fn activity_prioritizes_elapsed_and_cancel_before_optional_hints() {
        let render = |width| {
            activity_border_line(
                width,
                std::time::Duration::from_secs(65),
                ratatui::style::Color::Gray,
                aw::config::ThemeMode::Dark,
            )
        };
        let line = render(80);
        let text = plain(&[line]);
        assert!(text.contains("Working  1m 05s  ·  Ctrl+C cancel  ·  F7 tool details"));
        assert!(text.ends_with("F1 palette"));
        assert!(!text.contains('─'));
        for width in 0..80 {
            assert!(render(width).width() <= usize::from(width));
        }
    }
}
