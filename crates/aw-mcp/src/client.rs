//! One explicitly selected peer. A permission to resolve data is not a
//! model grant, and retrieved content never becomes a system instruction.
use super::*;
use std::sync::atomic::AtomicU64;

pub struct Mcp {
    server: String,
    options: Options,
    prompts: Vec<String>,
    resources: Vec<String>,
    templates: Vec<String>,
}
impl Mcp {
    pub fn http(server: &str, url: &str) -> Self {
        Self {
            server: server.into(),
            options: Options {
                http: vec![format!("{server}={url}")],
                ..Default::default()
            },
            prompts: Vec::new(),
            resources: Vec::new(),
            templates: Vec::new(),
        }
    }
    /// Also supports an explicit stdio executable, bearer environment
    /// reference and CA selection through the existing validated options.
    pub fn from_options(options: Options) -> Result<Self> {
        let (endpoints, _) = options.parsed()?;
        let [spec] = endpoints.as_slice() else {
            return Err(Error::Denied("select exactly one MCP server"));
        };
        if options.execution_site.is_some() {
            return Err(Error::Denied("execution sites require the remote bridge"));
        }
        Ok(Self {
            server: spec.id().to_owned(),
            options,
            prompts: Vec::new(),
            resources: Vec::new(),
            templates: Vec::new(),
        })
    }
    pub fn allow_tools<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        let left = 33usize.saturating_sub(self.options.allow.len());
        self.options.allow.extend(
            names
                .into_iter()
                .take(left)
                .map(|name| format!("{}:{name}", self.server)),
        );
        self
    }
    pub fn allow_prompts<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        self.prompts.extend(
            names
                .into_iter()
                .take(129usize.saturating_sub(self.prompts.len()))
                .map(str::to_owned),
        );
        self
    }
    /// Select advertised templates by name. Expansion never grants a URI:
    /// every concrete read still needs its own `allow_resources` entry.
    pub fn allow_templates<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        self.templates.extend(
            names
                .into_iter()
                .take(129usize.saturating_sub(self.templates.len()))
                .map(str::to_owned),
        );
        self
    }
    /// Exact URI reads by the host, never automatic Agent Tool installation.
    pub fn allow_resources<'a>(mut self, uris: impl IntoIterator<Item = &'a str>) -> Self {
        self.resources.extend(
            uris.into_iter()
                .take(17usize.saturating_sub(self.resources.len()))
                .map(str::to_owned),
        );
        self
    }
    pub async fn connect(self) -> Result<Connected> {
        self.connect_in(None).await
    }
    pub async fn connect_in(
        self,
        domain: Option<&aw_resources::ResourceDomain>,
    ) -> Result<Connected> {
        let Self {
            server,
            options,
            prompts,
            resources,
            templates,
        } = self;
        let (endpoints, grants) = options.parsed()?;
        let [spec] = endpoints.as_slice() else {
            return Err(Error::Denied("select exactly one MCP server"));
        };
        if server != spec.id() || grants.len() > 32 || resources.len() > 16 {
            return Err(Error::Denied("invalid MCP selection"));
        }
        let named = |names: Vec<String>| -> Result<BTreeSet<String>> {
            let mut set = BTreeSet::new();
            for name in names {
                if set.len() >= 128 || !label(&name, 64) || !set.insert(name) {
                    return Err(Error::Denied("invalid or duplicate MCP selection"));
                }
            }
            Ok(set)
        };
        let prompts = named(prompts)?;
        let templates = named(templates)?;
        let mut uris = BTreeSet::new();
        for uri in resources {
            resources::valid_uri(&uri)?;
            if !uris.insert(uri) {
                return Err(Error::Denied("duplicate resource selection"));
            }
        }
        let resource_access = !uris.is_empty() || !templates.is_empty();
        let source = ToolSource::new(SourceKind::Mcp, server, epoch()?)?;
        let conn = connect_in(spec, domain).await?;
        let prompt_revision = conn.revisions.prompts.load(Ordering::Acquire);
        let resource_revision = conn.revisions.resources.load(Ordering::Acquire);
        let tools = if grants.is_empty() && options.resource_allow.is_empty() {
            resources::subscribe_authorized(
                &conn,
                false,
                &BTreeSet::new(),
                !prompts.is_empty(),
                resource_access,
            )
            .await?;
            PreparedTools::default()
        } else {
            let mut selection = Preparation::new(&options, grants);
            selection
                .discover(&source, conn.clone(), !prompts.is_empty(), resource_access)
                .await?;
            selection.finish()?
        };
        Ok(Connected {
            source,
            prompt_revision,
            resource_revision,
            conn,
            tools,
            prompts,
            templates,
            resources: uris,
        })
    }
}

pub struct Connected {
    source: ToolSource,
    prompt_revision: u64,
    resource_revision: u64,
    conn: Arc<Connection>,
    tools: PreparedTools,
    prompts: BTreeSet<String>,
    resources: BTreeSet<String>,
    templates: BTreeSet<String>,
}
impl Connected {
    /// Clones keep this exact connection and source epoch, not a reconnect recipe.
    pub fn tools(&self) -> &PreparedTools {
        &self.tools
    }
    pub fn prompts(&self) -> Prompts<'_> {
        Prompts(self)
    }
    pub fn resources(&self) -> Resources<'_> {
        Resources(self)
    }
    /// Host-minted identity shared with the selected Tools, not a grant.
    pub fn source(&self) -> &ToolSource {
        &self.source
    }
    /// Retire this selection, including previously installed Tool handles.
    pub fn revoke(&self) {
        self.conn.revisions.invalidate_all();
    }
    async fn data(&self, action: DataAction) -> Result<PinnedData<'_>> {
        let (current, revision) = match action {
            DataAction::Prompts | DataAction::Prompt { .. } => {
                (&self.conn.revisions.prompts, self.prompt_revision)
            }
            DataAction::Watch { .. } => return Err(Error::Denied("not an MCP data read")),
            _ => (&self.conn.revisions.resources, self.resource_revision),
        };
        let rows = resources::inspect_connected(
            &self.conn,
            &self.source.id,
            &action,
            Some((revision, &self.resources)),
        )
        .await?;
        Ok(PinnedData {
            source: &self.source,
            current,
            revision,
            rows,
        })
    }
}

