//! Real Process and Graph constructors bound to the same attached Rust and MCP host.
use super::*;
use attached_control::{attach, AttachedClient};
use aw_control::{
    AgentRef, FiniteJobKind, FiniteJobState, FiniteJobView, FiniteRef, GetJobRequest, JobSnapshot,
    JobSnapshotValue, JobVersion, ListChildrenRequest, OperationKey, OperationView, TurnRef,
};
use aw_mcp::server::{ControlServer, ExportProfile};
use rmcp::{model::ClientConfig, service::RunningService, RoleClient, ServiceExt};

pub(super) struct ShellJobs {
    pub target: JournalAgent,
    pub router: Arc<agent_jobs::Router>,
    pub caller: PrincipalId,
    pub origin: AgentRef,
    service: aw_host::Service,
    pub control: Arc<aw_host::Control<agent_jobs::Router>>,
    pub sdk: AttachedClient,
    pub mcp: RunningService<RoleClient, ClientConfig>,
    serving: tokio::task::JoinHandle<Result<()>>,
    stdio: std::thread::JoinHandle<()>,
}

impl ShellJobs {
    pub async fn open(
        root: &Temp,
        state: &Temp,
        command: &str,
        interactive: bool,
    ) -> (Self, Vec<(FiniteJobView, JobVersion)>) {
        let store = SessionStore::open(&state.0.join("state")).unwrap();
        let caller = PrincipalId::new("local").unwrap();
        let (session, branch) = store
            .create(&caller, "finite control", root.binding())
            .unwrap();
        let binding = store
            .agent_binding(&caller, &session.id, &branch.id)
            .unwrap();
        let origin = AgentRef::new(agent_ref(&binding)).unwrap();
        let (router, control) = bound_control(&store, &caller, &origin);
        let mut tools = LocalToolOptions::new(&root.0, ToolMode::Trusted);
        tools.bash = bash_executable();
        tools.process_input = interactive;
        tools.selected_tools = ["bash", "batch"].map(String::from).into();
        tools.agent_jobs.replace(router.clone()).unwrap();
        let mut target = JournalAgent::publish_bound(
            &store,
            &caller,
            Script::with_calls(vec![]),
            tools,
            binding,
        )
        .await;
        let mut turns = Vec::new();
        // Keep both constructors live while the enclosing Turns finish.
        for (name, args) in [
            (
                "bash",
                json!({"command": command,"interactive":interactive,"background":true,"timeout_secs":30}),
            ),
            (
                "batch",
                json!({"ops":[["bash",{"command":command,"interactive":interactive,"timeout_secs":30}]],"background":true}),
            ),
        ] {
            target.script.then(name, args);
            let turn = target
                .agent
                .prompt("publish a background Job")
                .await
                .unwrap()
                .into_record();
            assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
            turns.push(TurnRef::new(format!("{origin}/t:{}", turn.id)).unwrap());
        }

        router
            .register_live_owner_with_jobs(
                origin.as_str(),
                target.attach_owner(&store),
                None,
                target.agent.tool_binding_authority(),
                Some(&target.runtime),
            )
            .unwrap();
        let (mut sdk, stdio) = attach(control.clone(), &origin).await;
        let (mcp, serving) = connect_mcp(control.clone(), ExportProfile::Work).await;

        let mut jobs = Vec::new();
        for (turn, kind) in turns
            .into_iter()
            .zip([FiniteJobKind::Process, FiniteJobKind::Graph])
        {
            let page = sdk
                .jobs_list(ListChildrenRequest {
                    turn,
                    cursor: None,
                    limit: 2,
                })
                .await
                .unwrap();
            let [job] = page.children.as_slice() else {
                panic!("expected one child: {page:?}")
            };
            let JobSnapshot::Snapshot {
                version,
                value: JobSnapshotValue::Finite { job: before },
            } = sdk.jobs_get(job.clone()).await.unwrap()
            else {
                panic!("expected finite snapshot")
            };
            assert_eq!(before.kind, kind);
            assert_eq!(before.state, FiniteJobState::Running);
            assert!(!before.settled);
            jobs.push((before, version));
        }
        (
            Self {
                target,
                router,
                caller,
                origin,
                service: aw_host::Service::from_store(store),
                control,
                sdk,
                mcp,
                serving,
                stdio,
            },
            jobs,
        )
    }

