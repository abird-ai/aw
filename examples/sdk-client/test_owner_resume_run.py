"""Submit, recover and observe direct Inputs through stock Linux owner attachments."""
import argparse
from contextlib import contextmanager
from http.server import HTTPServer
import json
from pathlib import Path
import socket
import subprocess
import tempfile
import threading
import time

from test_owner_copy import mcp_connection, native_connection, owner_env, reset_view, stop_owner, wait_for_socket
from test_owner_turn import TurnProvider


def tool(call, name, **arguments):
    result = call("tools/call", {"name": name, "arguments": arguments})["result"]
    assert not result.get("isError"), result
    return result["structuredContent"]


def settled_input(call, key):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        operation = tool(call, "aw_operations_get", operation_key=key)["operation"]
        if operation:
            assert operation["method"] == "agents.send", operation
            receipt = operation["value"]["receipt"]
            if receipt["state"] == "settled":
                return receipt
        time.sleep(.03)
    raise TimeoutError(f"Input never settled for {key}")


def send_losing_socket_reply(path, origin, key, text):
    with native_connection(path) as (peer, reader, request):
        assert request({"op": "attach_control_with", "origin": origin,
                        "accept": "job_targets"})["origin"] == origin
        assert json.loads(reader.readline())["type"] == "hello"
        frame = {"v": 2, "id": "lost", "method": "agents.send", "operation_key": key,
                 "params": {"agent_ref": origin, "text": text}}
        peer.shutdown(socket.SHUT_RD)
        peer.sendall(json.dumps(frame).encode() + b"\n")


