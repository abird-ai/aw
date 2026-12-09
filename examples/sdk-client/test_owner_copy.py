"""Exercise Rust, CLI and MCP consumers of interactive finite Jobs on a stock Linux owner."""
import argparse
import base64
from contextlib import contextmanager, ExitStack
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import re
import select
import shutil
import socket
import signal
import sqlite3
import subprocess
import tempfile
import threading
import time


class Provider(BaseHTTPRequestHandler):
    def tool_call(self, number):
        if number == 1:
            return "bash", {"command": "printf ready >&2; exec 2>&-; cat >process-input && cat payload",
                            "interactive": True, "background": True, "timeout_secs": 60}
        if number == 3:
            shell = {"command": "printf ready >&2; exec 2>&-; cat && printf '<EOF>'; exec >&-; exec sleep 60",
                     "interactive": True, "timeout_secs": 60}
            return "batch", {"ops": [["bash", shell]], "background": True}
        assert number in (2, 4)

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.calls += 1
        self.offered = {tool["function"]["name"] for tool in request.get("tools", [])}
        self.respond(request, self.server.calls)

    def respond(self, request, number):
        self.completion(tool=self.tool_call(number))

    def completion(self, *, tool=None, tools=(), answer="Job started.", usage=None, allow_undeclared=False):
        calls = (tool,) if tool else tools
        if calls:
            proposals = []
            for index, (name, args) in enumerate(calls):
                assert allow_undeclared or name in self.offered
                call_id = f"call_{name}_{self.server.calls}" + (f"_{index}" if index else "")
                proposals.append({"index": index, "id": call_id, "type": "function",
                                  "function": {"name": name, "arguments": json.dumps(args)}})
            delta, finish = {"tool_calls": proposals}, "tool_calls"
        else:
            delta, finish = {"content": answer}, "stop"
        chunks = [{"choices": [{"index": 0, "delta": delta}]},
                  {"choices": [{"index": 0, "delta": {}, "finish_reason": finish}]}]
        if usage is not None:
            chunks[-1]["usage"] = usage
        body = ("".join(f"data: {json.dumps(c)}\n\n" for c in chunks) + "data: [DONE]\n\n").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


@contextmanager
def native_connection(path):
    """Open a native v1 connection, retaining the socket for an optional Control upgrade."""
    with socket.socket(socket.AF_UNIX) as peer:
        peer.settimeout(5)
        peer.connect(str(path))
        with peer.makefile("rb") as reader:
            request_id, instance = 0, None

            def request(command, *, error=None):
                nonlocal request_id
                request_id += 1
                frame = json.dumps({"version": 1, "id": request_id, "expected_instance": instance,
                                    "command": command}).encode()
                peer.sendall(len(frame).to_bytes(4, "big") + frame)
                size = int.from_bytes(reader.read(4), "big")
                assert 0 < size <= 32 * 1024 * 1024
                response = json.loads(reader.read(size))
                assert response["id"] == request_id, response
                packet = response["packet"]
                if error is not None:
                    assert packet["kind"] == "error" and packet["code"] == error, packet
                    return
                assert packet["kind"] == "result", packet
                return packet["value"]

            instance = request({"op": "hello"})["instance"]
            yield peer, reader, request


def reset_view(path, revision):
    """Move the legacy owner's shared view while an upgraded connection remains open."""
    with native_connection(path) as (_, _, request):
        request({"op": "reset", "expected_revision": revision})