/// One bounded response for delayed host review, not a grant for model
/// disclosure. The revision identifies a selection, not a version of the
/// remote bytes. Never refetch to repair an expired selection.
pub struct PinnedData<'a> {
    source: &'a ToolSource,
    current: &'a AtomicU64,
    revision: u64,
    rows: Vec<DataRow>,
}
impl PinnedData<'_> {
    pub fn source(&self) -> &ToolSource {
        self.source
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    fn check(&self) -> Result<()> {
        if self.current.load(Ordering::Acquire) != self.revision {
            return Err(Error::Denied("MCP data selection expired"));
        }
        Ok(())
    }
    pub fn rows(&self) -> Result<&[DataRow]> {
        self.check()?;
        Ok(&self.rows)
    }
    /// Recheck before and after a local, effect-free projection. Retain
    /// ordering, roles and source for review; never synthesize history.
    pub fn project<T>(&self, map: impl FnOnce(&ToolSource, &[DataRow]) -> Result<T>) -> Result<T> {
        let value = map(self.source, self.rows()?)?;
        self.check()?;
        Ok(value)
    }
}
pub struct Prompts<'a>(&'a Connected);
impl<'a> Prompts<'a> {
    pub async fn list(&self) -> Result<Vec<DataRow>> {
        if self.0.prompts.is_empty() {
            return Err(Error::Denied("no MCP prompts selected"));
        }
        let mut rows = self.0.data(DataAction::Prompts).await?.rows;
        rows.retain(|row| self.0.prompts.contains(&row.name));
        Ok(rows)
    }
    pub fn get(&self, name: &str) -> Result<PromptRequest<'a>> {
        if self.0.conn.revisions.prompts.load(Ordering::Acquire) != self.0.prompt_revision {
            return Err(Error::Denied("MCP prompt selection expired"));
        }
        let name = self
            .0
            .prompts
            .get(name)
            .ok_or(Error::Denied("MCP prompt not selected"))?;
        Ok(DataRequest {
            kind: RequestKind::Prompt,
            client: self.0,
            name,
            args: Vec::new(),
        })
    }
}
pub type PromptRequest<'a> = DataRequest<'a>;
enum RequestKind {
    Prompt,
    Template,
}
pub struct DataRequest<'a> {
    kind: RequestKind,
    client: &'a Connected,
    name: &'a str,
    args: Vec<String>,
}
impl<'a> DataRequest<'a> {
    pub fn arg(mut self, key: &str, value: &str) -> Result<Self> {
        if self.args.len() >= 16
            || !label(key, 64)
            || value.len() > 2048
            || value.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid MCP data argument"));
        }
        self.args.push(format!("{key}={value}"));
        Ok(self)
    }
    pub async fn resolve(self) -> Result<Vec<DataRow>> {
        Ok(self.resolve_pinned().await?.rows)
    }
    pub async fn resolve_pinned(self) -> Result<PinnedData<'a>> {
        let server = self.client.source.id.clone();
        let name = self.name.to_owned();
        let args = self.args;
        let action = match self.kind {
            RequestKind::Prompt => DataAction::Prompt { server, name, args },
            RequestKind::Template => DataAction::ReadTemplate { server, name, args },
        };
        self.client.data(action).await
    }
}
pub struct Resources<'a>(&'a Connected);
impl<'a> Resources<'a> {
    pub async fn templates(&self) -> Result<Vec<DataRow>> {
        if self.0.templates.is_empty() {
            return Err(Error::Denied("no MCP templates selected"));
        }
        let mut rows = self.0.data(DataAction::Templates).await?.rows;
        rows.retain(|row| self.0.templates.contains(&row.name));
        Ok(rows)
    }
    pub fn template(&self, name: &str) -> Result<DataRequest<'a>> {
        if self.0.conn.revisions.resources.load(Ordering::Acquire) != self.0.resource_revision {
            return Err(Error::Denied("MCP resource selection expired"));
        }
        let name = self
            .0
            .templates
            .get(name)
            .ok_or(Error::Denied("MCP template not selected"))?;
        Ok(DataRequest {
            client: self.0,
            name,
            args: Vec::new(),
            kind: RequestKind::Template,
        })
    }
    pub async fn list(&self) -> Result<Vec<DataRow>> {
        if self.0.resources.is_empty() {
            return Err(Error::Denied("no MCP resources selected"));
        }
        let mut rows = self.0.data(DataAction::Resources).await?.rows;
        rows.retain(|row| {
            row.uri
                .as_ref()
                .is_some_and(|uri| self.0.resources.contains(uri))
        });
        Ok(rows)
    }
    pub async fn read(&self, uri: &str) -> Result<Vec<DataRow>> {
        Ok(self.read_pinned(uri).await?.rows)
    }
    pub async fn read_pinned(&self, uri: &str) -> Result<PinnedData<'a>> {
        if !self.0.resources.contains(uri) {
            return Err(Error::Denied("MCP resource not selected"));
        }
        self.0
            .data(DataAction::Read {
                server: self.0.source.id.clone(),
                uri: uri.into(),
            })
            .await
    }
}