    /// An attached caller cannot take the current live owner's epoch.
    pub fn stale_jobs(&self) -> (aw_host::service::Jobs<'_>, aw_host::CallContext<'_>) {
        let owner = self.router.host_live_owner(self.origin.as_str()).unwrap();
        let epoch = owner.bound_peer_scope().4;
        let context = aw_host::CallContext::from_trusted_host(
            &self.caller,
            self.origin.as_str(),
            self.origin.project_ref(),
        )
        .unwrap()
        .with_agent_state_writer_epoch(epoch + 1);
        (
            self.service.jobs_with_runtime(Some(self.router.as_ref())),
            context,
        )
    }

    pub async fn settled(&mut self, job: &FiniteRef, version: JobVersion) -> FiniteJobView {
        let mut comparison = GetJobRequest::from(job.clone());
        comparison.after = Some(version);
        comparison.wait_ms = 3_000;
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let snapshot = self.sdk.jobs_get(comparison.clone()).await.unwrap();
                let JobSnapshot::Snapshot {
                    value: JobSnapshotValue::Finite { job },
                    version,
                } = snapshot
                else {
                    panic!("expected progress towards settlement: {snapshot:?}")
                };
                if job.settled {
                    break job;
                }
                comparison.after = Some(version);
            }
        })
        .await
        .expect("finite runner did not settle")
    }

    pub async fn reopen(
        self,
        state: &Temp,
    ) -> (AgentRef, Arc<aw_host::Control<agent_jobs::Router>>) {
        self.mcp.cancel().await.unwrap();
        self.serving.await.unwrap().unwrap();
        drop(self.sdk);
        self.stdio.join().unwrap();
        self.target.slot.clear().unwrap();
        drop(self.router);
        drop(self.service);
        drop(self.control);
        drop(self.target);

        let store = SessionStore::open(&state.0.join("state")).unwrap();
        let (_, control) = bound_control(&store, &self.caller, &self.origin);
        (self.origin, control)
    }

    pub async fn assert_reopened(self, state: &Temp, receipts: Vec<(OperationKey, OperationView)>) {
        let (origin, control) = self.reopen(state).await;
        let (mut sdk, stdio) = attach(control, &origin).await;
        for (key, receipt) in receipts {
            let recovered = sdk.operation(&key).await.unwrap();
            assert_eq!(recovered.operation_key, key);
            assert_eq!(recovered.operation, Some(receipt));
        }
        drop(sdk);
        stdio.join().unwrap();
    }
}

pub(super) async fn connect_mcp(
    control: Arc<aw_host::Control<agent_jobs::Router>>,
    profile: ExportProfile,
) -> (
    RunningService<RoleClient, ClientConfig>,
    tokio::task::JoinHandle<Result<()>>,
) {
    let (client_io, server_io) = tokio::io::duplex(65_536);
    let (reader, writer) = tokio::io::split(server_io);
    let serving = tokio::spawn(
        ControlServer::with_profile(control, profile)
            .unwrap()
            .serve(reader, writer),
    );
    let mcp = rmcp::model::ClientConfig::new(
        Default::default(),
        rmcp::model::Implementation::new("finite-control", "1"),
    )
    .serve(client_io)
    .await
    .unwrap();

    (mcp, serving)
}

fn bound_control(
    store: &SessionStore,
    caller: &PrincipalId,
    origin: &AgentRef,
) -> (
    Arc<agent_jobs::Router>,
    Arc<aw_host::Control<agent_jobs::Router>>,
) {
    let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 8).unwrap());
    let control = aw_host::Control::new(
        aw_host::Service::from_store(store.clone()),
        caller.clone(),
        origin.as_str().to_owned(),
        origin.project_ref().to_owned(),
        router.clone(),
    )
    .unwrap();
    (router, Arc::new(control))
}
