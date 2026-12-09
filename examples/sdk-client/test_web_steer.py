"""Qualify same-Turn web steering with a running Process, lost reply and cold receipt lookup."""
import argparse
from contextlib import contextmanager
from http.client import HTTPConnection
from http.server import HTTPServer
import json
from pathlib import Path
import re
import secrets
import socket
import subprocess
import tempfile
import threading
import time
from urllib.parse import urlsplit
from uuid import uuid4

from test_owner_copy import Provider, mcp_connection, owner_env, stop_owner


STEER = "Include the workspace marker in the final answer."
PROMPT = "Run the workspace worker and report its result."


class CodingProvider(Provider):
    def respond(self, request, number):
        self.server.transcript.append(request["messages"])
        if number == 1:
            self.completion(tool=("bash", {"command": "sh worker.sh", "timeout_secs": 40}))
            return
        messages = request["messages"]
        output = " ".join(str(m.get("content")) for m in messages if m["role"] == "tool")
        match = re.search(r"AW-MARKER-[0-9a-f]{24}", output)
        self.completion(answer=match.group() if match else "Worker output missing.")


class BrowserClient:
    def __init__(self, origin):
        self.origin = origin
        self.cookie = None

    def api(self, path, data=None, *, status=200, drop_reply=False):
        peer = HTTPConnection(urlsplit(self.origin).netloc, timeout=8)
        headers = {"Origin": self.origin, "Content-Type": "application/json"}
        if self.cookie:
            headers["Cookie"] = self.cookie
        try:
            peer.request("GET" if data is None else "POST", "/api/" + path,
                         body=None if data is None else json.dumps(data).encode(), headers=headers)
            if drop_reply:
                # Wait for the server to start replying, then close without consuming its response.
                assert peer.sock.recv(1, socket.MSG_PEEK), "owner closed before replying"
                return
            response = peer.getresponse()
            if path == "pair" and response.status == 200:
                self.cookie = response.getheader("Set-Cookie").split(";", 1)[0]
            body = response.read()
            assert response.status == status, (path, response.status, body[:1200])
            if response.getheader("Content-Disposition") == "attachment":
                return body
            return json.loads(body)
        finally:
            peer.close()


@contextmanager
def BrowserOwner(root, aw, provider, env, *, session_id=None, tools_allow="bash", single_user=False,
                 profile="llama", extra_args=(), workspace=None):
    workspace = root if workspace is None else workspace
    log = root / "owner-log"
    if single_user:
        args = [aw, "web"]
    else:
        args = [aw, "agent", "--web-serve", "--web-allow-tools", "--server-control",
                "--server-control-turns", "--server-control-writes", "none", "--server-socket", root / "owner.sock",
                "--provider-profile", profile, "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1",
                "--model-id", "fixture"]
    args.extend(["--web-listen", "127.0.0.1:0", "--state-dir", root / "state", "--workspace-directory", workspace,
                 "--tools-root", workspace])
    if not single_user:
        args.extend(["--tools-mode", "trusted", "--tools-allow", tools_allow])
    args.extend(extra_args)
    if session_id is not None:
        args.extend(["--session-id", session_id])
    with log.open("wb") as stderr, subprocess.Popen(
            args, cwd=root, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=stderr) as owner:
        try:
            def bootstrap():
                diagnostic = log.read_text(errors="replace")
                if owner.poll() is not None:
                    raise RuntimeError(re.sub(r"(Pairing code[^\n]*: )\S+", r"\1<redacted>", diagnostic))
                address = re.search(r"aw web: (http://127\.0\.0\.1:\d+)", diagnostic)
                pairing = re.search(r"Pairing code [^\n]*: ([^\s]+)", diagnostic)
                if address and (single_user or pairing):
                    return address.group(1), pairing.group(1) if pairing else None
                return None

            origin, code = until(bootstrap, "web owner startup")
            client = BrowserClient(origin)
            if code:
                client.api("pair", {"code": code})
            yield client
        finally:
            stop_owner(owner)


def until(read, purpose, timeout=12):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = read()
        if value:
            return value
        time.sleep(.05)
    raise TimeoutError(purpose)


def workspace(root):
    marker = "AW-MARKER-" + secrets.token_hex(12)
    (root / "marker").write_text(marker + "\n")
    (root / "worker.sh").write_text(
        "set -eu\nprintf run >>tool-started\n"
        "while [ ! -f release-tool ]; do sleep 0.1; done\ncat marker\n")
    return marker


