"""Exercise Rust, CLI and MCP consumers of one stock Linux owner and Process."""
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
    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.calls += 1
        if self.server.calls == 1:
            assert "bash" in [tool["function"]["name"] for tool in request["tools"]]
            args = {"command": "while [[ ! -f release ]]; do sleep 0.05; done; cat payload",
                    "background": True, "timeout_secs": 60}
            delta = {"tool_calls": [{"index": 0, "id": "call_bash", "type": "function",
                                     "function": {"name": "bash", "arguments": json.dumps(args)}}]}
            finish = "tool_calls"
        else:
            assert self.server.calls == 2
            delta, finish = {"content": "Process started."}, "stop"
        chunks = [{"choices": [{"index": 0, "delta": delta}]},
                  {"choices": [{"index": 0, "delta": {}, "finish_reason": finish}]}]
        body = ("".join(f"data: {json.dumps(c)}\n\n" for c in chunks) + "data: [DONE]\n\n").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def reset_view(path, revision):
    """Move the legacy owner's shared view while an upgraded connection remains open."""
    with socket.socket(socket.AF_UNIX) as peer:
        peer.settimeout(5)
        peer.connect(str(path))
        with peer.makefile("rb") as reader:
            def request(id_, instance, command):
                frame = json.dumps({"version": 1, "id": id_, "expected_instance": instance,
                                    "command": command}).encode()
                peer.sendall(len(frame).to_bytes(4, "big") + frame)
                size = int.from_bytes(reader.read(4), "big")
                assert 0 < size <= 32 * 1024 * 1024
                response = json.loads(reader.read(size))
                assert response["id"] == id_ and response["packet"]["kind"] == "result", response
                return response["packet"]["value"]
            hello = request(1, None, {"op": "hello"})
            request(2, hello["instance"], {"op": "reset", "expected_revision": revision})


@contextmanager
def mcp_connection(argv, root, env):
    with subprocess.Popen(argv, cwd=root, env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as peer:
        request_id = 0

        def send(method, params, *, notify=False, lose_reply=False):
            nonlocal request_id
            frame = {"jsonrpc": "2.0", "method": method, "params": params}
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
            init = request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                          "clientInfo": {"name": "owner-copy", "version": "1"}})["result"]
            assert init["protocolVersion"] == "2025-11-25" and "tools" in init["capabilities"]
            assert "resources" not in init["capabilities"]
            send("notifications/initialized", {}, notify=True)
            yield request, send, receive
            peer.stdin.close()
            status = peer.wait(timeout=5)
            assert status == 0 or peer.stdout.closed, peer.stderr.read()
        finally:
            if peer.poll() is None:
                peer.kill()