@contextmanager
def mcp_connection(argv, root, env, *, expect_resources=False, tasks=False, owner_exits=False):
    with subprocess.Popen(argv, cwd=root, env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as peer:
        request_id = 0
        extension = "io.modelcontextprotocol/tasks"
        metadata = {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": {"name": "owner-tasks", "version": "1"},
            "io.modelcontextprotocol/clientCapabilities": {"extensions": {extension: {}}},
        }

        def send(method, params, *, notify=False, lose_reply=False):
            nonlocal request_id
            frame = {"jsonrpc": "2.0", "method": method, "params": {**params, "_meta": metadata} if tasks else params}
            if not notify:
                request_id += 1
                frame["id"] = request_id
            if lose_reply:
                peer.stdout.close()
            peer.stdin.write(json.dumps(frame).encode() + b"\n")
            peer.stdin.flush()
            return request_id

        def receive(expected):
            assert select.select([peer.stdout], [], [], 5)[0], f"no MCP reply to request {expected}"
            line = peer.stdout.readline()
            assert line, f"MCP closed: {peer.stderr.read().decode(errors='replace')}"
            response = json.loads(line)
            assert response["id"] == expected, response
            return response

        def request(method, params):
            return receive(send(method, params))

        try:
            if tasks:
                info = request("server/discover", {})["result"]
                assert "2026-07-28" in info["supportedVersions"] and info["capabilities"]["extensions"][extension] == {}, info
            else:
                info = request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                              "clientInfo": {"name": "owner-copy", "version": "1"}})["result"]
                assert info["protocolVersion"] == "2025-11-25", info
                send("notifications/initialized", {}, notify=True)
            assert "tools" in info["capabilities"] and ("resources" in info["capabilities"]) == expect_resources, info
            yield request, send, receive
            if not owner_exits:
                peer.stdin.close()
            status = peer.wait(timeout=5)
            assert status == 0 or peer.stdout.closed, peer.stderr.read()
        finally:
            if peer.poll() is None:
                peer.kill()


def wait_output(rpc, target, stream, expected):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        page = rpc("jobs.read", {"ref": target, "view": stream, "offset": "0", "limit": 1024})
        if page.get("result", {}).get("value", {}).get("text") == expected:
            return
        time.sleep(.02)
    raise TimeoutError(f"missing {stream} from {target}: {expected!r}")


def settled(rpc, job, version):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        status = rpc("jobs.get", {"ref": job, "after": version, "wait_ms": 1000})["result"]["value"]
        if status["status"] == "snapshot" and status["value"]["job"]["settled"]:
            return status
        version = status["version"]
    raise TimeoutError(f"finite Job did not settle: {job}")


def submit_losing_reply(send, lookup, method, key, arguments, *,
                        ready=lambda receipt: receipt.get("disposition", receipt.get("state")) == "applied"):
    send("tools/call", {"name": "aw_" + method.replace(".", "_"), "arguments": {
        **arguments, "operation_key": key,
    }}, lose_reply=True)
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        found = lookup(key)
        operation = found["operation"]
        if operation:
            assert found["operation_key"] == key and operation["method"] == method, found
            receipt = operation["value"]
            if ready(receipt):
                return receipt
        time.sleep(.02)
    raise TimeoutError(f"original {method} receipt did not become ready: {key}")


def owner_env(root):
    env = {"PATH": os.environ["PATH"], "AW_BASH": shutil.which("bash")}
    for key in ("HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME",
                "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"):
        location = root / key
        location.mkdir(mode=0o700)
        env[key] = str(location)
    return env


def wait_for_socket(owner, socket_path):
    deadline = time.monotonic() + 15
    while not socket_path.exists():
        if owner.poll() is not None:
            raise RuntimeError(owner.stderr.read().decode(errors="replace"))
        if time.monotonic() > deadline:
            raise TimeoutError("owner socket did not appear")
        time.sleep(.05)


def stop_owner(owner):
    if owner.poll() is None:
        owner.send_signal(signal.SIGINT)
        try:
            owner.wait(timeout=8)
        except subprocess.TimeoutExpired:
            owner.kill()
            owner.wait()


