//! Run the separately built Rust consumer against one original native Process over stdio.
use super::*;
use attached_control::Driver;
use aw_control::FiniteJobKind;
use finite_control::ShellJobs;
use tokio::{net::UnixListener, process::Command, time::timeout};

/// Forward stdio to the same owner. Lose the first ACK response after dispatch;
/// interrupt the final saved ACK before dispatch to exercise explicit recovery.
const BRIDGE: &str = r#"
import json, socket, sys
with socket.socket(socket.AF_UNIX) as sock:
    sock.settimeout(10)
    sock.connect(sys.argv[1])
    with sock.makefile("rb") as owner, open(sys.argv[2], "ab") as trace:
        def reply(line):
            sys.stdout.buffer.write(line)
            sys.stdout.buffer.flush()
        reply(owner.readline())
        acks = 0
        for request in sys.stdin.buffer:
            frame = json.loads(request)
            if frame["method"] == "jobs.ack":
                acks += 1
                if sys.argv[3] == "resume" and acks == 2:
                    frame["unsent"] = True
                    trace.write(json.dumps(frame).encode() + b"\n")
                    break
            sock.sendall(request)
            response = owner.readline()
            if not response:
                raise SystemExit("owner disconnected")
            trace.write(request)
            if sys.argv[3] == "drop" and frame["method"] == "jobs.ack":
                break
            reply(response)
"#;

#[tokio::test]
#[ignore = "build the sdk-client copy_finite example, set AW_COPY_FINITE_EXAMPLE to its path; requires Python 3"]
async fn resume_a_binary_copy_after_losing_the_original_ack_reply() {
    let executable = std::env::var_os("AW_COPY_FINITE_EXAMPLE").expect("path to built copy_finite");
    let root = Temp::empty();
    let state = Temp::empty();
    let command = "while [[ ! -e release ]]; do sleep 0.05; done; cat payload";
    let expected: Vec<u8> = (0_u8..=255).cycle().take(32_775).collect();
    std::fs::write(root.0.join("payload"), &expected).unwrap();
    let (mut attached, jobs) = ShellJobs::open(&root, &state, command, false).await;
    std::fs::write(root.0.join("release"), []).unwrap();
    let (process, version) = jobs
        .into_iter()
        .find(|(job, _)| job.kind == FiniteJobKind::Process)
        .unwrap();
    assert!(attached.settled(&process.job_ref, version).await.settled);
    let node = process.node(1).unwrap();

    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&state.0, std::fs::Permissions::from_mode(0o700)).unwrap();
    let socket_path = state.0.join("owner.sock");
    let listener = UnixListener::bind(&socket_path).unwrap();
    let trace = state.0.join("requests");
    let db = state.0.join("copy.sqlite");
    let window = Duration::from_secs(15);
    let origin = attached.origin.clone();
    let copy = |control, phase| {
        let listener = &listener;
        let mut child = Command::new(&executable);
        match phase {
            "resume" => {
                child.args(["--pages", "2"]);
            }
            "retry" => {
                child.arg("--retry-ack");
            }
            _ => {}
        }
        child
            .kill_on_drop(true)
            .arg(&db)
            .args([
                "fixture/local",
                origin.as_str(),
                node.as_str(),
                "stdout",
                "--",
                "python3",
                "-c",
                BRIDGE,
            ])
            .arg(&socket_path)
            .arg(&trace)
            .arg(phase);
        async move {
            let serving = async {
                let (peer, _) = listener.accept().await.unwrap();
                let peer = peer.into_std().unwrap();
                peer.set_nonblocking(false).unwrap();
                peer.set_read_timeout(Some(window)).unwrap();
                peer.set_write_timeout(Some(window)).unwrap();
                tokio::task::spawn_blocking(move || {
                    aw::headless::serve_stdio(
                        &mut Driver(control),
                        peer.try_clone().unwrap(),
                        peer,
                        false,
                    )
                })
                .await
                .unwrap()
                .unwrap();
            };
            let (out, ()) = timeout(window, async { tokio::join!(child.output(), serving) })
                .await
                .expect("consumer and original owner must finish");
            out.unwrap()
        }
    };
    let export = || {
        let mut cmd = Command::new(&executable);
        cmd.kill_on_drop(true).arg("--export").arg(&db);
        async move { timeout(window, cmd.output()).await.unwrap().unwrap() }
    };
    assert!(
        !copy(attached.control.clone(), "drop")
            .await
            .status
            .success(),
        "lost ACK must remain uncertain"
    );
    let incomplete = export().await;
    assert!(!incomplete.status.success() && incomplete.stdout.is_empty());
    let resumed = copy(attached.control.clone(), "resume").await;
    assert!(
        !resumed.status.success(),
        "final saved ACK has not reached the owner"
    );
    let missing = copy(attached.control.clone(), "inspect").await;
    assert!(
        !missing.status.success(),
        "missing receipt requires an explicit same-key retry"
    );
    let retry = copy(attached.control.clone(), "retry").await;
    assert!(
        retry.status.success(),
        "{}",
        String::from_utf8_lossy(&retry.stderr)
    );
    let (_, reopened) = attached.reopen(&state).await;
    let verified = copy(reopened, "verify").await;
    assert!(
        verified.status.success(),
        "{}",
        String::from_utf8_lossy(&verified.stderr)
    );
    let bytes = export().await;
    assert!(
        bytes.status.success(),
        "{}",
        String::from_utf8_lossy(&bytes.stderr)
    );
    assert_eq!(bytes.stdout, expected);

    let trace = std::fs::read_to_string(trace).unwrap();
    let requests: Vec<Value> = trace
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let reads: Vec<_> = requests
        .iter()
        .filter(|r| r["method"] == "jobs.read")
        .map(|r| &r["params"]["offset"])
        .collect();
    assert_eq!(reads, [&json!("0"), &json!("16384"), &json!("32768")]);
    let unsent = requests
        .iter()
        .find(|r| r.get("unsent").is_some())
        .expect("final ACK interrupted before dispatch");
    let acks: Vec<_> = requests
        .iter()
        .filter(|r| r["method"] == "jobs.ack" && r.get("unsent").is_none())
        .collect();
    assert_eq!(acks.len(), 3, "one ACK mutation per copied page");
    assert_eq!(unsent["operation_key"], acks[2]["operation_key"]);
    assert_eq!(unsent["params"], acks[2]["params"]);
    let keys: Vec<_> = acks.iter().map(|r| &r["operation_key"]).collect();
    assert!(keys[0] != keys[1] && keys[1] != keys[2] && keys[0] != keys[2]);
    let lookups: Vec<_> = requests
        .iter()
        .filter(|r| r["method"] == "operations.get")
        .map(|r| &r["params"]["operation_key"])
        .collect();
    assert_eq!(
        lookups.first(),
        keys.first(),
        "resume recovered the first ACK"
    );
    assert_eq!(
        lookups.last(),
        keys.last(),
        "cold reopen recovered the final ACK"
    );
}
