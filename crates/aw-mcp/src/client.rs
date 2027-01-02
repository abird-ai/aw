//! One explicitly selected peer. A permission to resolve data is not a
//! model grant, and retrieved content never becomes a system instruction.
use super::*;

pub struct Mcp {
    server: String,
    options: Options,
    prompts: Vec<String>,
    resources: Vec<String>,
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
        } = self;
        let (endpoints, grants) = options.parsed()?;
        let [spec] = endpoints.as_slice() else {
            return Err(Error::Denied("select exactly one MCP server"));
        };
        if server != spec.id() || grants.len() > 32 || prompts.len() > 128 || resources.len() > 16 {
            return Err(Error::Denied("invalid MCP selection"));
        }
        let mut named = BTreeSet::new();
        for prompt in prompts {
            if !label(&prompt, 64) || !named.insert(prompt) {
                return Err(Error::Denied("invalid or duplicate prompt selection"));
            }
        }
        let mut uris = BTreeSet::new();
        for uri in resources {
            resources::valid_uri(&uri)?;
            if !uris.insert(uri) {
                return Err(Error::Denied("duplicate resource selection"));
            }
        }
        let source = ToolSource::new(SourceKind::Mcp, server, epoch()?)?;
        let conn = connect_in(spec, domain).await?;
        let prompt_revision = conn.revisions.prompts.load(Ordering::Acquire);
        let resource_revision = conn.revisions.resources.load(Ordering::Acquire);
        let tools = if grants.is_empty() && options.resource_allow.is_empty() {
            resources::subscribe_authorized(
                &conn,
                false,
                &BTreeSet::new(),
                !named.is_empty(),
                !uris.is_empty(),
            )
            .await?;
            PreparedTools::default()
        } else {
            let mut selection = Preparation::new(&options, grants);
            selection
                .discover(&source, conn.clone(), !named.is_empty(), !uris.is_empty())
                .await?;
            selection.finish()?
        };
        Ok(Connected {
            source,
            prompt_revision,
            resource_revision,
            conn,
            tools,
            prompts: named,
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
    async fn data(&self, action: DataAction, revision: u64) -> Result<Vec<DataRow>> {
        resources::inspect_connected(&self.conn, &self.source.id, &action, Some(revision)).await
    }
}
pub struct Prompts<'a>(&'a Connected);
impl<'a> Prompts<'a> {
    pub async fn list(&self) -> Result<Vec<DataRow>> {
        if self.0.prompts.is_empty() {
            return Err(Error::Denied("no MCP prompts selected"));
        }
        let mut rows = self
            .0
            .data(DataAction::Prompts, self.0.prompt_revision)
            .await?;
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
        Ok(PromptRequest {
            client: self.0,
            name,
            args: Vec::new(),
        })
    }
}
pub struct PromptRequest<'a> {
    client: &'a Connected,
    name: &'a str,
    args: Vec<String>,
}
impl PromptRequest<'_> {
    pub fn arg(mut self, key: &str, value: &str) -> Result<Self> {
        if self.args.len() >= 16
            || !label(key, 64)
            || value.len() > 2048
            || value.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid MCP prompt argument"));
        }
        self.args.push(format!("{key}={value}"));
        Ok(self)
    }
    pub async fn resolve(self) -> Result<Vec<DataRow>> {
        self.client
            .data(
                DataAction::Prompt {
                    server: self.client.source.id.clone(),
                    name: self.name.into(),
                    args: self.args,
                },
                self.client.prompt_revision,
            )
            .await
    }
}
pub struct Resources<'a>(&'a Connected);
impl Resources<'_> {
    pub async fn list(&self) -> Result<Vec<DataRow>> {
        if self.0.resources.is_empty() {
            return Err(Error::Denied("no MCP resources selected"));
        }
        let mut rows = self
            .0
            .data(DataAction::Resources, self.0.resource_revision)
            .await?;
        rows.retain(|row| {
            row.uri
                .as_ref()
                .is_some_and(|uri| self.0.resources.contains(uri))
        });
        Ok(rows)
    }
    pub async fn read(&self, uri: &str) -> Result<Vec<DataRow>> {
        if !self.0.resources.contains(uri) {
            return Err(Error::Denied("MCP resource not selected"));
        }
        self.0
            .data(
                DataAction::Read {
                    server: self.0.source.id.clone(),
                    uri: uri.into(),
                },
                self.0.resource_revision,
            )
            .await
    }
}
