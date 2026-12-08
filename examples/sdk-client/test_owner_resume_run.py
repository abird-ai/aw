"""Recover child creations and observe direct Inputs through stock Linux owner attachments."""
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

from test_owner_copy import (mcp_connection, native_connection, owner_env, reset_view, stop_owner,
                             submit_losing_reply, wait_for_socket)
from test_owner_turn import TurnProvider


def tool(call, name, **arguments):
    result = call("tools/call", {"name": name, "arguments": arguments})["result"]
    assert not result.get("isError"), result
    return result["structuredContent"]


def settled_input(call, key, method="agents.send"):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        operation = tool(call, "aw_operations_get", operation_key=key)["operation"]
        if operation:
            assert operation["method"] == method, operation
            field = "initial_input" if method == "agents.create" else "receipt"
            receipt = operation["value"].get(field)
            if receipt and receipt["state"] == "settled":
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


def worker_threads(pid):
    threads = set()
    for comm in Path(f"/proc/{pid}/task").glob("*/comm"):
        try:
            if comm.read_text().startswith("aw-host-agent-"):
                threads.add(comm.parent)
        except FileNotFoundError:
            pass  # A temporary thread exited during enumeration.
    return threads


def exercise(root, aw, observer, provider):
    env = owner_env(root)
    path = root / "owner.sock"
    attach = [aw, "attach", "--server-socket", path]
    owner_args = ["--state-dir", root / "state", "--workspace-directory", root, "--tools-mode", "off",
                  "--provider-profile", "llama", "--model-id", "fixture",
                  "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]

    def run(args, data=b"", *, denied=None):
        p = subprocess.run(args, cwd=root, env=env, input=data, capture_output=True, timeout=10)
        if denied is None:
            assert p.returncode == 0, (args, p.stdout, p.stderr)
        else:
            assert p.returncode != 0 and denied in p.stderr.decode(), (args, p.stdout, p.stderr)
        return p.stdout

    @contextmanager
    def foreground(writes, *session, parent_turns=True):
        observation = ["--server-control-turns"] if parent_turns else []
        argv = [aw, "agent", *session, "--server-control", *observation,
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
    rust = [observer, path, origin]
    work = [*mcp, "--mcp-profile", "work", "--mcp-writes", "agents.send,agents.create"]
    create_work = [*mcp, "--mcp-profile", "work", "--mcp-writes", "agents.create"]
    saved_create = root / "create.json"
    saved_create.write_text(json.dumps({"origin_agent_ref": origin, "operation_key": "private-child"}))
    saved = json.loads(saved_create.read_text())
    title = "Private reviewer"
    with foreground("agents.send,agents.create,jobs.cancel", "--server-control-agent", "--session-resume") as owner, mcp_connection(work, root, env) as (write, _, _):
        with mcp_connection([*mcp, "--mcp-profile", "work", "--mcp-writes", "none"], root, env) as (read, _, _):
            assert {"aw_agents_send", "aw_agents_create"}.isdisjoint(t["name"] for t in read("tools/list", {})["result"]["tools"])
            denied = read("tools/call", {"name": "aw_agents_create", "arguments": {"operation_key": "withheld", "title": title}})
            assert denied.get("error") or denied["result"]["isError"], denied
            assert tool(read, "aw_operations_get", operation_key="withheld")["operation"] is None
        catalog = {t["name"]: t for t in write("tools/list", {})["result"]["tools"]}
        assert catalog["aw_agents_send"]["inputSchema"]["properties"]["agent_ref"]["const"] == origin
        denied = write("tools/call", {"name": "aw_agents_send", "arguments": {
            "agent_ref": origin + "-other", "text": "outside", "operation_key": "foreign"}})
        assert denied.get("error") or denied["result"]["isError"], denied
        assert tool(write, "aw_operations_get", operation_key="foreign")["operation"] is None

        # Lose the Work reply. Recover on another MCP connection and a fresh Rust connection.
        spec = catalog["aw_agents_create"]["inputSchema"]
        assert set(spec["properties"]) == {"operation_key", "title", "access", "sandbox"}, spec
        assert spec["properties"]["access"]["const"] == {"mode": "private"}, spec
        calls_before = provider.calls
        original_workers = worker_threads(owner.pid)
        with mcp_connection([*create_work, "--mcp-create-task"], root, env) as (limited, _, _):
            catalog = {t["name"]: t for t in limited("tools/list", {})["result"]["tools"]}
            assert "task" not in catalog["aw_agents_create"]["inputSchema"]["properties"], catalog
        with mcp_connection(create_work, root, env) as (create, send, _):
            paid = {"title": title, "task": "Start inference."}
            denied = create("tools/call", {"name": "aw_agents_create", "arguments": {
                "operation_key": "with-task", **paid}})
            assert denied.get("error") or denied["result"]["isError"], denied
            frame = {"v": 2, "id": "direct", "method": "agents.create", "operation_key": "with-task", "params": paid}
            hello, reply = map(json.loads, run([*attach, "--attach-control-stdio", origin],
                                               json.dumps(frame).encode() + b"\n").splitlines())
            assert hello["type"] == "hello" and reply["id"] == "direct", reply
            assert reply["error"]["code"] == "unsupported" and reply["error"]["effect_state"] == "not_started", reply
            assert tool(write, "aw_operations_get", operation_key="with-task")["operation"] is None
            child = submit_losing_reply(send, lambda key: tool(write, "aw_operations_get", operation_key=key),
                                        "agents.create", saved["operation_key"], {"title": title})
        assert child["agent_ref"] != origin and child.get("initial_input") is None, child
        assert json.loads(run([*rust, "--recover-create", saved["operation_key"]])) == child
        # Publication can be visible while the owner finishes activating its worker.
        deadline = time.monotonic() + 5
        while not (child_threads := worker_threads(owner.pid) - original_workers) and time.monotonic() < deadline:
            time.sleep(.02)
        assert len(child_threads) == 1, child_threads
        child_thread, = child_threads
        assert json.loads(run([*rust, "--create-agent", saved["operation_key"], title])) == child
        assert worker_threads(owner.pid) - original_workers == child_threads, "replay replaced the live worker"
        assert provider.calls == calls_before, provider.calls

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
                deadline = time.monotonic() + 5
                while child_thread.exists() and time.monotonic() < deadline:
                    time.sleep(.02)
                assert not child_thread.exists(), "the original child worker survived Session replacement"
                assert "error" in reconnect("tasks/get", handle)
        finally:
            release.set()

        retired_child = write("tools/call", {"name": "aw_agents_create", "arguments": {
            "operation_key": "retired-child", "title": title}})["result"]
        assert retired_child["isError"] and retired_child["structuredContent"]["effect_state"] == "not_started", retired_child
        retired = write("tools/call", {"name": "aw_agents_send", "arguments": {
            **args, "operation_key": "retired"}})["result"]
        assert retired["isError"] and retired["structuredContent"]["effect_state"] == "not_started", retired

    # Read the original publications after a cold reopen, with writes disabled.
    with foreground("none", "--server-control-child-agents", "--session-id", session_id) as owner, mcp_connection(mcp, root, env) as (read, _, _):
        run(tasks, denied="local owner did not accept MCP Tasks")
        tools = {t["name"] for t in read("tools/list", {})["result"]["tools"]}
        assert {"aw_agents_send", "aw_jobs_get"}.isdisjoint(tools), tools
        assert tool(read, "aw_operations_get", operation_key="retired")["operation"] is None
        with mcp_connection(create_work, root, env) as (denied_peer, _, _):
            assert "aw_agents_create" not in {t["name"] for t in denied_peer("tools/list", {})["result"]["tools"]}
        saved = json.loads(saved_create.read_text())
        recovered = json.loads(run([observer, path, saved["origin_agent_ref"], "--recover-create", saved["operation_key"]]))
        assert recovered == tool(read, "aw_operations_get", operation_key=saved["operation_key"])["operation"]["value"] == child
        assert tool(read, "aw_operations_get", operation_key="retired-child")["operation"] is None
        snapshot = json.loads(run([*rust, "--observe-child", saved["operation_key"]]))
        child_view = snapshot["value"]
        assert child_view["agent"]["agent_ref"] == child["agent_ref"] and child_view["agent"].get("active_turn") is None
        assert child_view["selected_harness"] == {"status": "unbound"}, snapshot
        with mcp_connection([*mcp, "--mcp-child", saved["operation_key"]], root, env) as (inspect, _, _):
            assert tool(inspect, "aw_jobs_get", ref=child["agent_ref"]) == snapshot
        assert len(worker_threads(owner.pid)) == len(original_workers), "read-only recovery activated a worker"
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

    def observe_through_settlement(lookup, keys, target, accepted, other_turn, release):
        key = keys[-1]
        method = "agents.create" if len(keys) == 1 else "agents.send"
        select = ["--mcp-child-turn", keys[0]] if len(keys) == 1 else [
            "--mcp-child", keys[0], "--mcp-child-send-turn", key]
        resume = [*rust, "--resume-child", *keys]
        turn = f"{target}/t:{accepted['turn_id']}"
        assert accepted["state"] == "accepted" and turn != other_turn, accepted
        calls = provider.calls
        with mcp_connection([*mcp, *select], root, env) as (inspect, watch, receive):
            running = tool(inspect, "aw_jobs_get", ref=turn)
            result = json.loads(run(resume))
            assert result["operation_ref"] == {"origin_agent_ref": origin, "operation_key": key}, result
            assert result["agent_ref"] == target and result["submission"] == accepted, result
            job = running["value"]["job"]
            assert job == result["turn"] and job["execution_ref"] == turn, job
            assert job["observation"]["status"] == "running" and job["observation"]["result"] is None, job
            assert result["admitted_harness"] == running["value"]["admitted_harness"], result
            denied = inspect("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": other_turn}})
            assert denied.get("error") or denied["result"]["isError"], denied
            waiting = watch("tools/call", {"name": "aw_jobs_get", "arguments": {
                "ref": turn, "after": running["version"], "wait_ms": 15000}})
            release.set()
            changed = receive(waiting)["result"]["structuredContent"]
            assert changed["status"] == "snapshot" and changed["version"] != running["version"], changed
            assert changed["value"]["job"]["execution_ref"] == turn, changed
            settled = settled_input(lookup, key, method)
            assert settled["request_id"] == accepted["request_id"] and settled["turn_id"] == accepted["turn_id"]
            final = tool(inspect, "aw_jobs_get", ref=turn)["value"]
            resumed = json.loads(run(resume))
            assert resumed["submission"] == settled and resumed["turn"] == final["job"], resumed
            assert final["job"]["execution_ref"] == turn and final["job"]["observation"]["status"] == "completed"
            assert final["job"]["observation"]["result"]["answer"] == "Job started.", final
            assert resumed["admitted_harness"] == final["admitted_harness"] == result["admitted_harness"]
        assert provider.calls == calls, "observing the Input called the provider"
        return settled

    # Recover both original child Inputs while their provider calls are held open.
    first_key = "review-with-initial-input"
    first_spec = {"title": "First-turn reviewer", "task": "Review this task."}
    with foreground("agents.send,agents.create,jobs.cancel", "--server-control-create-task",
                    "--server-control-child-turns", "--server-control-child-send", "--session-id", session_id) as owner:
        cold_workers = worker_threads(owner.pid)
        assert len(cold_workers) == len(original_workers)
        assert json.loads(run([*rust, "--create-agent", saved["operation_key"], title])) == child
        assert len(worker_threads(owner.pid) - cold_workers) == 1
        calls_before = provider.calls
        previous_workers = worker_threads(owner.pid)
        with mcp_connection(create_work, root, env) as (lookup, _, _):
            # Owner permission alone cannot select the optional task for a Work connection.
            catalog = {t["name"]: t for t in lookup("tools/list", {})["result"]["tools"]}
            assert "task" not in catalog["aw_agents_create"]["inputSchema"]["properties"], catalog
            denied = lookup("tools/call", {"name": "aw_agents_create",
                            "arguments": {"operation_key": first_key, **first_spec}})
            assert denied.get("error") or denied["result"]["isError"], denied
            assert tool(lookup, "aw_operations_get", operation_key=first_key)["operation"] is None
            with mcp_connection([*create_work, "--mcp-create-task"], root, env) as (create, send, _):
                catalog = {t["name"]: t for t in create("tools/list", {})["result"]["tools"]}
                assert "task" in catalog["aw_agents_create"]["inputSchema"]["properties"], catalog
                entered, release = provider.gates[7]
                try:
                    first = submit_losing_reply(
                        send, lambda key: tool(lookup, "aw_operations_get", operation_key=key),
                        "agents.create", first_key, first_spec, ready=lambda r: r.get("initial_input"))
                    assert entered.wait(5)
                    partial = tool(lookup, "aw_operations_get", operation_key=first_key)["operation"]["value"]
                    initial = observe_through_settlement(lookup, [first_key], partial["agent_ref"],
                                                         partial["initial_input"], task_turn, release)
                finally:
                    release.set()
            assert initial["request_id"] == first["initial_input"]["request_id"], first
            first = {**first, "initial_input": initial}
            turn = f"{first['agent_ref']}/t:{initial['turn_id']}"
            with native_connection(path) as (peer, reader, request):
                request({"op": "attach_child_turn", "origin": origin, "creation_key": first_key})
                assert json.loads(reader.readline())["type"] == "hello"
                frame = {"v": 2, "id": "cancel", "method": "jobs.cancel", "operation_key": "cancel-child",
                         "params": {"ref": turn}}
                peer.sendall(json.dumps(frame).encode() + b"\n")
                failure = json.loads(reader.readline())["error"]
                assert failure["code"] == "unsupported" and failure["effect_state"] == "not_started", failure
            assert tool(lookup, "aw_operations_get", operation_key="cancel-child")["operation"] is None

            send_key = "second-review-input"
            entered, release = provider.gates[8]
            try:
                sent = json.loads(run([*rust, "--send-child", first_key, send_key, "Continue the review."]))
                assert entered.wait(5)
                accepted = tool(lookup, "aw_operations_get", operation_key=send_key)["operation"]["value"]["receipt"]
                assert accepted["request_id"] == sent["request_id"] and accepted["turn_id"] != initial["turn_id"]
                run([*rust, "--resume-child", saved["operation_key"], send_key], denied="local Control binding unavailable")
                previous = json.loads(run([*rust, "--resume-child", first_key]))
                assert previous["turn"]["execution_ref"] == turn and previous["turn"]["observation"]["status"] == "completed"
                observe_through_settlement(lookup, [first_key, send_key], first["agent_ref"], accepted, turn, release)
            finally:
                release.set()
        assert first["agent_ref"] not in (origin, child["agent_ref"]) and first["state"] == "applied", first
        task_workers = worker_threads(owner.pid) - previous_workers
        assert len(task_workers) == 1, task_workers
        run([*rust, "--create-agent", first_key, first_spec["title"], "Replace the original task."], denied="Conflict")
        assert json.loads(run([*rust, "--recover-create", first_key])) == first
        assert json.loads(run([*rust, "--create-agent", first_key, first_spec["title"], first_spec["task"]])) == first
        assert worker_threads(owner.pid) - previous_workers == task_workers, "task replay replaced the worker"
        assert provider.calls == calls_before + 2, provider.calls
        with mcp_connection(tasks, root, env, tasks=True, owner_exits=True) as (check, _, _):
            detail = check("tasks/get", handle)["result"]
            assert detail["status"] == "completed" and detail["createdAt"] == seed["createdAt"], detail
            assert detail["result"]["structuredContent"] == receipt_for_task, detail
            replay = check("tools/call", {"name": "aw_agents_send", "arguments": task_input})["result"]
            assert replay["taskId"] == seed["taskId"], replay
            stop_owner(owner)  # Shut down with a live child and the Task client's request pipe open.
            assert owner.returncode == 0, owner.stderr.read()
    # Parent Turn observation and receipt access alone cannot disclose the settled child Turn.
    with foreground("none", "--session-id", session_id):
        assert json.loads(run([*rust, "--recover-create", first_key])) == first
        run([*rust, "--resume-child", first_key], denied="does not offer child Turn observation")
    # Read the first child Turn after a cold reopen with writes disabled.
    with foreground("none", "--server-control-child-turns", "--session-id", session_id,
                    parent_turns=False) as owner:
        run([*rust, "--resume-child", saved["operation_key"]], denied="local Control binding unavailable")
        result = json.loads(run([*rust, "--resume-child", first_key]))
        initial = first["initial_input"]
        target = first["agent_ref"]
        turn = f"{target}/t:{initial['turn_id']}"
        assert result["operation_ref"] == {"origin_agent_ref": origin, "operation_key": first_key}, result
        assert result["agent_ref"] == target and result["submission"] == initial, result
        with mcp_connection([*mcp, "--mcp-child-turn", first_key], root, env) as (inspect, _, _):
            catalog = {t["name"]: t for t in inspect("tools/list", {})["result"]["tools"]}
            assert "aw_jobs_cancel" not in catalog, catalog
            for other in (task_turn, f"{child['agent_ref']}/t:1", f"{target}/t:{int(initial['turn_id']) + 1}"):
                denied = inspect("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": other}})
                assert denied.get("error") or denied["result"]["isError"], denied
            value = tool(inspect, "aw_jobs_get", ref=turn)["value"]
        assert result["turn"] == value["job"] and result["turn"]["execution_ref"] == turn, result
        fact = result["turn"]["observation"]
        assert fact["status"] == "completed" and fact["result"]["answer"] == "Job started.", fact
        assert result["admitted_harness"] == value["admitted_harness"] == {"status": "unbound"}
        assert len(worker_threads(owner.pid)) == len(original_workers), "observation activated a worker"
    # Inspect durable publications through the ordinary Project reader after owner shutdown.
    with mcp_connection([aw, "mcp", "serve", "--stdio", "--mcp-profile", "inspect", "--session-id", session_id,
                         *owner_args], root, env, expect_resources=True) as (inspect, _, _):
        page = tool(inspect, "aw_agents_list", project_ref=origin.rsplit("/", 1)[0], limit=64)
        assert page["next_after"] is None, page
        children = [agent["agent_ref"] for agent in page["agents"] if agent["title"] == title]
        assert children == [child["agent_ref"]], children
        initial_children = [agent["agent_ref"] for agent in page["agents"] if agent["title"] == first_spec["title"]]
        assert initial_children == [target], initial_children
    assert provider.calls == 8, provider.calls


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--observer", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-resume-") as directory, HTTPServer(("127.0.0.1", 0), TurnProvider) as provider:
        provider.calls = 0
        provider.gates = {n: (threading.Event(), threading.Event()) for n in (2, 3, 6, 7, 8)}
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), args.aw.resolve(), args.observer.resolve(), provider)
        finally:
            provider.shutdown()
    print("The taskless child used zero provider calls. Rust and MCP observed the initial and follow-up Turns "
          "from admission through settlement, with one provider call per Input. Worker retirement and Task cancellation passed.")
