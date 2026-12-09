"""Run a private browser follow-up across disconnect or explicit cold resume on a stock owner."""
import argparse
from http.server import HTTPServer
from pathlib import Path
import re
import secrets
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import mcp_connection, owner_env
from test_web_steer import BrowserOwner, CodingProvider, PROMPT, until, workspace


FOLLOWUP = "Read the separate follow-up marker in a new Turn."


class FollowupProvider(CodingProvider):
    def respond(self, request, number):
        messages = request["messages"]
        user = max(i for i, message in enumerate(messages) if message["role"] == "user")
        if messages[user]["content"] != FOLLOWUP:
            return super().respond(request, number)
        self.server.transcript.append(messages)
        tools = [m["content"] for m in messages[user + 1:] if m["role"] == "tool"]
        if not tools:
            self.completion(tool=("bash", {"command": "sh followup.sh", "timeout_secs": 40}))
            return
        marker = re.search(r"AW-FOLLOW-[0-9a-f]{24}", str(tools))
        self.completion(answer=marker.group() if marker else "Follow-up marker missing.")


def exercise(root, aw, provider, restart):
    env = owner_env(root)
    first_marker = workspace(root)
    second_marker = "AW-FOLLOW-" + secrets.token_hex(12)
    (root / "followup-marker").write_text(second_marker + "\n")
    (root / "followup.sh").write_text(
        "set -eu\nprintf run >>followup-started\n"
        "while [ ! -f release-followup ]; do sleep 0.1; done\ncat followup-marker\n")
    request_id = str(uuid4())
    inspect = {"action": "inspect", "request_id": request_id, "key": str(uuid4())}
    path = "prompts/followup"

    def queue(client):
        return client.api(path, inspect)["queue"]

    def completed(client):
        item = queue(client)
        return item if item["state"] == "settled" else None

    def observe(turn_id):
        turn_ref = f"{origin}/t:{turn_id}"
        args = [aw, "mcp", "attach", "--stdio", "--server-socket", root / "owner.sock", origin,
                "--mcp-turn", turn_ref]
        with mcp_connection(args, root, env) as (call, _, _):
            result = call("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": turn_ref}})
            observed = result["result"]["structuredContent"]["value"]["job"]
            assert observed["execution_ref"] == turn_ref
            return observed["observation"]

    def verify(client):
        try:
            until(lambda: (root / "followup-started").exists(), "second Process to start")
            running = queue(client)
            assert running["state"] == "accepted" and running["request_id"] == pending["request_id"], running
            assert running["turn_id"] is not None and running["turn_id"] != first_turn, running
            assert observe(running["turn_id"])["status"] == "running"
            client.api(path, send, status=409)
        finally:
            (root / "release-followup").touch()
        item = until(lambda: completed(client), "original follow-up to settle")
        assert item["request_id"] == running["request_id"] and item["turn_id"] == running["turn_id"]
        snapshot = until(lambda: ready_snapshot(client), "two settled foreground Turns")
        first, second = snapshot["turns"]
        assert first["id"] == first_turn and second["id"] == item["turn_id"], item
        assert second["prompt"] == FOLLOWUP and second["answer"] == second_marker, second["outcome"]
        if not restart:
            assert first["answer"] == first_marker, first["outcome"]
        finished = observe(item["turn_id"])
        assert finished["status"] == "completed" and finished["result"]["answer"] == second_marker
        calls = 3 if restart else 4
        assert provider.calls == calls, provider.calls
        assert (root / "followup-started").read_text() == (root / "tool-started").read_text() == "run"
        resume = {**inspect, "action": "resume", "expected_instance": snapshot["instance"],
                  "expected_revision": snapshot["revision"]}
        client.api(path, resume, status=409)
        assert queue(client) == item and provider.calls == calls

    def ready_snapshot(client):
        snap = client.api("session")
        return snap if not snap["busy"] and len(snap["turns"]) == 2 else None

    with BrowserOwner(root, aw, provider, env) as client:
        snap = client.api("session")
        saved = snap["saved"]
        first = client.api("prompts", {"request_id": request_id, "expected_revision": snap["revision"],
                           "session_id": saved["session_id"], "branch_id": saved["branch_id"],
                           "prompt": PROMPT}, status=202)
        until(lambda: (root / "tool-started").exists(), "first foreground Process")
        first_turn = client.api("session")["pending"]["steer"]["turn_id"]
        status = client.api(path, inspect)
        assert status["queue"] is None and status["add"] is None and status["send"] is None
        send = {**inspect, "action": "send", "expected_instance": snap["instance"], "turn_id": first_turn,
                "run_id": first["run_id"], "inputs_revision": status["inputs_revision"], "text": FOLLOWUP}
        client.api(path, {**send, "turn_id": first_turn + 1}, status=409)
        assert client.api(path, inspect)["add"] is None
        client.api(path, send, drop_reply=True)
        status = client.api(path, inspect)
        pending = status["queue"]
        origin = status["send"]["agent_ref"]
        assert pending["state"] == "pending" and pending["turn_id"] is None, pending
        assert (status["session_id"], status["branch_id"]) == (saved["session_id"], saved["branch_id"])
        assert client.api("prompts/steer", inspect)["send"] is None
        assert client.api(path, send)["queue"] == pending
        client.api(path, {**send, "text": "replace the queued instruction"}, status=409)
        assert provider.calls == 1 and not (root / "followup-started").exists()
        if restart:
            client.api("cancel", {"expected_instance": snap["instance"], "run_id": first["run_id"]})
            until(lambda: not client.api("session")["busy"], "cancelled original Turn")
            assert queue(client) == pending and provider.calls == 1
        else:
            # All browser connections are closed. The owner must drive the second Input itself.
            (root / "release-tool").touch()
            verify(client)
    if restart:
        with BrowserOwner(root, aw, provider, env) as other:
            view = other.api("session")
            assert view["saved"]["session_id"] != saved["session_id"]
            assert queue(other) == pending
            other.api(path, {**inspect, "action": "resume", "expected_instance": view["instance"],
                             "expected_revision": view["revision"]}, status=409)
            assert provider.calls == 1
        with BrowserOwner(root, aw, provider, env, session_id=saved["session_id"]) as reopened:
            snap = reopened.api("session")
            assert queue(reopened) == pending and provider.calls == 1
            assert snap["needs_reconciliation"], "a stopped Process must retain its inspection gate"
            blocked = {**inspect, "action": "resume", "expected_instance": snap["instance"],
                       "expected_revision": snap["revision"]}
            reopened.api(path, blocked, status=409)
            assert observe(first_turn)["status"] == "cancelled"
            assert (root / "tool-started").read_text() == "run"
            assert not (root / "release-tool").exists() and not (root / "followup-started").exists()
            assert queue(reopened) == pending and provider.calls == 1
            # The fixture worker can only append its start marker and read after release.
            # Inspect those effects before explicitly acknowledging the stopped Turn.
            ack = {"expected_revision": snap["revision"], "expected_instance": snap["instance"],
                   "session_id": saved["session_id"], "branch_id": saved["branch_id"],
                   "confirmed_inspected": True}
            reopened.api("acknowledge", {**ack, "expected_instance": send["expected_instance"]}, status=409)
            assert reopened.api("session")["needs_reconciliation"]
            snap = reopened.api("acknowledge", ack)
            assert not snap["needs_reconciliation"]
            resume = {**inspect, "action": "resume", "expected_instance": snap["instance"],
                      "expected_revision": snap["revision"]}
            reopened.api(path, {**resume, "expected_instance": send["expected_instance"]}, status=409)
            reopened.api(path, {**resume, "expected_revision": snap["revision"] + 1}, status=409)
            assert queue(reopened) == pending and provider.calls == 1
            reopened.api(path, resume, drop_reply=True)
            verify(reopened)
    print(f"PASS ({'cold resume' if restart else 'browser disconnect'}): two separate Turns, "
          f"one queued Input, one follow-up Process, {provider.calls} provider requests, matching MCP result.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--restart", action="store_true", help="Stop the parent, restart, then resume the original queue entry.")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), FollowupProvider) as provider:
        provider.calls, provider.transcript = 0, []
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(tmp), args.aw.resolve(), provider, args.restart)
        finally:
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
