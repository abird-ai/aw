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
from uuid import uuid4

from test_owner_copy import Provider, mcp_connection, owner_env, stop_owner, submit_losing_reply, wait_for_socket
from test_owner_delegation import REVIEW, child_definition
from test_owner_join import handoff_text, saved_decision, settled_answer
from test_owner_resume_run import settled_input, tool, worker_threads


TASKS = {"writer": "Write the shared note.", "reviewer": "Review the change."}
EDITOR_ANSWER = "The writer saved the first draft in shared.txt."


class SiblingProvider(Provider):
    def respond(self, request, number):
        last = request["messages"][-1]
        if number == 1:
            assert last["role"] == "user" and TASKS["writer"] in last["content"], last
            return self.completion(tool=("write", {"path": "shared.txt", "content": "first draft"}))
        key = {2: "writer", 3: "reviewer", 4: "editor"}[number]
        if key == "writer":
            assert last["role"] == "tool", last
        elif key == "editor":
            assert last["role"] == "user" and last["content"] == self.server.writer_answer
            assert not self.offered
            assert any(REVIEW.instruction in m["content"] for m in request["messages"] if m["role"] == "system")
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
        answer = {"writer": self.server.writer_answer, "reviewer": "reviewer finished", "editor": EDITOR_ANSWER}
        self.completion(answer=answer[key])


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
    handoff = root / "handoff.sqlite"
    create_options = ["--server-control-create-task", "--server-control-create-harness"]
    with foreground("agents.create,harnesses.prepare", *create_options, "--server-control-child-turns") as owner:
        origin = run([*attach, "--attach-control-origin"]).decode().strip()
        session = json.loads(run([*attach, "--attach-snapshot"]))["saved"]["session_id"]
        work = [*mcp, origin, "--mcp-profile", "work", "--mcp-writes", "agents.create", "--mcp-create-task"]
        with mcp_connection([*mcp, origin, "--mcp-profile", "harness", "--mcp-writes", "harnesses.prepare"],
                            root, env) as (author, _, _):
            editor_harness = tool(author, "aw_harnesses_prepare", operation_key="prepare-editor",
                                  definition=child_definition(REVIEW, tools=[]))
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

                def decide():
                    submission = settled_input(write, "writer", "agents.create")
                    writer = rust("--resume-child", "writer")
                    limits = tool(write, "aw_system_describe")["limits"]
                    task = handoff_text(settled_answer(writer, submission), limits, initial_task=True)
                    return {"origin": origin, "source_operation": writer["operation_ref"],
                            "source_input": submission["request_id"], "source_turn": writer["turn"]["execution_ref"],
                            "source_harness": writer["admitted_harness"], "destination_digest": editor_harness["digest"],
                            "request": {"operation_key": str(uuid4()), "title": "editor", "task": task,
                                        "harness_revision": editor_harness["revision"]}}

                decision = saved_decision(handoff, decide)
                request = decision["request"]
                assert request["task"] == provider.writer_answer and rust("--recover-create", request["operation_key"]) is None
                with mcp_connection([*work, "--mcp-create-harness"], root, env) as (_, send, _):
                    receipts["editor"] = submit_losing_reply(
                        send, lambda key: tool(write, "aw_operations_get", operation_key=key),
                        "agents.create", request["operation_key"], request,
                        ready=lambda r: r.get("initial_input") and worker_threads(owner.pid) - before - {a_worker, b_worker})
                assert rust("--recover-create", request["operation_key"]) == receipts["editor"]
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
        saved = saved_decision(handoff)
        key = saved["request"]["operation_key"]
        assert rust("--recover-create", key) == receipt(read, key) == receipts["editor"]
        assert receipt(read, "reviewer")["initial_input"]["state"] == "settled"
        assert len(worker_threads(owner.pid)) == len(before) and provider.calls == 3

    with foreground("agents.create", *create_options, *same_session):
        saved = saved_decision(handoff)
        assert run([*attach, "--attach-control-origin"]).decode().strip() == saved["origin"]
        request = saved["request"]
        key = request["operation_key"]
        replay = [*mcp, saved["origin"], "--mcp-profile", "work", "--mcp-writes", "agents.create",
                  "--mcp-create-task", "--mcp-create-harness"]
        with mcp_connection(replay, root, env) as (write, _, _):
            original = receipt(write, key)
            pending(original)
            provider.rearming.set()
            child = tool(write, "aw_agents_create", **request)
            assert child["agent_ref"] == original["agent_ref"]
            settled = settled_input(write, key, "agents.create")
            assert settled["request_id"] == original["initial_input"]["request_id"]
            assert rust("--recover-create", key)["request_id"] == original["request_id"]

    with foreground("none", "--server-control-child-turns", *same_session) as owner:
        assert len({created["agent_ref"] for created in receipts.values()}) == 3
        expected = {"writer": saved["request"]["task"], "reviewer": "reviewer finished", "editor": EDITOR_ANSWER}
        for name, created in receipts.items():
            key = saved["request"]["operation_key"] if name == "editor" else name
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
            assert fact["status"] == "completed" and fact["result"]["answer"] == expected[name], fact
            admitted = result["admitted_harness"]
            assert admitted == observed["admitted_harness"]
            if name == "writer":
                assert saved["source_operation"] == result["operation_ref"] and saved["source_input"] == submission["request_id"]
                assert saved["source_turn"] == turn and saved["source_harness"] == admitted
            elif name == "editor":
                assert admitted["status"] == "bound"
                binding = admitted["binding"]
                assert binding["agent_ref"] == created["agent_ref"] and binding["revision"] == saved["request"]["harness_revision"]
                assert binding["digest"] == saved["destination_digest"]
        assert len(worker_threads(owner.pid)) == len(before)

    with mcp_connection([aw, "mcp", "serve", "--stdio", "--mcp-profile", "inspect", "--tools-mode", "off", *args, *same_session],
                        root, env, expect_resources=True) as (inspect, _, _):
        page = tool(inspect, "aw_agents_list", project_ref=origin.rsplit("/", 1)[0], limit=64)
        assert page["next_after"] is None, page
        children = sorted((agent["title"], agent["agent_ref"]) for agent in page["agents"] if agent["title"] in receipts)
        assert children == sorted((key, created["agent_ref"]) for key, created in receipts.items()), children
    assert provider.calls == 4, provider.calls


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--observer", required=True, type=Path)
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-siblings-") as directory, ThreadingHTTPServer(("127.0.0.1", 0), SiblingProvider) as provider:
        provider.calls = 0
        provider.writer_answer = f"Summarize draft {uuid4()} in one line.\r\nThe shared note\u0085in shared.txt now reads 'first draft'."
        provider.gates = {name: (threading.Event(), threading.Event()) for name in ("writer", "reviewer")}
        provider.rearming = threading.Event()
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), options.aw.resolve(), options.observer.resolve(), provider)
        finally:
            provider.shutdown()
    print("Recovered three sibling Turns across Rust and MCP. The editor ran the writer’s saved answer as its original task after restart. Four fixture calls.")
