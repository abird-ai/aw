"""Check the reviewer binding both before a handoff is queued and when the original Turn settles."""
import argparse
from http.server import ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import threading

from test_owner_copy import owner_env
from test_owner_delegation import PLAN, REVIEW, child_definition
from test_owner_join import (Clients, JoinProvider, SOURCE_FOLLOW_UP, choose_handoff, create_destination,
                             foreground, saved_decision, send_attachment, settled_answer)
from test_owner_resume_run import settled_input, tool


def expect_refusal(client, command, reason):
    refused = subprocess.run(command, cwd=client.root, env=client.env, input=b"", capture_output=True, timeout=25)
    assert refused.returncode != 0 and reason.encode() in refused.stderr, refused.stderr
    assert refused.stdout == b"" and REVIEW.answer.encode() not in refused.stderr


def exercise(client, provider):
    writes = "harnesses.prepare,harnesses.activate,agents.create,agents.send"
    with foreground(client, provider, writes, "--server-control-create-task", "--server-control-create-harness",
                    "--server-control-child-agents", "--server-control-child-send", "--server-control-child-history"):
        origin = client.run([client.aw, "attach", "--server-socket", client.socket, "--attach-control-origin"]).decode().strip()
        with client.mcp(origin, "--mcp-profile", "harness", "--mcp-writes", "harnesses.prepare") as (author, _, _):
            revisions = {role.name: tool(author, "aw_harnesses_prepare", operation_key=f"prepare-{role.name}",
                                         definition=child_definition(role, tools=[]))["revision"] for role in (PLAN, REVIEW)}
        client.rust(origin, "--create-agent", PLAN.name, PLAN.name, "--harness", revisions[PLAN.name], PLAN.task)
        spec = {"title": "Review the plan", "harness_revision": revisions[REVIEW.name]}
        child = create_destination(client, origin, REVIEW.name, spec)["agent_ref"]
        command = [sys.executable, "-B", Path(__file__).with_name("test_owner_join.py").resolve(),
                   "--aw", client.aw, "--observer", client.observer]
        checkpoint = [*command, "--checkpoint", origin, "--destination-spec", json.dumps(spec)]
        intent = json.loads(client.run(checkpoint))
        request = intent["request"]
        before = client.rust(origin, "--observe-child", REVIEW.name)["value"]
        original = before["selected_harness"]["binding"]
        assert original == intent["destination_harness"] and original["agent_ref"] == request["agent_ref"] == child
        assert request["text"] == provider.plan and request["expected_revision"] == before["agent"]["revision"]

        try:
            client.rust(origin, "--send-child", PLAN.name, "hold-root", SOURCE_FOLLOW_UP)
            assert provider.blocker_entered.wait(8), "source follow-up did not acquire the shared root"
            pending = json.loads(client.run([*command, "--send"]))
            with send_attachment(client, intent) as (work, _, _):
                assert pending["state"] == "pending" and pending.get("turn_id") is None

                # A second independent application checkpoints while the first Input waits.
                other_path = client.root / "other-handoff.sqlite"
                other = saved_decision(other_path, lambda: choose_handoff(client, origin, spec, None))
                later = other["request"]
                queued = client.rust(origin, "--observe-child", REVIEW.name)["value"]
                assert later["agent_ref"] == child and later["operation_key"] != request["operation_key"]
                assert other["destination_harness"] == original and later["expected_revision"] == queued["agent"]["revision"]
                assert queued["activity"]["queued"] == "1"

                binding = original
                for name in (PLAN.name, REVIEW.name):
                    binding = client.rust(origin, "--activate-child", REVIEW.name, f"select-{name}",
                                          binding["binding_revision"], revisions[name])["binding"]
                assert binding["agent_ref"] == child and binding["revision"] == original["revision"]
                assert binding["digest"] == original["digest"] and binding["binding_revision"] != original["binding_revision"]

                refused = work("tools/call", {"name": "aw_agents_send", "arguments": later})["result"]
                assert refused.get("isError"), refused
                error = refused["structuredContent"]
                assert (error["code"], error["effect_state"]) == ("conflict", "unknown"), error
                assert tool(work, "aw_operations_get", operation_key=later["operation_key"])["operation"] is None
                assert saved_decision(other_path) == other
                expect_refusal(client, [*command, "--resume", "--drive-pending"],
                               "destination harness changed since the handoff was saved")
                assert json.loads(client.run([*command, "--inspect"]))["receipt"] == pending
                assert client.rust(origin, "--observe-child", REVIEW.name)["value"]["activity"]["queued"] == "1"
                assert provider.calls == 2 and not provider.review_entered.is_set()
        finally:
            provider.blocker_release.set()

        key = request["operation_key"]
        with client.mcp(origin) as (read, _, _):
            settled = settled_input(read, key)
        run = client.rust(origin, "--resume-child", REVIEW.name, key)
        assert settled["request_id"] == pending["request_id"] and settled_answer(run, settled) == REVIEW.answer
        assert run["admitted_harness"] == {"status": "bound", "binding": binding}
        turn = run["turn"]["execution_ref"]
        with client.mcp(origin, "--mcp-child", REVIEW.name, "--mcp-child-send-turn", key) as (read, _, _):
            snapshot = tool(read, "aw_jobs_get", ref=turn)["value"]
            assert snapshot["job"] == run["turn"] and snapshot["admitted_harness"] == run["admitted_harness"]
        expect_refusal(client, [*command, "--resume"], "admitted under a different destination harness")
        assert json.loads(client.run(checkpoint)) == {**intent, "foreground": None}
        assert json.loads(client.run([*command, "--inspect"]))["receipt"] == settled
        assert client.rust(origin, "--child-history", REVIEW.name, "2")["turns"] == [turn]
    assert provider.calls == 3, provider.calls


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--observer", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-join-binding-") as tmp, ThreadingHTTPServer(("127.0.0.1", 0), JoinProvider) as provider:
        root = Path(tmp)
        provider.calls = 0
        provider.plan = PLAN.answer
        provider.restart_pending = True
        provider.drive_pending = True
        provider.blocker_entered = threading.Event()
        provider.blocker_release = threading.Event()
        provider.review_entered = threading.Event()
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Clients(root, owner_env(root), args.aw.resolve(), args.observer.resolve()), provider)
        finally:
            provider.shutdown()
    print("Refused a stale send and withheld the review admitted under the later binding. Three fixture model calls.")