def exercise(root, aw, provider):
    env = owner_env(root)
    marker = workspace(root)
    request_id, key = str(uuid4()), str(uuid4())
    ids = {"request_id": request_id, "key": key}
    inspect = {"action": "inspect", **ids}
    with BrowserOwner(root, aw, provider, env) as client:
        snap = client.api("session")
        command = {"request_id": request_id, "expected_revision": snap["revision"], "prompt": PROMPT,
                   "session_id": snap["saved"]["session_id"], "branch_id": snap["saved"]["branch_id"]}
        accepted = client.api("prompts", command, status=202)
        try:
            def running_tool():
                snap = client.api("session")
                if snap["pending"] is None:
                    raise AssertionError(("Turn ended before the Process started", snap["last_error"],
                                          [(t["outcome"], t["answer"]) for t in snap["turns"]]))
                return snap["pending"] if (root / "tool-started").exists() else None

            pending = until(running_tool, "real foreground Process to start")
            target = pending["steer"]
            assert target["request_id"] == request_id and pending["run_id"] == accepted["run_id"]
            lookup = {"request_id": request_id}
            receipt = client.api("prompts/receipt", lookup)["receipt"]
            assert receipt["input_id"] and receipt["turn_id"] == target["turn_id"], receipt
            status = client.api("prompts/steer", inspect)
            assert status["add"] is None and status["send"] is None and status["delivery"] is None, status
            send = {**ids, **target, "action": "send", "expected_instance": snap["instance"],
                    "run_id": pending["run_id"], "inputs_revision": status["inputs_revision"], "text": STEER}
            client.api("prompts/steer", {**send, "turn_id": target["turn_id"] + 1}, status=409)
            client.api("prompts/steer", {**send, "expected_instance": "old-owner"}, status=409)
            assert client.api("prompts/steer", inspect)["add"] is None
            client.api("prompts/steer", send, drop_reply=True)

            def accepted_steer():
                found = client.api("prompts/steer", inspect)
                return found if found["delivery"] == "accepted" else None

            ack = until(accepted_steer, "lost steer reply to become observable")
            origin = ack["send"]["agent_ref"]
            turn_ref = f"{origin}/t:{target['turn_id']}"
            mcp = [aw, "mcp", "attach", "--stdio", "--server-socket", root / "owner.sock",
                   origin, "--mcp-turn", turn_ref]

            def observe_turn():
                with mcp_connection(mcp, root, env) as (call, _, _):
                    result = call("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": turn_ref}})
                    job = result["result"]["structuredContent"]["value"]["job"]
                    assert job["execution_ref"] == turn_ref
                    return job["observation"]

            assert observe_turn()["status"] == "running"
            replay = client.api("prompts/steer", send)
            assert ack == replay, (ack, replay)
            client.api("prompts/steer", {**send, "text": "a different steer"}, status=409)
            assert provider.calls == 1
        finally:
            (root / "release-tool").touch()

        def settled():
            found = client.api("prompts/receipt", lookup)["receipt"]
            return found if found["state"] == "settled" else None

        original = until(settled, "original Turn to settle")
        assert original["input_id"] == receipt["input_id"] and original["turn_id"] == receipt["turn_id"]
        delivered = client.api("prompts/steer", inspect)
        assert delivered["delivery"] == "applied", delivered
        turn, = client.api("session")["turns"]
        assert turn["id"] == target["turn_id"] and turn["answer"] == marker, (turn["outcome"], turn["answer"])
        observed = observe_turn()
        assert observed["status"] == "completed" and observed["result"]["answer"] == marker, observed
        assert (root / "tool-started").read_text() == "run"
        assert provider.calls == 2, provider.calls
        users = [m["content"] for m in provider.transcript[-1] if m["role"] == "user"]
        assert users == [PROMPT, STEER], users
    with BrowserOwner(root, aw, provider, env) as restored:
        assert restored.api("prompts/receipt", lookup)["receipt"] == original
        assert restored.api("prompts/steer", inspect) == delivered
        restored.api("prompts/steer", send, status=409)
        assert restored.api("prompts", command, status=202)["run_id"] == original["run_id"]
        assert provider.calls == 2 and (root / "tool-started").read_text() == "run"
    print("PASS: one original Input, one applied steer, one Turn, one real Process, two model requests; "
          "lost send reply, exact replay, stale target rejection, applied steer, MCP observation, cold lookup.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    aw = parser.parse_args().aw.resolve()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), CodingProvider) as provider:
        provider.calls, provider.transcript = 0, []
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(tmp), aw, provider)
        finally:
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
