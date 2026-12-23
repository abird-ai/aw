//! Composer suggestions. Only complete a recognized argument slot; never reinterpret
//! free-form command text as another verb.
use super::commands::{
    complete_slash, exact_slash_command, fuzzy_score, slash_matches, SlashCommand,
};
use std::{cell::LazyCell, collections::BTreeMap};

#[derive(Clone, Debug)]
pub(crate) struct Value {
    pub name: String,
    pub detail: String,
}

impl Value {
    pub fn new(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            detail: detail.into(),
        }
    }

    pub fn suggestion(&self) -> Suggestion<'_> {
        Suggestion::value(&self.name, &self.detail)
    }
}

// A prompt owns its own lazy lists. Never load the catalog or Session index on
// ordinary keystrokes, or reload it on every frame while the menu is open.
type List<'a> = LazyCell<Vec<Value>, Box<dyn FnOnce() -> Vec<Value> + 'a>>;

#[derive(Default)]
pub(crate) struct Choices<'a> {
    lists: BTreeMap<&'static str, List<'a>>,
    pub current_session: Option<String>,
}

impl<'a> Choices<'a> {
    pub fn add(&mut self, command: &'static str, load: impl FnOnce() -> Vec<Value> + 'a) {
        self.lists.insert(command, LazyCell::new(Box::new(load)));
    }