def exercise(root, aw, observer, provider):
    env = owner_env(root)
    path = root / "owner.sock"
    attach = [aw, "attach", "--server-socket", path]
    owner_args = ["--state-dir", root / "state", "--workspace-directory", root, "--tools-mode", "off",
                  "--provider-profile", "llama", "--model-id", "fixture",
                  "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]

    def run(args, *, denied=None):
        p = subprocess.run(args, cwd=root, env=env, input=b"", capture_output=True, timeout=10)
        if denied is None:
            assert p.returncode == 0, (args, p.stdout, p.stderr)
        else:
            assert p.returncode != 0 and denied in p.stderr.decode(), (args, p.stdout, p.stderr)
        return p.stdout

    @contextmanager
    def foreground(writes, *session):
        argv = [aw, "agent", *session, "--server-control", "--server-control-turns",
                "--server-control-writes", writes, "--server-socket", path, *owner_args]
        with subprocess.Popen(argv, cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
            try:
                wait_for_socket(owner, path)
                assert run([*attach, "--attach-control-origin"]).decode().strip() == origin
                yield owner
            finally:
                stop_owner(owner)

    # Preserve the cross-owner recovery case. Discard this standalone producer's reply.
    with mcp_connection([aw, "mcp", "serve", "--stdio", "--mcp-profile", "work",
                         *owner_args], root, env) as (producer, _, _):
        origin = tool(producer, "aw_system_describe")["origin_agent_ref"]
        producer("tools/call", {"name": "aw_agents_send", "arguments": {
            "agent_ref": origin, "text": "Complete this input.", "operation_key": "standalone"}})
        settled_input(producer, "standalone")

    mcp = [aw, "mcp", "attach", "--stdio", "--server-socket", path, origin]
    work = [*mcp, "--mcp-profile", "work", "--mcp-writes", "agents.send"]
    rust = [observer, path, origin]
    with foreground("agents.send,jobs.cancel", "--server-control-agent", "--session-resume"), mcp_connection(work, root, env) as (write, _, _):
        with mcp_connection([*mcp, "--mcp-profile", "work", "--mcp-writes", "none"], root, env) as (read, _, _):
            assert "aw_agents_send" not in {t["name"] for t in read("tools/list", {})["result"]["tools"]}
        catalog = {t["name"]: t for t in write("tools/list", {})["result"]["tools"]}
        assert catalog["aw_agents_send"]["inputSchema"]["properties"]["agent_ref"]["const"] == origin
        denied = write("tools/call", {"name": "aw_agents_send", "arguments": {
            "agent_ref": origin + "-other", "text": "outside", "operation_key": "foreign"}})
        assert denied.get("error") or denied["result"]["isError"], denied
        assert tool(write, "aw_operations_get", operation_key="foreign")["operation"] is None

        # A parked web Turn keeps its admission. The competing direct send leaves its key free.
        args = {"agent_ref": origin, "operation_key": "work-send", "text": "Run from MCP."}
        with subprocess.Popen([*attach, "--attach-send", "Run a web prompt."], cwd=root, env=env,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as web:
            entered, release = provider.gates[2]
            try:
                assert entered.wait(5)
                web_id = json.loads(run([*attach, "--attach-snapshot"]))["pending"]["run_id"]
                busy = write("tools/call", {"name": "aw_agents_send", "arguments": args})["result"]
                assert busy["isError"] and busy["structuredContent"]["effect_state"] == "not_started", busy
                assert tool(write, "aw_operations_get", operation_key="work-send")["operation"] is None
            finally:
                release.set()
            out, err = web.communicate(timeout=10)
            assert web.returncode == 0, (out, err)
        # An Actor Turn has its own cancellation owner. Web work cannot use its slot or expose a web run id.
        accepted = json.loads(run([*rust, "--send", "rust-send", "Run the direct Input."]))
        entered, release = provider.gates[3]
        try:
            assert entered.wait(5) and accepted["state"] != "settled", accepted
            with native_connection(path) as (_, _, request):
                snapshot = request({"op": "snapshot"})
                assert snapshot["busy"] is True and snapshot["pending"] is None, snapshot
                revision = snapshot["revision"]
                prompt = {"request_id": "competing-web", "expected_revision": revision, "prompt": "Try the web prompt.",
                          "account_id": snapshot["identity"]["account_id"], "model": snapshot["identity"]["model"],
                          "session_id": snapshot["saved"]["session_id"], "branch_id": snapshot["saved"]["branch_id"]}
                request({"op": "prompt", **prompt}, error=409)
                assert not request({"op": "prompt_status", "original": prompt})["found"]
                request({"op": "reset", "expected_revision": revision}, error=409)
                assert request({"op": "cancel", "run_id": web_id})["cancellation_requested"] is False
            turn = json.loads(run([*rust, "--active-turn"]))
            stopped = json.loads(run([observer, path, turn, "--cancel", "stop-rust-send"]))
            assert stopped["state"] == "applied" and stopped["ref"] == turn, stopped
        finally:
            release.set()
        receipt = settled_input(write, "rust-send")
        assert receipt["request_id"] == accepted["request_id"] and turn == f"{origin}/t:{receipt['turn_id']}"
        assert json.loads(run([observer, path, turn]))["value"]["job"]["observation"]["status"] == "cancelled"

        sent = tool(write, "aw_agents_send", **args)
        assert settled_input(write, "work-send")["request_id"] == sent["request_id"]

        send_losing_socket_reply(path, origin, "socket-loss", "Recover after a disconnect.")
        recovered = settled_input(write, "socket-loss")
        assert json.loads(run([*rust, "--send", "socket-loss", "Recover after a disconnect."])) == recovered

        tasks_profile = [*mcp, "--mcp-profile", "tasks", "--mcp-writes"]
        run([*tasks_profile, "agents.send"], denied="--mcp-writes agents.send,jobs.cancel")
        tasks = [*tasks_profile, "agents.send,jobs.cancel"]
        task_input = {"agent_ref": origin, "operation_key": "task-send", "text": "Wait for the Task client."}
        entered, release = provider.gates[6]
        try:
            with mcp_connection(tasks, root, env, tasks=True) as (create, _, _):
                catalog = {t["name"]: t for t in create("tools/list", {})["result"]["tools"]}
                assert set(catalog) == {"aw_agents_send", "aw_jobs_get", "aw_jobs_cancel", "aw_operations_get"}, catalog
                assert catalog["aw_agents_send"]["inputSchema"]["properties"]["agent_ref"]["const"] == origin
                seed = create("tools/call", {"name": "aw_agents_send", "arguments": task_input})["result"]
                assert seed["resultType"] == "task" and seed["status"] == "working", seed
            assert entered.wait(5)
            original = tool(write, "aw_operations_get", operation_key="task-send")["operation"]["value"]
            assert original["agent_ref"] == origin and original["receipt"]["state"] == "accepted", original
            task_turn = f"{origin}/t:{original['receipt']['turn_id']}"
            handle = {"taskId": seed["taskId"]}
            with mcp_connection(tasks, root, env, tasks=True) as (reconnect, _, _):
                detail = reconnect("tasks/get", handle)["result"]
                assert detail["taskId"] == seed["taskId"] and detail["createdAt"] == seed["createdAt"], detail
                assert detail["status"] == "working" and "result" not in detail, detail
                replay = reconnect("tools/call", {"name": "aw_agents_send", "arguments": task_input})["result"]
                assert replay["taskId"] == seed["taskId"], replay
                ack = reconnect("tasks/cancel", handle)["result"]
                assert ack == {"resultType": "complete"}, ack
                cancel_key = original["receipt"]["request_id"].removeprefix("ho_")
                cancel = tool(reconnect, "aw_operations_get", operation_key=cancel_key)["operation"]
                assert cancel["method"] == "jobs.cancel" and cancel["value"]["ref"] == task_turn, cancel
                assert cancel["value"]["state"] == "applied", cancel
                release.set()
                receipt_for_task = settled_input(write, "task-send")
                detail = reconnect("tasks/get", handle)["result"]
                assert detail["taskId"] == seed["taskId"] and detail["status"] == "completed", detail
                assert detail["result"]["structuredContent"] == receipt_for_task and receipt_for_task["request_id"] == original["receipt"]["request_id"]
                job = tool(reconnect, "aw_jobs_get", ref=task_turn)["value"]["job"]
                assert job["execution_ref"] == task_turn and job["observation"]["status"] == "cancelled", job

                snapshot = json.loads(run([*attach, "--attach-snapshot"]))
                session_id = snapshot["saved"]["session_id"]
                reset_view(path, snapshot["revision"])
                assert "error" in reconnect("tasks/get", handle)
        finally:
            release.set()

        retired = write("tools/call", {"name": "aw_agents_send", "arguments": {
            **args, "operation_key": "retired"}})["result"]
        assert retired["isError"] and retired["structuredContent"]["effect_state"] == "not_started", retired

    # Both original keys still resolve after a cold reopen, with only receipt and exact Turn reads.
    with foreground("none", "--session-id", session_id), mcp_connection(mcp, root, env) as (read, _, _):
        run(tasks, denied="local owner did not accept MCP Tasks")
        tools = {t["name"] for t in read("tools/list", {})["result"]["tools"]}
        assert {"aw_agents_send", "aw_jobs_get"}.isdisjoint(tools), tools
        assert tool(read, "aw_operations_get", operation_key="retired")["operation"] is None
        for key in ("standalone", "socket-loss"):
            result = json.loads(run([*rust, "--resume-run", key]))
            assert result["operation_ref"] == {"origin_agent_ref": origin, "operation_key": key}, result
            receipt = result["submission"]
            operation = tool(read, "aw_operations_get", operation_key=key)["operation"]
            assert operation["value"] == {"agent_ref": origin, "receipt": receipt}, operation
            assert result["agent_ref"] == origin and receipt["state"] == "settled", result
            turn = f"{origin}/t:{receipt['turn_id']}"
            with mcp_connection([*mcp, "--mcp-turn", turn], root, env) as (inspect, _, _):
                value = tool(inspect, "aw_jobs_get", ref=turn)["value"]
            assert result["turn"] == value["job"] and result["turn"]["execution_ref"] == turn, result
            observation = result["turn"]["observation"]
            assert observation["status"] == "completed" and observation["result"]["answer"] == "Job started."
            assert result["admitted_harness"] == value["admitted_harness"] == {"status": "unbound"}
    # The saved Task also survives a fresh Tasks-capable owner of the same Session.
    with foreground("agents.send,jobs.cancel", "--session-id", session_id) as owner:
        with mcp_connection(tasks, root, env, tasks=True, owner_exits=True) as (check, _, _):
            detail = check("tasks/get", handle)["result"]
            assert detail["status"] == "completed" and detail["createdAt"] == seed["createdAt"], detail
            assert detail["result"]["structuredContent"] == receipt_for_task, detail
            replay = check("tools/call", {"name": "aw_agents_send", "arguments": task_input})["result"]
            assert replay["taskId"] == seed["taskId"], replay
            stop_owner(owner)  # The relay must exit while its client's request pipe stays open.
    assert provider.calls == 6, provider.calls


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--observer", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-resume-") as directory, HTTPServer(("127.0.0.1", 0), TurnProvider) as provider:
        provider.calls = 0
        provider.gates = {n: (threading.Event(), threading.Event()) for n in (2, 3, 6)}
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), args.aw.resolve(), args.observer.resolve(), provider)
        finally:
            provider.shutdown()
    print("stock Actor and web admission, lost socket reply, reconnected Task cancellation and cold Turn recovery passed")
