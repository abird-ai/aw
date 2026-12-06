use super::*;
use rmcp::model::{
    CacheScope, ErrorCode, ErrorData, PaginatedRequestParams, ReadResourceRequestParams,
    ReadResourceResponse, Resource, ResourceContents, ResultType,
};

const AGENT: &str = "aw://origin/agent";
const JOB: &str = "aw://origin/job";
const VERSIONS: [ProtocolVersion; 2] =
    [ProtocolVersion::V_2026_07_28, ProtocolVersion::V_2025_11_25];

impl Connection {
    fn admitted(&self) -> usize {
        self.admissions.load(Ordering::SeqCst)
    }

    fn assert_result_fields(
        &self,
        ty: Option<ResultType>,
        ttl: Option<u64>,
        scope: Option<CacheScope>,
    ) {
        let version = &self.client.peer_info().unwrap().protocol_version;
        let expected = if *version == ProtocolVersion::V_2026_07_28 {
            (
                Some(ResultType::COMPLETE),
                Some(0),
                Some(CacheScope::Private),
            )
        } else {
            (None, None, None)
        };
        assert_eq!((ty, ttl, scope), expected, "{version}");
    }

    async fn catalog(&self, expected: &[&str]) -> Vec<Resource> {
        let before = self.admitted();
        let info = self.client.peer_info().unwrap();
        let caps = info.capabilities.resources.as_ref().unwrap();
        assert!(!caps.subscribe.unwrap_or(false));
        assert!(!caps.list_changed.unwrap_or(false));
        let templates = self.client.list_resource_templates(None).await.unwrap();
        assert!(templates.resource_templates.is_empty() && templates.next_cursor.is_none());
        self.assert_result_fields(
            templates.result_type,
            templates.ttl_ms,
            templates.cache_scope,
        );
        let list = self.client.list_resources(None).await.unwrap();
        assert!(list.next_cursor.is_none());
        self.assert_result_fields(list.result_type, list.ttl_ms, list.cache_scope);
        let mut descriptors = list.resources;
        descriptors.sort_by(|a, b| a.uri.cmp(&b.uri));
        let uris: Vec<_> = descriptors.iter().map(|d| d.uri.as_str()).collect();
        assert_eq!(uris, expected);
        // AW's outbound resource client accepts bounded identifier labels, not dotted method names.
        for item in &descriptors {
            let name = match item.uri.as_str() {
                AGENT => "aw_agents_get",
                JOB => "aw_jobs_get",
                _ => unreachable!(),
            };
            assert_eq!(item.name, name);
            assert_eq!(item.mime_type.as_deref(), Some("application/json"));
        }
        assert_eq!(self.admitted(), before, "listing is not an AW read");
        descriptors
    }

    async fn read_equivalent(&self, uri: &str, tool: &'static str, agent: &str) -> Value {
        let before = self.admitted();
        let response = self
            .client
            .read_resource_once(ReadResourceRequestParams::new(uri))
            .await
            .unwrap();
        assert_eq!(self.admitted(), before + 1, "read must enter Control");
        let ReadResourceResponse::Complete(result) = response else {
            panic!("expected complete resource")
        };
        self.assert_result_fields(result.result_type, result.ttl_ms, result.cache_scope);
        let [ResourceContents::TextResourceContents {
            uri: returned,
            text,
            mime_type,
            ..
        }] = &result.contents[..]
        else {
            panic!("expected one JSON text resource")
        };
        assert_eq!(returned, uri);
        assert_eq!(mime_type.as_deref(), Some("application/json"));
        let value: Value = serde_json::from_str(text).unwrap();
        let args = if uri == JOB {
            json!({"ref": agent})
        } else {
            json!({"agent_ref": agent})
        };
        let expected = complete(
            self.client
                .call_tool_once(
                    CallToolRequestParams::new(tool)
                        .with_arguments(args.as_object().unwrap().clone()),
                )
                .await
                .unwrap(),
        );
        assert_eq!(value, expected);
        value
    }

    async fn read_error(&self, request: ReadResourceRequestParams, code: ErrorCode) -> ErrorData {
        let err = self.client.read_resource_once(request).await.unwrap_err();
        let ServiceError::McpError(data) = err else {
            panic!("expected MCP error, got {err:?}")
        };
        assert_eq!(data.code, code);
        assert!(data.data.is_none(), "error carried resource data: {data:?}");
        data
    }
}

