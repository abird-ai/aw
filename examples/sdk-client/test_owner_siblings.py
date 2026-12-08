"""Run ordinary sibling Agents through a shared Tool root and resume a queued child after shutdown."""
import argparse
from contextlib import contextmanager
from http.server import ThreadingHTTPServer
import json
from pathlib import Path
import signal
import subprocess
import tempfile
import threading
import time

from test_owner_copy import Provider, mcp_connection, owner_env, stop_owner, submit_losing_reply, wait_for_socket
from test_owner_resume_run import settled_input, tool, worker_threads


TASKS = {"writer": "Write the shared note.", "reviewer": "Review the change.", "editor": "Summarize the review."}


class SiblingProvider(Provider):
    def respond(self, request, number):
        last = request["messages"][-1]
        if number == 1:
            assert last["role"] == "user" and TASKS["writer"] in last["content"], last
            return self.completion(tool=("write", {"path": "shared.txt", "content": "first draft"}))
        key = {2: "writer", 3: "reviewer", 4: "editor"}[number]
        if key == "writer":
            assert last["role"] == "tool", last
        else:
            assert last["role"] == "user" and TASKS[key] in last["content"], last
        if key == "reviewer":
            assert self.server.gates["writer"][1].is_set(), "reviewer entered while the writer held the root"
        if key in self.server.gates:
            entered, release = self.server.gates[key]
            entered.set()
            assert release.wait(30), f"{key} never released"
        else:
            assert self.server.rearming.is_set(), "editor ran before its original creation was replayed"
        self.completion(answer=f"{key} finished")


