use super::*;
use std::sync::Weak;

const CATALOG: usize = 256;
const OFFER: usize = 32;

/// A host-selected, bounded catalog. Only selected public names and
/// descriptions may enter an offer. No ambient registry or role text.
#[derive(Default)]
pub struct Agents(BTreeMap<String, Specialist>);
impl Agents {
    pub fn new() -> Self {
        Self::default()
    }
    /// Insert one explicitly named capability. Duplicate identities fail.
    pub fn insert(mut self, member: Specialist) -> Result<Self> {
        if self.0.len() >= CATALOG
            || self.0.contains_key(&member.spec.name)
            || !matches!(member.target, Target::Fresh(_))
        {
            return Err(Error::Conflict("invalid or duplicate specialist"));
        }
        self.0.insert(member.spec.name.clone(), member);
        Ok(self)
    }
    fn selected(&self, names: &[&str]) -> Result<Vec<&Specialist>> {
        if names.is_empty() || names.len() > CATALOG {
            return Err(Error::Limit("expected 1..256 specialists"));
        }
        let mut members = names
            .iter()
            .map(|name| {
                self.0
                    .get(*name)
                    .ok_or(Error::Denied("specialist not selected"))
            })
            .collect::<Result<Vec<_>>>()?;
        members.sort_unstable_by(|a, b| a.spec.name.cmp(&b.spec.name));
        if members
            .windows(2)
            .any(|pair| pair[0].spec.name == pair[1].spec.name)
        {
            return Err(Error::Conflict("invalid or duplicate specialist"));
        }
        Ok(members)
    }
    fn snapshot(members: Vec<&Specialist>) -> Self {
        Self(
            members
                .into_iter()
                .map(|m| (m.spec.name.clone(), m.clone()))
                .collect(),
        )
    }
    pub fn select(&self, names: &[&str]) -> Result<Self> {
        Ok(Self::snapshot(self.selected(names)?))
    }
    /// Rank only the exact authorized set. Higher scores win; ties use the
    /// original name. Omit the Tool on no matches. The scorer is local and
    /// effect-free; it receives only public metadata, never a live Agent.
    pub fn ranked(
        &self,
        allowed: &[&str],
        limit: usize,
        mut score: impl FnMut(&str, &str) -> Option<u32>,
    ) -> Result<Self> {
        // Validate the complete set before scoring. Clone schemas and pins
        // only for winners, not for every candidate in a large catalog.
        let ranked = Self::top(self.selected(allowed)?, limit, |member| {
            score(&member.spec.name, &member.spec.description)
        })?;
        Ok(Self::snapshot(ranked))
    }

