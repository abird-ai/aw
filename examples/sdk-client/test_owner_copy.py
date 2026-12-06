"""Run the stock Linux owner, attach CLI and copy_finite against a loopback provider."""
import argparse
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import select
import shutil
import socket
import signal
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
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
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

            status = rpc("jobs.get", {"ref": job})["result"]["value"]
            assert not status["value"]["job"]["settled"]
            (root / "release").touch()
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                status = rpc("jobs.get", {"ref": job, "after": status["version"], "wait_ms": 1000})["result"]["value"]
                if status["status"] == "snapshot" and status["value"]["job"]["settled"]:
                    break
            else:
                raise TimeoutError("Process did not settle")

            db = root / "copy.sqlite"
            args = [db, "fixture/local", origin, job + "/n:1", "stdout"]
            run([copy_finite, *args, "--socket", socket_path])
            assert run([copy_finite, "--export", db], ok=False) == b""
            run([copy_finite, "--pages", "2", *args, "--", *bridge])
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
    print("stock owner attachment: 32,771 bytes verified across reconnect")