def exercise(root, aw, observer, provider):
    env = owner_env(root)
    path = root / "owner.sock"
    workspace = root / "workspace"
    workspace.mkdir()
    args = ["--state-dir", root / "state", "--workspace-directory", workspace, "--tools-root", workspace,
            "--provider-profile", "llama",
            "--model-id", "fixture", "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]
    attach = [aw, "attach", "--server-socket", path]
    mcp = [aw, "mcp", "attach", "--stdio", "--server-socket", path]

    def run(argv, *, denied=None):
        p = subprocess.run(argv, cwd=root, env=env, input=b"", capture_output=True, timeout=10)
        if denied is not None:
            assert p.returncode != 0 and denied in p.stderr, (argv, p.stderr)
        else:
            assert p.returncode == 0, (argv, p.stderr)
        return p.stdout

    @contextmanager
    def foreground(writes, *options):
        tools = ["--tools-mode", "off"] if writes == "none" else ["--tools-mode", "workspace", "--tools-allow", "write"]
        argv = [aw, "agent", *args, *tools, "--server-socket", path, "--server-control", "--server-control-writes", writes, *options]
        with subprocess.Popen(argv, cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
            try:
                wait_for_socket(owner, path)
                yield owner
            finally:
                stop_owner(owner)

    def rust(action, key):
        argv = [observer, path, origin, action, key]
        if action == "--create-agent":
            argv.extend([key, TASKS[key]])
        return json.loads(run(argv))

    def receipt(call, key):
        return tool(call, "aw_operations_get", operation_key=key)["operation"]["value"]

    def pending(created):
        queued = created["initial_input"]
        assert queued["state"] == "pending" and queued.get("turn_id") is None, queued

    receipts = {}
    with foreground("agents.create", "--server-control-create-task", "--server-control-child-turns") as owner:
        origin = run([*attach, "--attach-control-origin"]).decode().strip()
        session = json.loads(run([*attach, "--attach-snapshot"]))["saved"]["session_id"]
        work = [*mcp, origin, "--mcp-profile", "work", "--mcp-writes", "agents.create", "--mcp-create-task"]
        a_entered, a_release = provider.gates["writer"]
        b_entered, b_release = provider.gates["reviewer"]
        try:
            with mcp_connection(work, root, env) as (write, _, _):
                before = worker_threads(owner.pid)
                with mcp_connection(work, root, env) as (_, send, _):
                    receipts["writer"] = submit_losing_reply(
                        send, lambda key: tool(write, "aw_operations_get", operation_key=key),
                        "agents.create", "writer", {"title": "writer", "task": TASKS["writer"]},
                        ready=lambda r: r.get("initial_input"))
                assert a_entered.wait(10), "writer did not reach its follow-up call"
                assert (workspace / "shared.txt").read_text() == "first draft"
                a_worker, = worker_threads(owner.pid) - before

                receipts["reviewer"] = rust("--create-agent", "reviewer")
                pending(receipts["reviewer"])
                running = rust("--resume-child", "writer")
                assert running["submission"]["request_id"] == receipts["writer"]["initial_input"]["request_id"]
                assert running["turn"]["execution_ref"] == f"{receipts['writer']['agent_ref']}/t:{running['submission']['turn_id']}"
                assert running["turn"]["observation"]["status"] == "running", running
                run([observer, path, origin, "--resume-child", "reviewer"], denied=b"local Control binding unavailable")
                run([*mcp, origin, "--mcp-child-turn", "reviewer"], denied=b"local owner did not accept the requested Control origin")
                b_worker, = worker_threads(owner.pid) - before - {a_worker}
                assert receipt(write, "reviewer") == rust("--create-agent", "reviewer") == receipts["reviewer"]
                assert provider.calls == 2
                a_release.set()
                assert b_entered.wait(10), "same queued worker did not acquire the root after the write"
                assert b_worker.exists()
                settled_input(write, "writer", "agents.create")

                editor = tool(write, "aw_agents_create", operation_key="editor", title="editor", task=TASKS["editor"])
                receipts["editor"] = rust("--recover-create", "editor")
                assert receipts["editor"]["agent_ref"] == editor["agent_ref"]
                pending(receipts["editor"])
                c_worker, = worker_threads(owner.pid) - before - {a_worker, b_worker}

            # Observe the waiting worker retire while its sibling's admitted model call remains parked.
            owner.send_signal(signal.SIGINT)
            deadline = time.monotonic() + 5
            while c_worker.exists() and time.monotonic() < deadline:
                time.sleep(.02)
            assert not c_worker.exists() and b_worker.exists() and owner.poll() is None
            b_release.set()
            assert owner.wait(timeout=8) == 0, owner.stderr.read()
        finally:
            a_release.set()
            b_release.set()

    same_session = ["--session-id", session]
    with foreground("none", *same_session) as owner, mcp_connection([*mcp, origin], root, env) as (read, _, _):
        assert rust("--recover-create", "editor") == receipt(read, "editor") == receipts["editor"]
        assert receipt(read, "reviewer")["initial_input"]["state"] == "settled"
        assert len(worker_threads(owner.pid)) == len(before) and provider.calls == 3

    with foreground("agents.create", "--server-control-create-task", *same_session):
        with mcp_connection([*mcp, origin], root, env) as (read, _, _):
            provider.rearming.set()
            resumed = rust("--create-agent", "editor")
            assert resumed["agent_ref"] == receipts["editor"]["agent_ref"]
            settled_input(read, "editor", "agents.create")

    with foreground("none", "--server-control-child-turns", *same_session) as owner:
        assert len({created["agent_ref"] for created in receipts.values()}) == len(TASKS)
        for key, created in receipts.items():
            original = created["initial_input"]
            result = rust("--resume-child", key)
            submission = result["submission"]
            assert submission["state"] == "settled" and submission["request_id"] == original["request_id"], result
            assert result["operation_ref"] == {"origin_agent_ref": origin, "operation_key": key}
            assert result["agent_ref"] == created["agent_ref"]
            turn = f"{created['agent_ref']}/t:{submission['turn_id']}"
            with mcp_connection([*mcp, origin, "--mcp-child-turn", key], root, env) as (read, _, _):
                observed = tool(read, "aw_jobs_get", ref=turn)["value"]
            job = observed["job"]
            assert job == result["turn"] and job["execution_ref"] == turn, job
            fact = job["observation"]
            assert fact["status"] == "completed" and fact["result"]["answer"] == f"{key} finished", fact
            assert result["admitted_harness"] == observed["admitted_harness"]
        assert len(worker_threads(owner.pid)) == len(before)

    with mcp_connection([aw, "mcp", "serve", "--stdio", "--mcp-profile", "inspect", "--tools-mode", "off", *args, *same_session],
                        root, env, expect_resources=True) as (inspect, _, _):
        page = tool(inspect, "aw_agents_list", project_ref=origin.rsplit("/", 1)[0], limit=64)
        assert page["next_after"] is None, page
        children = sorted((agent["title"], agent["agent_ref"]) for agent in page["agents"] if agent["title"] in TASKS)
        assert children == sorted((key, created["agent_ref"]) for key, created in receipts.items()), children
    assert provider.calls == 4, provider.calls


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--observer", required=True, type=Path)
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-siblings-") as directory, ThreadingHTTPServer(("127.0.0.1", 0), SiblingProvider) as provider:
        provider.calls = 0
        provider.gates = {name: (threading.Event(), threading.Event()) for name in ("writer", "reviewer")}
        provider.rearming = threading.Event()
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), options.aw.resolve(), options.observer.resolve(), provider)
        finally:
            provider.shutdown()
    print("Three sibling Turns recovered across Rust and MCP. Shared-root handoff and cold queued replay used four fixture calls.")