    pub fn matches(&self, text: &str) -> Vec<Suggestion<'_>> {
        suggestions(text, false, |name, parent| {
            let key = if name == "resume" && !parent.is_empty() {
                if self.current_session.as_deref() != Some(parent) {
                    return Vec::new();
                }
                "switch"
            } else {
                name
            };
            self.lists
                .get(key)
                .map(|list| list.iter().map(Value::suggestion).collect())
                .unwrap_or_default()
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Suggestion<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub command: Option<&'static SlashCommand>,
}

impl<'a> Suggestion<'a> {
    pub fn value(name: &'a str, description: &'a str) -> Self {
        Self {
            name,
            description,
            command: None,
        }
    }

    pub fn complete(&self, text: &str) -> String {
        if let Some(spec) = self.command {
            return complete_slash(text, spec);
        }
        let (verb, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let verb = verb.split_once(':').map_or(verb, |(base, _)| base);
        match verb {
            "/prompt" | "/skill" => format!("{verb}:{} ", self.name),
            "/resume" | "/open" | "/agent-get"
                if rest.trim_start().contains(char::is_whitespace) =>
            {
                let parent = rest.split_whitespace().next().unwrap_or_default();
                format!("{verb} {parent} {}", self.name)
            }
            _ => format!("{verb} {}", self.name),
        }
    }
}

pub(crate) fn suggestions<'a>(
    text: &str,
    workspace: bool,
    values: impl FnOnce(&str, &str) -> Vec<Suggestion<'a>>,
) -> Vec<Suggestion<'a>> {
    if !text.starts_with('/') || text.starts_with("//") || text.contains('\n') {
        return Vec::new();
    }
    let (verb, tail) = if let Some((verb @ ("/prompt" | "/skill"), query)) = text.split_once(':') {
        if query.contains(char::is_whitespace) {
            return Vec::new();
        }
        (verb, query)
    } else if let Some(pair) = text.split_once(char::is_whitespace) {
        pair
    } else {
        return slash_matches(text, workspace)
            .into_iter()
            .map(|spec| Suggestion {
                name: spec.name,
                description: spec.description,
                command: Some(spec),
            })
            .collect();
    };
    let Some(spec) = exact_slash_command(verb, workspace) else {
        return Vec::new();
    };
    let mut query = tail.trim_start();
    let mut parent = "";
    if let Some((first, rest)) = query.split_once(char::is_whitespace) {
        match spec.name {
            "resume" => (),
            "agent-get" if first == "--summaries" => (),
            "model" | "switch" | "profile" => return filter(values(spec.name, ""), query, false),
            _ => return Vec::new(),
        }
        parent = first;
        query = rest.trim_start();
    }
    let mut rows = Vec::new();
    let mut add = |value, detail| rows.push(Suggestion::value(value, detail));
    match spec.name {
        "think" => {
            use aw::config::ReasoningEffort::*;
            for (effort, description) in [
                (Instant, "No extra reasoning"),
                (Low, "Light reasoning"),
                (Medium, "Balanced reasoning"),
                (High, "More reasoning"),
                (Xhigh, "Extra-high reasoning"),
                (Max, "Maximum reasoning effort"),
            ] {
                add(effort.label(), description);
            }
        }
        "theme" => {
            add("auto", "Follow the terminal");
            add("dark", "Dark theme");
            add("light", "Light theme");
        }
        "tui" => {
            add("fullscreen", "Full-screen Agent");
            add("compat", "Line-oriented Agent");
            #[cfg(feature = "workspace")]
            add("workspace", "Open Workspace");
        }
        "models" => add("refresh", "Request a fresh catalog from the provider"),
        "model-policy" => add("default", "Clear the Session override"),
        "agent-get" | "agent-inputs-list" | "agent-access-list" => {
            if spec.name == "agent-get" && parent.is_empty() {
                add("--summaries", "Include summaries");
            }
            add(".", "Current Agent");
        }
        _ => (),
    }
    rows.extend(values(spec.name, parent));
    let matches = filter(rows, query, spec.name == "resume" && parent.is_empty());
    if matches.len() == 1 && matches[0].name == query && matches[0].complete(text) == text {
        return Vec::new();
    }
    matches
}

fn filter<'a>(
    mut rows: Vec<Suggestion<'a>>,
    query: &str,
    match_title: bool,
) -> Vec<Suggestion<'a>> {
    rows.retain(|row| {
        !row.name.trim().is_empty()
            && !row.name.chars().any(char::is_control)
            && (row.name.is_ascii() || aw_editor::display(row.name) == row.name)
    });
    if query.is_empty() {
        return rows;
    }
    let mut ranked = rows
        .into_iter()
        .filter_map(|row| {
            let score = if row.name == query {
                0
            } else {
                fuzzy_score(row.name, query).map(|n| n + 1).or_else(|| {
                    if match_title {
                        fuzzy_score(row.description, query).map(|n| n + 200)
                    } else {
                        None
                    }
                })?
            };
            Some((score, row))
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|(score, _)| *score);
    ranked.into_iter().map(|(_, row)| row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_local_to_the_command_and_keep_the_correct_syntax() {
        let mut choices = Choices::default();
        choices.add("prompt", || vec![Value::new("review", "Approved prompt")]);
        choices.add("resume", || vec![Value::new("s1", "Patch notes")]);
        choices.add("switch", || vec![Value::new("release", "Branch")]);
        choices.current_session = Some("s1".into());
        for (input, expected) in [
            ("/think xh", "/think xhigh"),
            ("/theme da", "/theme dark"),
            ("/models ", "/models refresh"),
            ("/model-policy ", "/model-policy default"),
            ("/prompt review", "/prompt:review "),
            ("/prompt:rev", "/prompt:review "),
            ("/open patch", "/open s1"),
            ("/resume s1 rel", "/resume s1 release"),
        ] {
            assert_eq!(choices.matches(input)[0].complete(input), expected);
        }
        for input in [
            "/title free text",
            "/btw a question",
            "/prompt:review task",
            "/resume other ",
            "/think max",
            "//think ",
            "/think \n",
        ] {
            assert!(choices.matches(input).is_empty(), "{input:?}");
        }
        assert!(suggestions("/models ", true, |_, _| vec![]).is_empty());
    }

    #[test]
    fn model_options_load_once_and_match_ids_not_metadata() {
        let calls = std::cell::Cell::new(0);
        let mut choices = Choices::default();
        choices.add("model", || {
            calls.set(calls.get() + 1);
            vec![
                Value::new("one", "Configured"),
                Value::new("team/two", "Current model"),
            ]
        });
        assert!(!choices.matches("/mo").is_empty());
        assert_eq!(calls.get(), 0);
        assert_eq!(choices.matches("/model ").len(), 2);
        let rows = choices.matches("/model two");
        assert_eq!(rows[0].complete("/model two"), "/model team/two");
        assert!(choices.matches("/model fig").is_empty());
        assert_eq!(calls.get(), 1);
    }
}