    fn top<'a, T: 'a>(
        members: impl IntoIterator<Item = &'a T>,
        limit: usize,
        mut score: impl FnMut(&T) -> Option<u32>,
    ) -> Result<Vec<&'a T>> {
        if !(1..=OFFER).contains(&limit) {
            return Err(Error::Limit("expected 1..32 ranked specialists"));
        }
        let mut ranked = Vec::with_capacity(limit);
        for member in members {
            if let Some(value) = score(member) {
                let pos = ranked.partition_point(|&(other, _)| other >= value);
                if pos < limit {
                    if ranked.len() == limit {
                        ranked.pop();
                    }
                    ranked.insert(pos, (value, member));
                }
            }
        }
        Ok(ranked.into_iter().map(|(_, member)| member).collect())
    }

    /// A separate, explicitly granted metadata Read. No member becomes
    /// callable: offer a later selection through `as_tool` or named Tools.
    /// This Read never keeps a worker lane or a Tool issuer alive. Retiring
    /// either invalidates the affected result rather than granting a fallback.
    pub fn search_tool(
        &self,
        allowed: &[&str],
        name: &str,
        description: &str,
        limit: usize,
    ) -> Result<impl Tool> {
        if !(1..=OFFER).contains(&limit) {
            return Err(Error::Limit("expected 1..32 ranked specialists"));
        }
        let members = self
            .selected(allowed)?
            .into_iter()
            .map(Listing::new)
            .collect::<Result<_>>()?;
        Ok(Search {
            members,
            limit,
            spec: ToolSpec {
                name: name.into(),
                description: description.into(),
                effect: ToolEffect::Read,
                parameters: json!({"type":"object","properties":{"query":{"type":"string","minLength":1,"maxLength":128}},"required":["query"],"additionalProperties":false}),
            },
        })
    }

    /// The compact catalog accepts only the common task input. Use
    /// AgentBuilder::tools for named members with individual argument schemas.
    pub fn as_tool(self) -> Result<Specialist> {
        let placed = self.0.values().any(|s| !s.placements.is_empty());
        if self.0.is_empty()
            || self.0.len() > OFFER
            || self
                .0
                .values()
                .any(|s| s.input.is_some() || s.placements.is_empty() == placed)
        {
            return Err(Error::Unavailable(
                "catalog requires named text-task specialists",
            ));
        }
        let mut description = String::from("Delegate one task:");
        for (name, s) in &self.0 {
            description.push_str(&format!("\n{name}: {}", s.spec.description));
            if description.len() > 8192 {
                return Err(Error::Limit("catalog description exceeds Tool budget"));
            }
        }
        let parameters = json!({"type":"object","properties":{"agent":{"type":"string","enum":self.0.keys().collect::<Vec<_>>()},"task":{"type":"string","minLength":1}},"required":["agent","task"],"additionalProperties":false});
        Specialist::new(
            "delegate",
            &description,
            Target::Catalog(Arc::new(self.0)),
            parameters,
        )
    }
}
impl IntoIterator for Agents {
    type Item = Specialist;
    type IntoIter = std::collections::btree_map::IntoValues<String, Specialist>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_values()
    }
}

#[derive(serde::Serialize)]
struct Listing {
    description: String,
    name: String,
    #[serde(skip)]
    grants: Vec<CapturedToolGrant>,
    #[serde(skip)]
    placements: Vec<Weak<Placement>>,
}
impl Listing {
    fn new(member: &Specialist) -> Result<Self> {
        let Target::Fresh(recipe) = &member.target else {
            return Err(UNAVAILABLE);
        };
        Ok(Self {
            description: member.spec.description.clone(),
            name: member.spec.name.clone(),
            grants: recipe.grants.clone(),
            placements: member.placements.iter().map(Arc::downgrade).collect(),
        })
    }
    fn check(&self) -> Result<()> {
        for place in &self.placements {
            place.upgrade().ok_or(UNAVAILABLE)?.authorize()?;
        }
        self.grants
            .iter()
            .try_for_each(CapturedToolGrant::revalidate)
    }
}

struct Search {
    members: Vec<Listing>,
    limit: usize,
    spec: ToolSpec,
}

impl Tool for Search {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }
    fn validate(&self, args: &Value) -> Result<()> {
        if args.as_object().is_some_and(|o| o.len() == 1)
            && args["query"]
                .as_str()
                .is_some_and(|q| !q.trim().is_empty() && q.len() <= 128)
        {
            Ok(())
        } else {
            Err(ARGUMENTS)
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            ctx.check_cancellation()?;
            self.validate(args)?;
            let query = args["query"].as_str().ok_or(ARGUMENTS)?.trim();
            let ranked = Agents::top(&self.members, self.limit, |s| {
                if s.name == query {
                    Some(3)
                } else if s.name.contains(query) {
                    Some(2)
                } else if s.description.contains(query) {
                    Some(1)
                } else {
                    None
                }
            })?;
            for member in &ranked {
                member.check()?;
            }
            let output = ToolOutput::text(serde_json::to_string(&ranked).map_err(|_| UNAVAILABLE)?);
            output.require_exact(ctx.result_budget_bytes)?;
            ctx.check_cancellation()?;
            Ok(output)
        })
    }
}