#[tokio::test]
async fn inspect_agent_read_is_current_and_loses_access_on_view_revocation() {
    for version in VERSIONS {
        let missing = if version == ProtocolVersion::V_2025_11_25 {
            ErrorCode::RESOURCE_NOT_FOUND
        } else {
            ErrorCode::INVALID_PARAMS // SEP-2164
        };
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:resource-owner").unwrap();
        let viewer = PrincipalId::new("internal:fixture:resource-viewer").unwrap();
        let (binding, origin) = create_origin(&store, &owner, "Private initial title");
        let agent = &origin.canonical_ref;
        let set_view = |permissions, rev| {
            store
                .set_agent_collaboration_access(
                    &owner,
                    &binding.session_id,
                    &binding.branch_id,
                    &viewer,
                    permissions,
                    rev,
                )
                .unwrap()
        };
        let rev = set_view(
            aw_store::SessionParticipationPermissions::VIEW_ONLY,
            origin.rev,
        );
        let conn = connect(&store, &viewer, &origin, ExportProfile::Inspect, version).await;
        let descriptors = conn.catalog(&[AGENT, JOB]).await;
        let before = conn.admitted();
        let cursor = Some(PaginatedRequestParams::default().with_cursor(Some("unissued".into())));
        for err in [
            conn.client
                .list_resources(cursor.clone())
                .await
                .unwrap_err(),
            conn.client
                .list_resource_templates(cursor)
                .await
                .unwrap_err(),
        ] {
            assert!(
                matches!(err, ServiceError::McpError(ref data) if data.code == ErrorCode::INVALID_PARAMS),
                "{err:?}"
            );
        }
        let unknown = conn
            .read_error(
                ReadResourceRequestParams::new("aw://origin/agent?other=1"),
                missing,
            )
            .await;
        assert_eq!(
            conn.read_error(
                ReadResourceRequestParams::new("aw://origin/unknown"),
                missing
            )
            .await,
            unknown
        );
        for continued in [
            ReadResourceRequestParams::new(AGENT).with_input_responses(Default::default()),
            ReadResourceRequestParams::new(AGENT).with_request_state("unissued"),
        ] {
            conn.read_error(continued, ErrorCode::INVALID_PARAMS).await;
        }
        assert_eq!(
            conn.admitted(),
            before,
            "cursors and disabled/unknown/continued reads must not dispatch"
        );

        let view: aw_control::AgentView =
            serde_json::from_value(conn.read_equivalent(AGENT, "aw_agents_get", agent).await)
                .unwrap();
        assert_eq!(view.agent_ref.as_str(), agent);
        assert_eq!(view.title, origin.title);
        assert_eq!(view.revision.get(), rev);
        assert!(view.permissions.view && !view.permissions.manage);
        let edited = store
            .agent_edit(&owner, agent, rev, "Private edited title")
            .unwrap();
        let view: aw_control::AgentView =
            serde_json::from_value(conn.read_equivalent(AGENT, "aw_agents_get", agent).await)
                .unwrap();
        assert_eq!(view.title, edited.title);
        assert_eq!(view.revision.get(), edited.rev);
        assert!(edited.rev > rev);

        set_view(Default::default(), edited.rev);
        assert!(matches!(
            store.agent_get(&viewer, agent),
            Err(aw::Error::Denied(_))
        ));
        assert_eq!(conn.catalog(&[AGENT, JOB]).await, descriptors);
        let before = conn.admitted();
        assert_eq!(
            conn.read_error(ReadResourceRequestParams::new(AGENT), missing)
                .await,
            unknown
        );
        assert_eq!(conn.admitted(), before + 1, "revoked read must reauthorize");
        conn.close().await;
    }
}

struct PrivateDir(std::path::PathBuf);
impl PrivateDir {
    fn new() -> Self {
        Self(crate::test_support::temp_dir("mcp-origin-resources"))
    }
}
impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn inspect_binding_is_available_with_custody_and_catalog_is_caller_independent() {
    let dir = PrivateDir::new();
    let store = SessionStore::open(&dir.0).unwrap();
    let mut previous = None;
    for (principal, title) in [
        ("internal:fixture:first", "First private title"),
        ("internal:fixture:second", "Second private title"),
    ] {
        let caller = PrincipalId::new(principal).unwrap();
        let (_, origin) = create_origin(&store, &caller, title);
        for version in VERSIONS {
            let conn = connect(&store, &caller, &origin, ExportProfile::Inspect, version).await;
            let descriptors = conn.catalog(&[AGENT, JOB]).await;
            if let Some(prior) = previous.replace(descriptors.clone()) {
                assert_eq!(descriptors, prior);
            }
            let value = conn
                .read_equivalent(JOB, "aw_jobs_get", &origin.canonical_ref)
                .await;
            assert_eq!(value["value"]["agent"]["agent_ref"], origin.canonical_ref);
            assert_eq!(
                value["value"]["selected_harness"],
                json!({"status":"unbound"})
            );
            conn.close().await;
        }
    }
}

#[tokio::test]
async fn authoring_neither_advertises_resources_nor_serves_guessed_uris() {
    let dir = PrivateDir::new();
    let store = SessionStore::open(&dir.0).unwrap();
    let caller = PrincipalId::new("internal:fixture:authoring").unwrap();
    let (_, origin) = create_origin(&store, &caller, "Authoring origin");
    for version in VERSIONS {
        let conn = connect(&store, &caller, &origin, ExportProfile::Authoring, version).await;
        assert!(conn
            .client
            .peer_info()
            .unwrap()
            .capabilities
            .resources
            .is_none());
        let before = conn.admitted();
        let list = conn.client.list_resources(None).await.unwrap();
        assert!(list.resources.is_empty() && list.next_cursor.is_none());
        for uri in [AGENT, JOB] {
            conn.read_error(
                ReadResourceRequestParams::new(uri),
                ErrorCode::METHOD_NOT_FOUND,
            )
            .await;
        }
        assert_eq!(conn.admitted(), before);
        conn.close().await;
    }
}
