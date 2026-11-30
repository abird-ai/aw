//! Transport-neutral pages over exposed Job roots. A cursor conveys no authority.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobListRequest {
    pub cursor: Option<String>,
    pub limit: usize,
    pub authority_fingerprint: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobListItem {
    pub reference: String,
    /// Cursor that resumes strictly after this exact root.
    pub after_cursor: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobListPage {
    pub items: Vec<JobListItem>,
    /// Present only when additional roots exist after the returned page.
    pub next_cursor: Option<String>,
}

/// List exposes lifecycle only, not the child's title, queue, history or output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentChildStatus {
    pub canonical_ref: String,
    pub lifecycle: AgentChildLifecycle,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentChildLifecycle {
    Open,
    Closing,
    Closed,
}

/// Maximum delegated edges from a selected Agent (the root is depth zero).
pub const MAX_AGENT_TREE_DEPTH: usize = 8;

/// One Store-selected position in the pre-order Agent work tree. The path
/// excludes the selected root and ends at the returned Agent or finite owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentTreeItem {
    pub reference: String,
    pub path: Vec<String>,
    pub status: Option<AgentChildStatus>,
    pub after_cursor: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentTreePage {
    pub items: Vec<AgentTreeItem>,
    pub lookahead: Option<AgentTreeItem>,
    /// Inclusive resume revisited its exact finite publication. False if an
    /// ancestor became hidden and the Store pruned the queued subtree.
    pub replayed: bool,
    pub proof: [u8; 32],
}

/// Store-to-host page. Lookahead authorizes a continuation, never an output row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentChildrenPage {
    pub page: JobListPage,
    pub statuses: Vec<AgentChildStatus>,
    pub lookahead_agent: Option<String>,
    /// Routed reads check the continuation's first finite publication on its original host.
    pub lookahead_finite: Option<String>,
    pub proof: [u8; 32],
}
