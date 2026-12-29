//! Prompt selection for terminal recall, Workspace Activity and browser search.
use crate::input_history::Source;

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub enum Prompts {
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
    pub fn view<'a>(&'a self, actor: &'a str) -> crate::input_history::View<'a> {
        use crate::input_history::{Origin, View};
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

    pub fn label(&self) -> &str {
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

    pub fn query(args: &str) -> Result<(Self, &str), &'static str> {
        let (name, search) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
        let filter = Self::parse(name).ok_or(
            "Use /prompts all|human|mine|turns|automation|agent|unknown|plugin:name [text]",
        )?;
        Ok((filter, search.trim()))
    }

    /// Search the full authorized inputs before limiting the preview page.
    pub fn recent<'a>(
        &'a self,
        history: &'a crate::input_history::InputHistory,
        turns: &'a [crate::conversation::Turn],
        actor: &'a str,
        search: &str,
    ) -> (Vec<crate::input_history::Input<'a>>, bool) {
        let mut matches = history
            .select(turns, self.view(actor))
            .rev()
            .filter(|input| input.text.contains(search));
        let page = matches.by_ref().take(64).collect();
        (page, matches.next().is_some())
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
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
    pub fn recall(&self, agent: Option<&crate::Agent>) -> Vec<String> {
        agent
            .map(|a| {
                a.input_history()
                    .recall(a.turns(), self.view(a.actor().as_str()), 128)
            })
            .unwrap_or_default()
    }
}
