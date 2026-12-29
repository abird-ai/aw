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
from test_web_steer import BrowserOwner, CodingProvider, PROMPT, composer_api, run_composer_ide, until, workspace


FOLLOWUP = "Read the separate follow-up marker in a new Turn."
REVIEW = "Review the previous answer without running another command."


class FollowupProvider(CodingProvider):
    def respond(self, request, number):
        messages = request["messages"]
        user = max(i for i, message in enumerate(messages) if message["role"] == "user")
        if messages[user]["content"] == REVIEW:
            self.server.transcript.append(messages)
            self.completion(answer="Review complete.")
            return
        if messages[user]["content"] != FOLLOWUP:
            return super().respond(request, number)
        self.server.transcript.append(messages)
        tools = [m["content"] for m in messages[user + 1:] if m["role"] == "tool"]
        if not tools:
            self.completion(tool=("bash", {"command": "sh followup.sh", "timeout_secs": 40}))
            return
        marker = re.search(r"AW-FOLLOW-[0-9a-f]{24}", str(tools))
        self.completion(answer=marker.group() if marker else "Follow-up marker missing.")


def exercise(root, aw, provider, restart, native=False, vscode=None, extra=()):
    env = owner_env(root)
    action = composer_api(root, aw, env, native)
    first_marker = workspace(root)
    second_marker = "AW-FOLLOW-" + secrets.token_hex(12)
    (root / "followup-marker").write_text(second_marker + "\n")
    (root / "followup.sh").write_text(
        "set -eu\nprintf run >>followup-started\n"
        "while [ ! -f release-followup ]; do sleep 0.1; done\ncat followup-marker\n")
    if vscode:
        with BrowserOwner(root, aw, provider, env) as client:
            observed = run_composer_ide(root, aw, env, vscode, extra, AW_IDE_MODE="followup",
                                        AW_IDE_PROMPT=PROMPT, AW_IDE_FOLLOWUP=FOLLOWUP,
                                        AW_IDE_MARKER=first_marker, AW_IDE_SECOND_MARKER=second_marker)
            inspect = {"action": "inspect", "request_id": observed["request_id"], "key": observed["key"]}
            original = action(client, "prompts/followup", inspect)
            assert original["queue"]["state"] == "settled" and original["queue"]["turn_id"] == observed["turn_id"]
            assert provider.calls == 4
            assert (root / "followup-started").read_text() == (root / "tool-started").read_text() == "run"
            assert [m["content"] for m in provider.transcript[-1] if m["role"] == "user"] == [PROMPT, FOLLOWUP]
        with BrowserOwner(root, aw, provider, env, session_id=observed["session_id"]) as reopened:
            assert action(reopened, "prompts/followup", inspect) == original
            assert provider.calls == 4
        print("PASS: real IDE queued follow-up, two exact Turns, one Process per Turn, cold receipt lookup.")
        return

    request_id = str(uuid4())
    inspect = {"action": "inspect", "request_id": request_id, "key": str(uuid4())}
    review = {**inspect, "key": str(uuid4())}
    path = "prompts/followup"

    def queue(client):
        return action(client, path, inspect)["queue"]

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
            assert action(client, path, review)["queue"] == review_pending
            action(client, path, send, status=409)
        finally:
            (root / "release-followup").touch()
        item = until(lambda: completed(client), "original follow-up to settle")
        assert item["request_id"] == running["request_id"] and item["turn_id"] == running["turn_id"]
        if restart:
            # Resuming one exact publication isn't authority for the rest.
            snap = until(lambda: ready_snapshot(client, 2), "the explicitly resumed Turn")
            assert action(client, path, review)["queue"] == review_pending
            action(client, path, {**review, "action": "resume", "expected_instance": snap["instance"],
                                  "expected_revision": snap["revision"]})
        snapshot = until(lambda: ready_snapshot(client, 3), "three settled foreground Turns")
        first, second, third = snapshot["turns"]
        history = client.api("prompts/history", {
            "expected_instance": snapshot["instance"], "expected_revision": snapshot["revision"],
            "session_id": saved["session_id"], "branch_id": saved["branch_id"],
            "filter": "all", "search": "",
        })
        queued_origin = "unknown" if native else "human"
        assert history == {"matches": [
            {"turn_index": i, "message_index": 0, "origin": queued_origin if i else "human"}
            for i in (2, 1, 0)
        ], "more": False}, history
        final = action(client, path, review)["queue"]
        assert final["state"] == "settled" and final["turn_id"] == third["id"]
        assert third["prompt"] == REVIEW and third["answer"] == "Review complete."
        assert [m["content"] for m in provider.transcript[-1] if m["role"] == "user"][-2:] == [FOLLOWUP, REVIEW]
        assert first["id"] == first_turn and second["id"] == item["turn_id"], item
        assert second["prompt"] == FOLLOWUP and second["answer"] == second_marker, second["outcome"]
        if not restart:
            assert first["answer"] == first_marker, first["outcome"]
        finished = observe(item["turn_id"])
        assert finished["status"] == "completed" and finished["result"]["answer"] == second_marker
        calls = 4 if restart else 5
        assert provider.calls == calls, provider.calls
        assert (root / "followup-started").read_text() == (root / "tool-started").read_text() == "run"
        resume = {**inspect, "action": "resume", "expected_instance": snapshot["instance"],
                  "expected_revision": snapshot["revision"]}
        action(client, path, resume, status=409)
        assert queue(client) == item and provider.calls == calls

    def ready_snapshot(client, count):
        snap = client.api("session")
        return snap if not snap["busy"] and len(snap["turns"]) == count else None

    with BrowserOwner(root, aw, provider, env) as client:
        snap = client.api("session")
        saved = snap["saved"]
        first = client.api("prompts", {"request_id": request_id, "expected_revision": snap["revision"],
                           "session_id": saved["session_id"], "branch_id": saved["branch_id"],
                           "prompt": PROMPT}, status=202)
        until(lambda: (root / "tool-started").exists(), "first foreground Process")
        first_turn = client.api("session")["pending"]["steer"]["turn_id"]
        status = action(client, path, inspect)
        assert status["queue"] is None and status["add"] is None and status["send"] is None
        send = {**inspect, "action": "send", "expected_instance": snap["instance"], "turn_id": first_turn,
                "run_id": first["run_id"], "inputs_revision": status["inputs_revision"], "text": FOLLOWUP}
        action(client, path, {**send, "turn_id": first_turn + 1}, status=409)
        assert action(client, path, inspect)["add"] is None
        action(client, path, send, drop_reply=True)
        status = action(client, path, inspect)
        pending = status["queue"]
        origin = status["send"]["agent_ref"]
        assert pending["state"] == "pending" and pending["turn_id"] is None, pending
        assert (status["session_id"], status["branch_id"]) == (saved["session_id"], saved["branch_id"])
        assert action(client, "prompts/steer", inspect)["send"] is None
        assert action(client, path, send)["queue"] == pending
        action(client, path, {**send, "text": "replace the queued instruction"}, status=409)
        another = {**send, "key": review["key"], "text": REVIEW, "inputs_revision": status["inputs_revision"]}
        review_pending = action(client, path, another)["queue"]
        assert review_pending["state"] == "pending" and review_pending["request_id"] != pending["request_id"]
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
            action(other, path, {**inspect, "action": "resume", "expected_instance": view["instance"],
                             "expected_revision": view["revision"]}, status=409)
            assert provider.calls == 1
        with BrowserOwner(root, aw, provider, env, session_id=saved["session_id"]) as reopened:
            snap = reopened.api("session")
            assert queue(reopened) == pending and provider.calls == 1
            assert action(reopened, path, review)["queue"] == review_pending
            assert snap["needs_reconciliation"], "a stopped Process must retain its inspection gate"
            blocked = {**inspect, "action": "resume", "expected_instance": snap["instance"],
                       "expected_revision": snap["revision"]}
            action(reopened, path, blocked, status=409)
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
            action(reopened, path, {**resume, "expected_instance": send["expected_instance"]}, status=409)
            action(reopened, path, {**resume, "expected_revision": snap["revision"] + 1}, status=409)
            assert queue(reopened) == pending and provider.calls == 1
            action(reopened, path, {**resume, "key": review["key"]}, status=409)
            assert action(reopened, path, review)["queue"] == review_pending
            action(reopened, path, resume, drop_reply=True)
            verify(reopened)
    print(f"PASS ({'cold resume' if restart else 'browser disconnect'}): three separate Turns, "
          f"two ordered Inputs, one follow-up Process, {provider.calls} provider requests, matching MCP result.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--restart", action="store_true", help="Stop the parent, restart, then resume the original queue entry.")
    parser.add_argument("--native", action="store_true", help="Exercise the stock native composer command")
    parser.add_argument("--vscode", type=Path, help="Optional real desktop workflow")
    parser.add_argument("--vscode-arg", action="append", default=[])
    args = parser.parse_args()
    if args.vscode and args.restart:
        parser.error("Use the native restart fixture separately from the desktop workflow")
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), FollowupProvider) as provider:
        provider.calls, provider.transcript = 0, []
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(tmp), args.aw.resolve(), provider, args.restart, args.native or bool(args.vscode),
                     args.vscode.resolve() if args.vscode else None, args.vscode_arg)
        finally:
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
