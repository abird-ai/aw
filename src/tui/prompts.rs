//! Local prompt selection shared by Agent recall and Workspace Activity.
use aw::input_history::Source;
use aw::terminal;

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) enum Prompts {
    #[default]
    All,
    UserMessages,
    Mine,
    UserTurns,
    Automation,
    Agent,
    Unknown,
    Tag(String),
}

impl Prompts {
    pub(crate) fn view<'a>(&'a self, actor: &'a str) -> aw::input_history::View<'a> {
        use aw::input_history::{Origin, View};
        match self {
            Self::All => View::All,
            Self::UserMessages => View::UserMessages,
            Self::UserTurns => View::UserTurns,
            Self::Mine => View::Mine(actor),
            Self::Automation => View::Origin(Origin::Automation),
            Self::Agent => View::Origin(Origin::Agent),
            Self::Unknown => View::Origin(Origin::Unknown),
            Self::Tag(tag) => View::Tag(tag),
        }
    }

    pub(crate) fn label(&self) -> &str {
        match self {
            Self::All => "All inputs",
            Self::UserMessages => "User messages",
            Self::Mine => "My messages",
            Self::UserTurns => "User turns",
            Self::Automation => "Automation",
            Self::Agent => "Other Agents",
            Self::Unknown => "Unknown origin",
            Self::Tag(tag) => tag,
        }
    }

    pub(crate) fn query(args: &str) -> Result<(Self, &str), &'static str> {
        let (name, search) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
        let filter = Self::parse(name).ok_or(
            "Use /prompts all|human|mine|turns|automation|agent|unknown|plugin:name [text]",
        )?;
        Ok((filter, search.trim()))
    }

    /// Search the full authorized inputs before limiting the preview page.
    pub(crate) fn recent<'a>(
        &'a self,
        history: &'a aw::input_history::InputHistory,
        turns: &'a [aw::conversation::Turn],
        actor: &'a str,
        search: &str,
    ) -> (Vec<aw::input_history::Input<'a>>, bool) {
        let mut matches = history
            .select(turns, self.view(actor))
            .rev()
            .filter(|input| input.text.contains(search));
        let page = matches.by_ref().take(64).collect();
        (page, matches.next().is_some())
    }

    fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "" | "all" => Self::All,
            "human" => Self::UserMessages,
            "mine" => Self::Mine,
            "turns" => Self::UserTurns,
            "automation" => Self::Automation,
            "agent" => Self::Agent,
            "unknown" => Self::Unknown,
            tag if Source::valid_tag(tag) => Self::Tag(tag.into()),
            _ => return None,
        })
    }

    /// Unfiltered recall also remembers commands and not-yet-admitted drafts.
    /// Narrower views admit only the live Agent's attributed inputs.
    pub(crate) fn recall(&self, agent: Option<&aw::Agent>) -> Vec<String> {
        agent
            .map(|a| {
                a.input_history()
                    .recall(a.turns(), self.view(a.actor().as_str()), 128)
            })
            .unwrap_or_default()
    }

    pub(crate) fn choose(
        &mut self,
        agent: Option<&aw::Agent>,
        args: Option<&str>,
        feedback: &mut super::feedback::Feedback,
    ) {
        let (filter, search) = match Self::query(args.unwrap_or_default()) {
            Ok(query) => query,
            Err(message) => {
                feedback.line(format_args!("{message}"));
                return;
            }
        };
        *self = filter;
        feedback.line(format_args!(
            "{} · Ctrl+P / Ctrl+N · /prompts all to reset",
            self.label()
        ));
        let Some(agent) = agent else {
            feedback.line(format_args!("No active Agent"));
            return;
        };
        let (recent, more) = self.recent(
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
            if *self == Self::UserTurns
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