def exercise(root, aw, copy_finite, provider):
    payload = bytes(range(256)) * 128 + b"\xff\x00!"
    (root / "payload").write_bytes(payload)
    env = {"PATH": os.environ["PATH"], "AW_BASH": shutil.which("bash")}
    for key in ("HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME",
                "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"):
        location = root / key
        location.mkdir(mode=0o700)
        env[key] = str(location)

    socket_path = root / "owner.sock"
    attach = [aw, "attach", "--server-socket", socket_path]
    server = [aw, "agent", "--server-control", "--server-socket", socket_path,
              "--state-dir", root / "state", "--workspace-directory", root, "--tools-root", root,
              "--tools-mode", "trusted", "--tools-allow", "bash", "--provider-profile", "llama",
              "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1", "--model-id", "fixture"]

    def run(args, data=b"", ok=True):
        proc = subprocess.run(args, input=data, capture_output=True, timeout=20, cwd=root, env=env)
        assert (proc.returncode == 0) == ok, (args, proc.stderr.decode(errors="replace"))
        return proc.stdout

    with subprocess.Popen(server, cwd=root, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner, ExitStack() as clients:
        try:
            deadline = time.monotonic() + 15
            while not socket_path.exists():
                if owner.poll() is not None:
                    raise RuntimeError(owner.stderr.read().decode(errors="replace"))
                if time.monotonic() > deadline:
                    raise TimeoutError("owner socket did not appear")
                time.sleep(.05)
            origin = run(attach + ["--attach-control-origin"]).decode().strip()
            assert origin.startswith("/d:") and "/a:" in origin
            bridge = attach + ["--attach-control-stdio", origin]
            run(attach + ["--attach-control-stdio", origin + "-different"], ok=False)

            def rpc(method, params, **extra):
                frame = {"v": 2, "id": "fixture", "method": method, "params": params, **extra}
                hello, reply = map(json.loads, run(bridge, json.dumps(frame).encode() + b"\n").splitlines())
                assert hello["type"] == "hello" and reply["id"] == frame["id"]
                return reply

            description = rpc("system.describe", {})["result"]["value"]
            assert description["origin_agent_ref"] == origin
            assert set(description["capabilities"]["methods"]) == {
                "system.describe", "jobs.list", "jobs.get", "jobs.read", "jobs.ack", "operations.get"
            }
            run(attach + ["--attach-send", "Run the fixture Process."])
            snapshot = json.loads(run(attach + ["--attach-snapshot"]))
            turn, = snapshot["turns"]
            turn_ref = f"{origin}/t:{turn['id']}"
            job, = rpc("jobs.list", {"ref": turn_ref, "limit": 8})["result"]["value"]["children"]
            denied = rpc("jobs.cancel", {"ref": job}, operation_key="outside-profile")
            assert denied["error"]["code"] == "unsupported" and denied["error"]["effect_state"] == "not_started", denied
            assert rpc("operations.get", {"operation_key": "outside-profile"})["result"]["value"]["operation"] is None

            inspect = [aw, "mcp", "attach", "--stdio", "--server-socket", socket_path, origin]
            mcp, send, receive = clients.enter_context(mcp_connection(inspect, root, env))

            def call(name, arguments):
                return mcp("tools/call", {"name": name, "arguments": arguments})

            catalog = {t["name"]: t for t in mcp("tools/list", {})["result"]["tools"]}
            assert set(catalog) == {"aw_system_describe", "aw_jobs_list", "aw_jobs_get",
                                    "aw_jobs_read", "aw_operations_get"}, catalog.keys()
            props = catalog["aw_jobs_read"]["inputSchema"]["properties"]
            assert props["encoding"]["const"] == "base64" and "for_ack" not in props
            root_pattern = re.compile(catalog["aw_jobs_get"]["inputSchema"]["properties"]["ref"]["pattern"])
            assert root_pattern.fullmatch(job)
            assert not root_pattern.fullmatch(origin) and not root_pattern.fullmatch(job + "/n:1")
            status = rpc("jobs.get", {"ref": job})["result"]["value"]
            assert not status["value"]["job"]["settled"]
            watch = send("tools/call", {"name": "aw_jobs_get", "arguments": {
                "ref": job, "after": status["version"], "wait_ms": 15000,
            }})
            # The lookup must return on this same MCP connection before the Process is released.
            listed = call("aw_jobs_list", {"ref": turn_ref, "limit": 1})["result"]["structuredContent"]
            assert listed["children"] == [job]
            (root / "release").touch()
            changed = receive(watch)["result"]["structuredContent"]
            assert changed["status"] == "snapshot" and changed["version"] != status["version"]
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                status = rpc("jobs.get", {"ref": job, "after": status["version"], "wait_ms": 1000})["result"]["value"]
                if status["status"] == "snapshot" and status["value"]["job"]["settled"]:
                    break
            else:
                raise TimeoutError("Process did not settle")

            db = root / "copy.sqlite"
            args = [db, "fixture/local", origin, job + "/n:1", "stdout"]
            run([copy_finite, *args, "--", *bridge])
            assert run([copy_finite, "--export", db], ok=False) == b""

            observed = call("aw_jobs_get", {"ref": job})["result"]["structuredContent"]
            assert observed["value"]["job"]["settled"] and observed["version"] == status["version"]

            with sqlite3.connect(db) as sink:
                offset, key = sink.execute("SELECT copied, ack_key FROM aw_copy").fetchone()
            original = rpc("operations.get", {"operation_key": key})["result"]["value"]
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
            assert rpc("operations.get", {"operation_key": "inspect-ack"})["result"]["value"]["operation"] is None
            # The real writer cannot ACK the bytes that Inspect just read.
            assert rpc("jobs.ack", ack, operation_key="uncredited")["result"]["value"]["disposition"] == "failed"

            work = [*inspect, "--mcp-profile", "work"]
            work_key = "mcp-second-page"
            with mcp_connection(work, root, env) as (request, send_work, _):
                work_catalog = {t["name"]: t for t in request("tools/list", {})["result"]["tools"]}
                assert set(work_catalog) == set(catalog) | {"aw_jobs_ack"}
                assert work_catalog["aw_jobs_read"]["inputSchema"]["properties"]["for_ack"]["const"] is True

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
                send_work("tools/call", {"name": "aw_jobs_ack", "arguments": {
                    **ack, "operation_key": work_key,
                }}, lose_reply=True)
                # The reply pipe is gone. Recover only from the original operation owner.
                deadline = time.monotonic() + 5
                while time.monotonic() < deadline:
                    found = call("aw_operations_get", {"operation_key": work_key})["result"]["structuredContent"]
                    operation = found["operation"]
                    if operation and operation["value"]["disposition"] == "applied":
                        break
                    time.sleep(.02)
                else:
                    raise TimeoutError("MCP Work ACK did not reach original custody")
                assert operation["method"] == "jobs.ack"
                assert operation["value"]["value"]["boundary"] == ack["boundary"]

            # Ordinary Rust resume looks up the exact saved key and fails if the receipt is absent.
            run([copy_finite, *args, "--socket", socket_path])
            fresh_work, _, _ = clients.enter_context(mcp_connection(work, root, env))
            assert run([copy_finite, "--export", db]) == payload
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
            stale_ack = fresh_work("tools/call", {"name": "aw_jobs_ack", "arguments": {
                **ack, "operation_key": "after-reset",
            }})["result"]
            assert stale_ack["isError"] and stale_ack["structuredContent"]["code"] == "unavailable", stale_ack
            assert stale_ack["structuredContent"]["effect_state"] == "not_started", stale_ack
            clients.close()
            run(inspect, ok=False)
            run(bridge, ok=False)
            assert json.loads(run(attach + ["--attach-snapshot"]))["saved"] != snapshot["saved"]
            assert provider.calls == 2
        finally:
            (root / "release").touch()
            if owner.poll() is None:
                owner.send_signal(signal.SIGINT)
                try:
                    owner.wait(timeout=8)
                except subprocess.TimeoutExpired:
                    owner.kill()
                    owner.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--copy", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-owner-") as directory, HTTPServer(("127.0.0.1", 0), Provider) as provider:
        provider.calls = 0
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), args.aw.resolve(), args.copy.resolve(), provider)
        finally:
            provider.shutdown()
    print("stock owner attachment: 32,771-byte copy verified; Rust recovered the MCP Work ACK after a lost reply")
