//! Opt in with `--test sandbox_repository -- --ignored` on a Linux worker with user namespaces.
//! Set AW_TEST_BWRAP and AW_TEST_BASH to the launcher and shell. AW_TEST_RUNTIME_DIRS is a
//! colon-separated list of their payload runtime mounts (the Bash directory and its loader/libs).
#![cfg(target_os = "linux")]

use aw_process::{Process, SpawnOptions};
use aw_tools::{
    filesystem::runner::ProcessExit,
    sandbox::SandboxPolicy,
    sandbox_linux::{BwrapPlan, RuntimeDirectory},
};
use std::{
    env, fs, net::TcpListener, os::unix::fs::DirBuilderExt, path::PathBuf, process::Command,
    time::Duration,
};

struct Workspace(PathBuf);

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
#[ignore = "requires Bubblewrap, payload runtime directories and working user namespaces/mounts"]
async fn sandbox_repository() {
    let launcher =
        fs::canonicalize(env::var_os("AW_TEST_BWRAP").expect("set AW_TEST_BWRAP")).unwrap();
    let bash = fs::canonicalize(env::var_os("AW_TEST_BASH").expect("set AW_TEST_BASH")).unwrap();
    let dirs = env::var_os("AW_TEST_RUNTIME_DIRS").expect("set AW_TEST_RUNTIME_DIRS");
    let mounts: Vec<_> = env::split_paths(&dirs)
        .map(|dest| (fs::canonicalize(&dest).expect("runtime directory"), dest))
        .collect();
    let runtime: Vec<_> = mounts
        .iter()
        .map(|(source, destination)| RuntimeDirectory {
            source,
            destination,
        })
        .collect();

    // A listening host port and the same Bash builtin establish a positive TCP control.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let probe = Command::new(&bash)
        .env_clear()
        .args([
            "--noprofile",
            "--norc",
            "-c",
            r#": >"/dev/tcp/127.0.0.1/$1""#,
            "probe",
            &port,
        ])
        .output()
        .unwrap();
    assert!(
        probe.status.success(),
        "host TCP control: {} {}",
        probe.status,
        String::from_utf8_lossy(&probe.stderr)
    );

    listener.set_nonblocking(true).unwrap();
    listener.accept().expect("Bash reached the host listener");

    let path = fs::canonicalize(env::temp_dir())
        .unwrap()
        .join(format!("aw-sandbox-repo-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    let workspace = Workspace(path);
    let root = workspace.0.join("repo");
    fs::create_dir(&root).unwrap();
    let host_only = workspace.0.join("host-only");
    fs::write(&host_only, "private\n").unwrap();
    let build = root.join("build");
    fs::create_dir(&build).unwrap();
    fs::write(
        root.join("add.sh"),
        "add() { printf '%s' \"$(( $1 + $2 ))\"; }\n",
    )
    .unwrap();
    fs::write(root.join("expected"), "42\n").unwrap();
    fs::write(root.join("test.sh"), r#"set -eu
source ./add.sh
actual=$(add 19 23)
[[ $actual == "$(<expected)" ]]
if (printf changed > expected) 2>/dev/null; then echo 'unexpected write outside build' >&2; exit 2; fi
if [[ -e $2 ]] || (printf changed > "$2") 2>/dev/null; then echo 'unexpected host file access' >&2; exit 4; fi
if (: >"/dev/tcp/127.0.0.1/$1") 2>/dev/null; then echo 'unexpected connection to host loopback' >&2; exit 3; fi
printf '%s\n' "$actual" >build/result
echo 'addition test passed'
"#).unwrap();

    let policy = SandboxPolicy {
        root: &root,
        network: false,
        writable_roots: &[&build],
        allow_root_write: false,
    }
    .validate()
    .unwrap();
    let args = [
        "--noprofile".into(),
        "--norc".into(),
        "test.sh".into(),
        port.into(),
        host_only.as_os_str().to_owned(),
    ];
    let command = BwrapPlan::prepare(&launcher, &policy, &runtime, &bash, &args)
        .expect("prepare pinned launcher and runtime")
        .command();
    let result = Process::spawn(command.into(), SpawnOptions::default())
        .await
        .expect("spawn sandbox via Process")
        .wait(std::future::pending(), Duration::from_secs(10))
        .await;
    assert_eq!(
        result.terminal.exit,
        ProcessExit::Code(0),
        "{}: {}",
        result.terminal.status_detail(),
        String::from_utf8_lossy(&result.output.stderr.head)
    );
    assert_eq!(result.terminal.stop_reason(), None);
    assert!(result.terminal.output.complete());
    assert_eq!(result.output.stdout.head, b"addition test passed\n");
    assert_eq!(fs::read(build.join("result")).unwrap(), b"42\n");
    assert_eq!(fs::read(root.join("expected")).unwrap(), b"42\n");
    assert_eq!(fs::read(host_only).unwrap(), b"private\n");
}