def exercise(root, aw, copy_finite, provider, vscode=None, extra=()):
    payload = bytes(range(256)) * 128 + b"\xff\x00!"
    (root / "payload").write_bytes(payload)
    env = owner_env(root)

    socket_path = root / "owner.sock"
    attach = [aw, "attach", "--server-socket", socket_path]
    server = [aw, "agent", "--server-control", "--server-socket", socket_path,
              "--server-control-writes", "jobs.cancel,jobs.send,jobs.ack",
              "--state-dir", root / "state", "--workspace-directory", root, "--tools-root", root,
              "--tools-mode", "trusted", "--tools-allow", "bash,batch", "--tools-process-input",
              "--provider-profile", "llama",
              "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1", "--model-id", "fixture"]

    if vscode:
        from vscode_host import run_vscode

        # Same Process/Graph provider and workspace, with Turn history/read
        # capability enabled only for the editor scenario.
        server.extend(["--server-control-turn-history", "--server-control-turns"])
        with subprocess.Popen(server, cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
            try:
                wait_for_socket(owner, socket_path)
                observed = run_vscode(root, env, root, vscode, extra,
                                      settings={"awSelection.executable": str(aw), "awSelection.socket": str(socket_path)},
                                      test_host="test_jobs_host.cjs",
                                      test_env={"AW_IDE_EXECUTABLE": str(aw), "AW_IDE_SOCKET": str(socket_path)})
                assert provider.calls == 4
            finally:
                stop_owner(owner)
        # Reopen with all Control writes withdrawn; lookup only.
        server[server.index("jobs.cancel,jobs.send,jobs.ack")] = "none"
        server.extend(["--session-id", observed["session_id"]])
        with subprocess.Popen(server, cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
            try:
                wait_for_socket(owner, socket_path)
                snap = json.loads(subprocess.check_output(attach + ["--attach-snapshot"], cwd=root, env=env))
                for receipt in observed["receipts"]:
                    command = {"expected_instance": snap["instance"], "request": {
                        "v": 2, "id": "fixture", "method": "operations.get",
                        "params": {"operation_key": receipt["key"]}}}
                    result = json.loads(subprocess.check_output(
                        attach + ["--attach-control-command", observed["origin"]],
                        input=json.dumps(command).encode(), cwd=root, env=env, timeout=15))
                    assert result["value"]["operation"] == receipt["result"], result
                assert provider.calls == 4
            finally:
                stop_owner(owner)
        print("PASS: real IDE Process/Graph observation, exact raw output, stdin/EOF, cancellation and cold operation lookup.")
        return

    def run(args, data=b"", ok=True):
        proc = subprocess.run(args, input=data, capture_output=True, timeout=20, cwd=root, env=env)
        assert (proc.returncode == 0) == ok, (args, proc.stderr.decode(errors="replace"))
        return proc.stdout

    with subprocess.Popen(server, cwd=root, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner, ExitStack() as clients:
        try:
            wait_for_socket(owner, socket_path)
            origin = run(attach + ["--attach-control-origin"]).decode().strip()
            assert origin.startswith("/d:") and "/a:" in origin
            bridge = attach + ["--attach-control-stdio", origin]
            run(attach + ["--attach-control-stdio", origin + "-different"], ok=False)

            def rpc(method, params, **extra):
                frame = {"v": 2, "id": "fixture", "method": method, "params": params, **extra}
                hello, reply = map(json.loads, run(bridge, json.dumps(frame).encode() + b"\n").splitlines())
                assert hello["type"] == "hello" and reply["id"] == frame["id"]
                return reply

            def lookup(key):
                return rpc("operations.get", {"operation_key": key})["result"]["value"]

            description = rpc("system.describe", {})["result"]["value"]
            assert description["origin_agent_ref"] == origin
            assert set(description["capabilities"]["methods"]) == {
                "system.describe", "jobs.list", "jobs.get", "jobs.read", "jobs.ack",
                "jobs.cancel", "jobs.send", "operations.get",
            }
            run(attach + ["--attach-send", "Run the fixture Process."])
            snapshot = json.loads(run(attach + ["--attach-snapshot"]))
            turn, = snapshot["turns"]
            turn_ref = f"{origin}/t:{turn['id']}"
            job, = rpc("jobs.list", {"ref": turn_ref, "limit": 8})["result"]["value"]["children"]
            denied = rpc("jobs.cancel", {"ref": turn_ref}, operation_key="outside-profile")
            assert denied["error"]["code"] == "unsupported" and denied["error"]["effect_state"] == "not_started", denied
            assert lookup("outside-profile")["operation"] is None

            inspect = [aw, "mcp", "attach", "--stdio", "--server-socket", socket_path, origin]
            work = [*inspect, "--mcp-profile", "work"]
            send_only = [*work, "--mcp-writes", "jobs.send"]
            cancel_only = [*work, "--mcp-writes", "jobs.cancel"]
            mcp, send, receive = clients.enter_context(mcp_connection(inspect, root, env))

            def call(name, arguments):
                return mcp("tools/call", {"name": name, "arguments": arguments})

            catalog = {t["name"]: t for t in mcp("tools/list", {})["result"]["tools"]}
            assert set(catalog) == {"aw_system_describe", "aw_jobs_list", "aw_jobs_get",
                                    "aw_jobs_read", "aw_operations_get"}, catalog.keys()
            props = catalog["aw_jobs_read"]["inputSchema"]["properties"]
            assert props["encoding"]["const"] == "base64" and "for_ack" not in props

            def verify_work(request, selected, forbidden, arguments):
                tools = {tool["name"]: tool for tool in request("tools/list", {})["result"]["tools"]}
                assert set(tools) == set(catalog) | {selected}, tools.keys()
                props = tools["aw_jobs_read"]["inputSchema"]["properties"]
                assert ("for_ack" in props) == (selected == "aw_jobs_ack"), props
                if selected != "aw_jobs_ack":
                    read = {"ref": job + "/n:1", "view": "stderr", "offset": "0", "limit": 5, "for_ack": True}
                    denied = request("tools/call", {"name": "aw_jobs_read", "arguments": read})["result"]
                    error = denied["structuredContent"]
                    assert denied["isError"] and (error["code"], error["effect_state"]) == ("unsupported", "not_started"), denied
                key = selected + "-outside-profile"
                rejected = request("tools/call", {"name": forbidden, "arguments": {**arguments, "operation_key": key}})
                assert rejected["error"]["code"] == -32602 and lookup(key)["operation"] is None

            root_pattern = re.compile(catalog["aw_jobs_get"]["inputSchema"]["properties"]["ref"]["pattern"])
            assert root_pattern.fullmatch(job)
            assert not root_pattern.fullmatch(origin) and not root_pattern.fullmatch(job + "/n:1")
            wait_output(rpc, job, "stderr", "ready")
            status = rpc("jobs.get", {"ref": job})["result"]["value"]
            assert not status["value"]["job"]["settled"]
            watch = send("tools/call", {"name": "aw_jobs_get", "arguments": {
                "ref": job, "after": status["version"], "wait_ms": 15000,
            }})
            # The lookup must return on this same MCP connection before the Process is released.
            listed = call("aw_jobs_list", {"ref": turn_ref, "limit": 1})["result"]["structuredContent"]
            assert listed["children"] == [job]
            process_text = "one Process line λ\n"
            input_request = {"mode": "process", "ref": job, "input": {"kind": "text", "text": process_text}}
            with mcp_connection(send_only, root, env) as (request, send_work, _):
                verify_work(request, "aw_jobs_send", "aw_jobs_cancel", {"ref": job})
                receipt = submit_losing_reply(send_work, lookup, "jobs.send", "process-input", input_request)
            assert receipt["value"]["input"] == "text" and receipt["value"]["target"] == job
            eof = rpc("jobs.send", {"mode": "process", "ref": job, "input": {"kind": "eof"}},
                      operation_key="process-eof")["result"]["value"]
            assert eof["disposition"] == "applied" and eof["value"]["input"] == "eof"
            changed = receive(watch)["result"]["structuredContent"]
            assert changed["status"] == "snapshot" and changed["version"] != status["version"]
            status = settled(rpc, job, status["version"])
            assert status["value"]["job"]["state"] == "ok"
            assert (root / "process-input").read_bytes() == process_text.encode()

            db = root / "copy.sqlite"
            args = [db, "fixture/local", origin, job + "/n:1", "stdout"]
            run([copy_finite, *args, "--", *bridge])
            assert run([copy_finite, "--export", db], ok=False) == b""

            observed = call("aw_jobs_get", {"ref": job})["result"]["structuredContent"]
            assert observed["value"]["job"]["settled"] and observed["version"] == status["version"]

            with sqlite3.connect(db) as sink:
                offset, key = sink.execute("SELECT copied, ack_key FROM aw_copy").fetchone()
            original = lookup(key)
            assert original["operation"]["method"] == "jobs.ack"
            assert original["operation"]["value"]["disposition"] == "applied"
            assert call("aw_operations_get", {"operation_key": key})["result"]["structuredContent"] == original

            read = {"ref": job + "/n:1", "view": "stdout", "offset": str(offset), "limit": 257, "encoding": "base64"}
            page = call("aw_jobs_read", read)["result"]["structuredContent"]
            end = offset + read["limit"]
            assert base64.b64decode(page["base64"], validate=True) == payload[offset:end]
            assert page["next_offset"] == str(end)
            rejected = call("aw_jobs_read", {**read, "for_ack": True})["result"]
            assert rejected["isError"] and rejected["structuredContent"]["code"] == "unsupported"
            assert rejected["structuredContent"]["effect_state"] == "not_started"
            ack = {"ref": read["ref"], "boundary": {"mode": "through", "stream": "stdout", "through": str(end)}}
            assert call("aw_jobs_ack", {**ack, "operation_key": "inspect-ack"})["error"]["code"] == -32602
            assert lookup("inspect-ack")["operation"] is None
            # The real writer cannot ACK the bytes that Inspect just read.
            assert rpc("jobs.ack", ack, operation_key="uncredited")["result"]["value"]["disposition"] == "failed"

            work_key = "mcp-second-page"
            with mcp_connection(work, root, env) as (request, send_work, _):
                verify_work(request, "aw_jobs_ack", "aw_jobs_send", input_request)

                def deliver(**params):
                    return request("tools/call", {"name": "aw_jobs_read", "arguments": {
                        "ref": read["ref"], "view": "stdout", "for_ack": True, **params,
                    }})["result"]["structuredContent"]

                text = deliver(offset=str(offset), limit=128)
                binary = deliver(offset=text["next_offset"], limit=129, encoding="base64")
                received = text["text"].encode() + base64.b64decode(binary["base64"], validate=True)
                assert received == payload[offset:end] and binary["next_offset"] == str(end)

                # Hand the same application checkpoint to Rust, including the unconfirmed ACK.
                with sqlite3.connect(db) as sink:
                    sink.execute("INSERT INTO aw_copy_chunk(start,bytes) VALUES(?,?)", (offset, received))
                    checkpoint = sink.execute("UPDATE aw_copy SET copied=?,ack_key=? WHERE copied=? AND finished=0",
                                              (end, work_key, offset))
                    assert checkpoint.rowcount == 1

                def inspect_receipt(key):
                    return call("aw_operations_get", {"operation_key": key})["result"]["structuredContent"]

                applied = submit_losing_reply(send_work, inspect_receipt, "jobs.ack", work_key, ack)
                assert applied["value"]["boundary"] == ack["boundary"]

            # Ordinary Rust resume looks up the exact saved key and fails if the receipt is absent.
            run([copy_finite, *args, "--socket", socket_path])
            all_work = [*work, "--mcp-writes", "jobs.cancel,jobs.send,jobs.ack"]
            fresh_work, _, _ = clients.enter_context(mcp_connection(all_work, root, env))
            assert run([copy_finite, "--export", db]) == payload
            run(attach + ["--attach-send", "Start the interactive Graph."])
            snapshot = json.loads(run(attach + ["--attach-snapshot"]))
            graph_turn, = [row["id"] for row in snapshot["turns"] if row["id"] != turn["id"]]
            graph, = rpc("jobs.list", {"ref": f"{origin}/t:{graph_turn}", "limit": 1})["result"]["value"]["children"]
            graph_status = rpc("jobs.get", {"ref": graph})["result"]["value"]
            assert graph_status["value"]["job"]["kind"] == "graph" and not graph_status["value"]["job"]["settled"]
            node = graph + "/n:1"
            wait_output(rpc, node, "stderr", "ready")
            graph_text = "one Graph line λ\n"
            graph_send = {"mode": "process", "ref": node, "input": {"kind": "text", "text": graph_text}}
            for tool, args_ in [("aw_jobs_send", graph_send), ("aw_jobs_cancel", {"ref": graph})]:
                assert call(tool, {**args_, "operation_key": "inspect-denied"})["error"]["code"] == -32602
            assert lookup("inspect-denied")["operation"] is None
            with mcp_connection(send_only, root, env) as (request, _, _):
                for key, input_ in [("graph-input", graph_send["input"]), ("graph-eof", {"kind": "eof"})]:
                    sent = request("tools/call", {"name": "aw_jobs_send", "arguments": {
                        **graph_send, "input": input_, "operation_key": key,
                    }})["result"]["structuredContent"]
                    assert sent["disposition"] == "applied" and sent["value"]["input"] == input_["kind"]
            wait_output(rpc, node, "stdout", graph_text + "<EOF>")
            with mcp_connection(cancel_only, root, env) as (request, send_work, _):
                verify_work(request, "aw_jobs_cancel", "aw_jobs_send", graph_send)
                accepted = submit_losing_reply(send_work, lookup, "jobs.cancel", "stop-graph", {"ref": graph})
            assert accepted["state"] == "applied" and accepted["ref"] == graph
            assert settled(rpc, graph, graph_status["version"])["value"]["job"]["state"] == "cancelled"
            # The legacy view change must also fence an already-upgraded byte stream.
            with subprocess.Popen(bridge, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, cwd=root, env=env) as held:
                try:
                    assert select.select([held.stdout], [], [], 5)[0], "missing Control hello"
                    assert json.loads(held.stdout.readline())["type"] == "hello"
                    reset_view(socket_path, snapshot["revision"])
                    request = {"v": 2, "id": "stale", "method": "jobs.read",
                               "params": {"ref": job, "offset": "0", "limit": 1, "view": "stdout"}}
                    out, err = held.communicate(json.dumps(request).encode() + b"\n", timeout=5)
                    assert held.returncode == 0, err
                    assert json.loads(out)["error"]["code"] == "unavailable", out
                finally:
                    if held.poll() is None:
                        held.kill()
                        held.wait()
            stale = call("aw_jobs_read", read)["result"]
            assert stale["isError"] and stale["structuredContent"]["code"] == "unavailable", stale
            for tool, arguments in [("aw_jobs_ack", ack), ("aw_jobs_send", graph_send), ("aw_jobs_cancel", {"ref": graph})]:
                stale = fresh_work("tools/call", {"name": tool, "arguments": {
                    **arguments, "operation_key": tool + "-after-reset",
                }})["result"]["structuredContent"]
                assert (stale["code"], stale["effect_state"]) == ("unavailable", "not_started"), stale
            clients.close()
            run(inspect, ok=False)
            run(bridge, ok=False)
            assert json.loads(run(attach + ["--attach-snapshot"]))["saved"] != snapshot["saved"]
            assert provider.calls == 4
        finally:
            stop_owner(owner)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--copy", type=Path, help="Rust finite-copy binary (ordinary SDK/MCP fixture)")
    parser.add_argument("--vscode", type=Path, help="Optional real desktop Job workflow")
    parser.add_argument("--vscode-arg", action="append", default=[])
    args = parser.parse_args()
    if not args.copy and not args.vscode:
        parser.error("Select --copy or --vscode")
    with tempfile.TemporaryDirectory(prefix="aw-owner-") as directory, HTTPServer(("127.0.0.1", 0), Provider) as provider:
        provider.calls = 0
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), args.aw.resolve(), args.copy.resolve() if args.copy else None, provider,
                     args.vscode.resolve() if args.vscode else None, args.vscode_arg)
        finally:
            provider.shutdown()
    if not args.vscode:
        print("stock owner attachment: 32,771-byte copy, interactive Process/Graph stdin, cancellation and lost replies verified")
