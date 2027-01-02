"""Transfer the application's foreground between two private children on a stock Linux owner."""
import argparse
from contextlib import contextmanager, ExitStack
from dataclasses import dataclass
from http.server import ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import signal
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from uuid import uuid4

from test_owner_copy import Provider, mcp_connection, owner_env, stop_owner, submit_losing_reply, wait_for_socket
from test_owner_delegation import PLAN, REVIEW, child_definition
from test_owner_resume_run import settled_input, tool, worker_threads


SOURCE_FOLLOW_UP = "Check the original plan once more."
VERIFY_TASK = "Name a verification step for this review."
VERIFY_ANSWER = "Run the regression case from the plan."
JSON_TEXT = "Handoff text (JSON string)\n"


@dataclass
class Clients:
    root: Path
    env: dict
    aw: Path
    observer: Path

    @property
    def socket(self):
        return self.root / "owner.sock"

    def run(self, argv):
        return subprocess.run(argv, cwd=self.root, env=self.env, input=b"", stdout=subprocess.PIPE,
                              check=True, timeout=25).stdout

    def rust(self, origin, *args):
        return json.loads(self.run([self.observer, self.socket, origin, *args]))

    def mcp(self, origin, *options):
        return mcp_connection([self.aw, "mcp", "attach", "--stdio", "--server-socket", self.socket,
                               origin, *options], self.root, self.env)


def create_destination(client, origin, key, spec):
    with client.mcp(origin, "--mcp-profile", "work", "--mcp-writes", "agents.create",
                    "--mcp-create-harness") as (create, _, _):
        return tool(create, "aw_agents_create", operation_key=key, **spec)


def settled_answer(run, submission):
    if run is None or run["submission"] != submission or submission["state"] != "settled":
        raise ValueError("the original Input has not settled")
    turn = run["turn"]
    observed = turn["observation"] if turn is not None else None
    if (observed is None or observed["status"] != "completed" or observed["provider_dispatch_unknown"]
            or observed["attachment"] != "attached" or not submission.get("turn_id")
            or turn["execution_ref"] != f"{run['agent_ref']}/t:{submission['turn_id']}"):
        raise ValueError("the original Turn has not completed and attached")
    result = observed["result"]
    if result is None or result["answer_truncated"] or result["needs_reconciliation"]:
        raise ValueError("the original Turn has no complete answer ready to forward")
    return result["answer"]


def handoff_text(text, limits, *, initial_task=False):
    # Python counts four extra C0 separators as whitespace. Rust accepts them in initial tasks.
    blank = not text.strip() and not re.search(r"[\x1c-\x1f]", text)
    unsafe = "\0" in text if initial_task else re.search(r"[\x00-\x08\x0b-\x1f\x7f-\x9f]", text)
    if unsafe or blank or text.startswith(JSON_TEXT):
        literal = json.dumps(text, ensure_ascii=False)
        # JSON already escapes C0. Escape DEL and C1 for the direct Input reader.
        literal = re.sub(r"[\x7f-\x9f]", lambda match: f"\\u{ord(match[0]):04x}", literal)
        text = JSON_TEXT + literal
    if len(text.encode("utf-8")) > limits["text_bytes"]:
        raise ValueError(f"handoff text exceeds the owner's {limits['text_bytes']}-byte Input limit")
    # The JSON string alone can overflow a Control frame for a task rich in C0 controls.
    if initial_task and len(json.dumps(text, ensure_ascii=False).encode("utf-8")) >= limits["request_bytes"]:
        raise ValueError("encoded initial task exceeds the owner's Control request limit")
    return text


def decode_handoff_text(text):
    return json.loads(text[len(JSON_TEXT):]) if text.startswith(JSON_TEXT) else text


def destination_snapshot(client, origin, creation, agent_ref):
    snapshot = client.rust(origin, "--observe-child", creation)["value"]
    selected = snapshot["selected_harness"]
    if (snapshot["agent"]["agent_ref"] != agent_ref or selected["status"] != "bound"
            or selected["binding"]["agent_ref"] != agent_ref):
        raise ValueError("destination has no observable bound harness for this child")
    return selected["binding"], snapshot["agent"]["revision"]


def source_cut(origin, first):
    admitted = first["admitted_harness"]
    if (first["operation_ref"] != {"origin_agent_ref": origin, "operation_key": PLAN.name}
            or not admitted or admitted["status"] != "bound" or admitted["binding"]["agent_ref"] != first["agent_ref"]):
        raise ValueError("the planner's original bound Turn is unavailable")
    return {"source_agent": first["agent_ref"], "source_operation": first["operation_ref"],
            "source_input": first["submission"]["request_id"], "source_turn": first["turn"]["execution_ref"],
            "source_harness": admitted}


def choose_handoff(client, origin, destination_spec, next_task):
    with client.mcp(origin) as (read, _, _):
        limits = tool(read, "aw_system_describe")["limits"]
        settled = settled_input(read, PLAN.name, "agents.create")
    first = client.rust(origin, "--resume-child", PLAN.name)
    text = handoff_text(settled_answer(first, settled), limits)
    second = client.rust(origin, "--recover-create", REVIEW.name)
    if (not second or second["agent_ref"] in (None, first["agent_ref"], origin) or second.get("initial_input")):
        raise ValueError("destination must be a distinct taskless child at this parent")
    binding, revision = destination_snapshot(client, origin, REVIEW.name, second["agent_ref"])
    if destination_spec is not None and destination_spec.get("harness_revision") != binding["revision"]:
        raise ValueError("destination's selected harness differs from the requested review revision")
    intent = {"origin": origin, **source_cut(origin, first), "foreground": first["agent_ref"],
              "destination_creation_key": REVIEW.name, "destination_publication": second["request_id"],
              "destination_harness": binding,
              "request": {"operation_key": str(uuid4()), "agent_ref": second["agent_ref"], "text": text,
                          "expected_revision": revision}}
    if destination_spec is not None:
        intent["reactivation"] = destination_spec
    if next_task is not None:
        intent["next_request"] = {"operation_key": str(uuid4()), "agent_ref": second["agent_ref"],
                                  "text": handoff_text(next_task, limits)}
    return intent


def saved_decision(path, choose=None):
    # Each workflow owns one database. Concurrent coordinators use the first committed decision.
    if choose is None and not path.is_file():
        raise ValueError("no handoff has been saved")
    mode = "ro" if choose is None else "rwc"
    with sqlite3.connect(f"{path.absolute().as_uri()}?mode={mode}", uri=True) as db:
        if choose is not None:
            db.execute("CREATE TABLE IF NOT EXISTS handoff (id INTEGER PRIMARY KEY CHECK (id = 1), intent TEXT NOT NULL)")
        select = "SELECT intent FROM handoff WHERE id = 1"
        row = db.execute(select).fetchone()
        if row is None:
            if choose is None:
                raise ValueError("no handoff has been saved")
            proposed = choose()
            db.execute("INSERT INTO handoff VALUES (1, ?) ON CONFLICT(id) DO NOTHING", (json.dumps(proposed),))
            row = db.execute(select).fetchone()
        return json.loads(row[0])


def saved_handoff(client, origin=None, destination_spec=None, next_task=None):
    path = client.root / "handoff.sqlite"
    if origin is None:
        return saved_decision(path)
    intent = saved_decision(path, lambda: choose_handoff(client, origin, destination_spec, next_task))
    if intent["origin"] != origin:
        raise ValueError("this handoff belongs to a different parent")
    if destination_spec is not None and intent.get("reactivation") != destination_spec:
        raise ValueError("this handoff already selected a different creation request")
    return intent


def change_foreground(client, intent, recipient, **proof):
    # Consume the exact decision once. Never hold the application transaction over owner I/O.
    updated = {**intent, "foreground": recipient, **proof}
    path = client.root / "handoff.sqlite"
    with sqlite3.connect(f"{path.absolute().as_uri()}?mode=rw", uri=True) as db:
        changed = db.execute("UPDATE handoff SET intent = ? WHERE id = 1 AND intent = ?",
                             (json.dumps(updated), json.dumps(intent)))
        if changed.rowcount != 1:
            raise ValueError("foreground changed; inspect the saved handoff")
    return updated


def send_receipt(found, request):
    if found["operation_key"] != request["operation_key"]:
        raise ValueError("lookup returned a different operation key")
    operation = found["operation"]
    if operation is None:
        return None
    if operation["method"] != "agents.send" or operation["value"]["agent_ref"] != request["agent_ref"]:
        raise ValueError("saved key resolves to a different operation")
    return operation["value"]["receipt"]


def inspect_handoff(client):
    intent = saved_handoff(client)
    origin, request = intent["origin"], intent["request"]
    key = request["operation_key"]
    with client.mcp(origin) as (read, _, _):
        receipt = send_receipt(tool(read, "aw_operations_get", operation_key=key), request)
    return {"origin": origin, "agent_ref": request["agent_ref"], "operation_key": key, "receipt": receipt,
            "foreground": intent.get("foreground")}


def check_children(client, intent):
    origin = intent["origin"]
    first = client.rust(origin, "--resume-child", intent["source_operation"]["operation_key"])
    if (not first or settled_answer(first, first["submission"]) != decode_handoff_text(intent["request"]["text"])
            or any(intent[k] != v for k, v in source_cut(origin, first).items())):
        raise ValueError("source differs from the saved handoff")
    original = client.rust(origin, "--recover-create", intent["destination_creation_key"])
    if (not original or original["agent_ref"] != intent["request"]["agent_ref"]
            or original["request_id"] != intent["destination_publication"]):
        raise ValueError("destination publication differs from the saved handoff")


def restore_destination(client, intent):
    replay = create_destination(client, intent["origin"], intent["destination_creation_key"], intent["reactivation"])
    # The create response is an Agent view. check_children verifies its publication receipt.
    if replay["agent_ref"] != intent["request"]["agent_ref"]:
        raise ValueError("creation replay did not recover the original destination")


def send_attachment(client, intent, *, drive_pending=False):
    selection = ["--mcp-resume-pending", intent["request"]["operation_key"]] if drive_pending else []
    return client.mcp(intent["origin"], "--mcp-profile", "work", "--mcp-writes", "agents.send",
                      "--mcp-child", intent["destination_creation_key"], *selection)


def resume(client, *, submit=False, lose_reply=False, drive_pending=False):
    intent = saved_handoff(client)
    origin, creation, request = intent["origin"], intent["destination_creation_key"], intent["request"]
    key = request["operation_key"]
    if "foreground" not in intent:
        raise ValueError("this checkpoint predates foreground routing; use --inspect for its original receipt")
    if submit != (intent["foreground"] == intent["source_agent"]):
        raise ValueError("only the original foreground can initiate a handoff; use --inspect")
    with client.mcp(origin) as (read, _, _):
        def lookup(key):
            return tool(read, "aw_operations_get", operation_key=key)

        receipt = send_receipt(lookup(key), request)
        if submit and receipt is not None:
            raise ValueError("the transfer key was already used")
        if not submit and receipt is None:
            raise ValueError("no visible receipt for the saved send; foreground remains fenced")
        check_children(client, intent)
        if submit or (drive_pending and receipt["state"] == "pending"):
            binding, revision = destination_snapshot(client, origin, creation, request["agent_ref"])
            if binding != intent["destination_harness"]:
                raise ValueError("destination harness changed since the handoff was saved")
            if submit:
                if revision != request["expected_revision"]:
                    raise ValueError("destination Agent revision changed since the handoff was saved")
                # Even a crash before the write leaves no permission to send again.
                intent = change_foreground(client, intent, None)
            if "reactivation" in intent:
                restore_destination(client, intent)
            with send_attachment(client, intent, drive_pending=drive_pending) as (write, send, _):
                if lose_reply:
                    # The fixture witnesses acceptance separately. No reply reaches the sender.
                    submit_losing_reply(send, lookup, "agents.send", key, request,
                                        ready=lambda value: value.get("receipt") is not None)
                    return
                reply = write("tools/call", {"name": "aw_agents_send", "arguments": request})
                result = reply.get("result")
                if result is None or result.get("isError"):
                    error = (result or {}).get("structuredContent", {})
                    outcome = f"{error['code']}/{error['effect_state']}" if "effect_state" in error else "an error"
                    raise ValueError(f"review submission returned {outcome}. Use --inspect to check the saved send key.")
                if submit:
                    return result["structuredContent"]
            if result["structuredContent"]["request_id"] != receipt["request_id"]:
                raise ValueError("pending drive returned a different Input")
        settled = settled_input(read, key)

    second = client.rust(origin, "--resume-child", creation, key)
    if (settled["request_id"] != receipt["request_id"] or second is None or second["agent_ref"] != request["agent_ref"]
            or second["operation_ref"] != {"origin_agent_ref": origin, "operation_key": key}
            or second["submission"] != settled):
        raise ValueError("recovered review differs from the saved child and Input")
    if second["admitted_harness"] != {"status": "bound", "binding": intent["destination_harness"]}:
        raise ValueError("the review Turn was admitted under a different destination harness")
    settled_answer(second, settled)
    if intent["foreground"] is None:
        intent = change_foreground(client, intent, second["agent_ref"], destination_input=settled["request_id"],
                                   destination_turn=second["turn"]["execution_ref"])
    if (intent["foreground"] != second["agent_ref"] or intent["destination_input"] != settled["request_id"]
            or intent["destination_turn"] != second["turn"]["execution_ref"]):
        raise ValueError("the recovered Turn is not the foreground answer")
    return second


class JoinProvider(Provider):
    def respond(self, request, number):
        calls = [(PLAN, PLAN.task, self.server.plan)]
        if self.server.restart_pending:
            calls.append((PLAN, SOURCE_FOLLOW_UP, "The plan is unchanged."))
        calls.append((REVIEW, self.server.plan, REVIEW.answer))
        if self.server.restart_pending and not self.server.drive_pending:
            calls.append((REVIEW, VERIFY_TASK, VERIFY_ANSWER))
        role, prompt, answer = calls[number - 1]
        messages = request["messages"]
        assert not self.offered and any(role.instruction in m["content"] for m in messages if m["role"] == "system")
        received = messages[-1]["content"]
        if role == REVIEW and prompt == self.server.plan:
            received = decode_handoff_text(received)
        assert messages[-1]["role"] == "user" and prompt == received, messages[-1]
        if prompt == SOURCE_FOLLOW_UP:
            self.server.blocker_entered.set()
            assert self.server.blocker_release.wait(30), "source follow-up was not released"
        elif role == REVIEW and self.server.restart_pending:
            self.server.review_entered.set()
            if prompt == VERIFY_TASK:
                assert any(m["role"] == "assistant" and REVIEW.answer in m["content"] for m in messages), messages
        self.completion(answer=answer)


@contextmanager
def foreground(client, provider, writes, *options):
    owner_args = [client.aw, "agent", "--state-dir", client.root / "state", "--workspace-directory", client.root,
                  "--tools-mode", "off", "--provider-profile", "llama", "--model-id", "fixture",
                  "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1",
                  "--server-socket", client.socket, "--server-control", "--server-control-child-turns",
                  "--server-control-writes", writes, *options]
    with subprocess.Popen(owner_args, cwd=client.root, env=client.env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
        try:
            wait_for_socket(owner, client.socket)
            yield owner
        finally:
            stop_owner(owner)
        assert owner.returncode == 0, owner.stderr.read()


def stop_with_pending_handoff(client, provider, origin, owner, destination_worker, request, command):
    key = request["operation_key"]
    try:
        client.rust(origin, "--send-child", PLAN.name, "source-follow-up", SOURCE_FOLLOW_UP)
        assert provider.blocker_entered.wait(10), "source child did not acquire the shared root"
        client.run([*command, "--lose-reply"])
        accepted = client.rust(origin, "--operation", key)
        receipt = accepted["value"]["value"]["receipt"]
        assert receipt["state"] == "pending" and receipt.get("turn_id") is None, receipt
        assert destination_worker.exists() and provider.calls == 2

        owner.send_signal(signal.SIGINT)
        deadline = time.monotonic() + 5
        while destination_worker.exists() and time.monotonic() < deadline:
            time.sleep(.02)
        assert not destination_worker.exists() and owner.poll() is None
    finally:
        provider.blocker_release.set()
    assert owner.wait(timeout=8) == 0, owner.stderr.read()
    return accepted


def exercise_pending(client, provider, intent, pending, command, drive_pending):
    request = intent["request"]
    check_children(client, intent)
    restore_destination(client, intent)
    with send_attachment(client, intent) as (work, _, _):
        assert tool(work, "aw_agents_send", **request) == pending
        assert not provider.review_entered.wait(.25), "receipt replay dispatched the pending Input"
        assert send_receipt(tool(work, "aw_operations_get", operation_key=request["operation_key"]), request) == pending
        if not drive_pending:
            # Independently authorized queued work; does not transfer the foreground.
            verification = intent["next_request"]
            assert verification["agent_ref"] == request["agent_ref"] and verification["operation_key"] != request["operation_key"]
            assert send_receipt(tool(work, "aw_operations_get", operation_key=verification["operation_key"]), verification) is None
            issued = tool(work, "aw_agents_send", **verification)
            completed = settled_input(work, verification["operation_key"])
            assert completed["request_id"] == issued["request_id"] != pending["request_id"]
            return completed

    assert "next_request" not in intent
    other_key = str(uuid4())
    with send_attachment(client, intent, drive_pending=True) as (work, _, _):
        for change in ({"text": "Replace the original review."}, {"operation_key": other_key}):
            denied = work("tools/call", {"name": "aw_agents_send", "arguments": {**request, **change}})
            assert denied.get("error") or denied["result"]["isError"], denied
    assert not provider.review_entered.wait(.25), "attaching or a refused send dispatched the Input"
    assert client.rust(intent["origin"], "--operation", other_key) is None
    assert inspect_handoff(client)["receipt"] == pending
    driven = json.loads(client.run([*command, "--resume", "--drive-pending"]))
    completed = driven["submission"]
    assert completed["request_id"] == pending["request_id"] and completed["state"] == "settled"
    with send_attachment(client, intent, drive_pending=True) as (work, _, _):
        assert tool(work, "aw_agents_send", **request) == completed
    assert provider.calls == 3


def exercise(client, provider, restart_owner, restart_pending, drive_pending):
    with ExitStack() as owners:
        def start(writes, *options):
            owners.close()
            return owners.enter_context(foreground(client, provider, writes, *options))

        owner = start("harnesses.prepare,agents.create,agents.send", "--server-control-create-task",
                      "--server-control-create-harness", "--server-control-child-send", "--server-control-child-agents")
        attach = [client.aw, "attach", "--server-socket", client.socket]
        origin = client.run([*attach, "--attach-control-origin"]).decode().strip()
        bindings, children = {}, {}
        with client.mcp(origin, "--mcp-profile", "harness", "--mcp-writes", "harnesses.prepare") as (author, _, _):
            for role in (PLAN, REVIEW):
                bindings[role.name] = tool(author, "aw_harnesses_prepare", operation_key=f"prepare-{role.name}",
                                           definition=child_definition(role, tools=[]))
        children[PLAN.name] = client.rust(origin, "--create-agent", PLAN.name, PLAN.name, "--harness",
                                          bindings[PLAN.name]["revision"], PLAN.task)
        destination_spec = {"title": "Review the completed plan", "harness_revision": bindings[REVIEW.name]["revision"]}
        if restart_pending:
            # Establish the source worker before identifying the new destination thread.
            with client.mcp(origin) as (read, _, _):
                settled_input(read, PLAN.name, "agents.create")
            before = worker_threads(owner.pid)
        destination = create_destination(client, origin, REVIEW.name, destination_spec)
        if restart_pending:
            destination_worker, = worker_threads(owner.pid) - before
        children[REVIEW.name] = client.rust(origin, "--recover-create", REVIEW.name)
        assert destination["agent_ref"] == children[REVIEW.name]["agent_ref"]
        assert children[PLAN.name]["agent_ref"] != children[REVIEW.name]["agent_ref"]
        assert children[REVIEW.name].get("initial_input") is None

        # Each invocation is a fresh coordinator. Dispatch and recovery use only the saved intent.
        command = [sys.executable, "-B", Path(__file__).resolve(), "--aw", client.aw, "--observer", client.observer]
        checkpoint = [*command, "--checkpoint", origin]
        cold = restart_owner or restart_pending
        recovery_options = ["--destination-spec", json.dumps(destination_spec)] if cold else []
        if restart_pending and not drive_pending:
            recovery_options.extend(["--next-task", VERIFY_TASK])
        intent = json.loads(client.run([*checkpoint, *recovery_options]))
        assert json.loads(client.run(checkpoint)) == intent
        request = intent["request"]
        key = request["operation_key"]
        assert intent["origin"] == origin and request["agent_ref"] == children[REVIEW.name]["agent_ref"]
        assert request["text"].startswith(JSON_TEXT) and decode_handoff_text(request["text"]) == provider.plan
        assert client.rust(origin, "--operation", key) is None
        assert provider.calls == 1
        inspection = {"origin": origin, "operation_key": key, "agent_ref": request["agent_ref"], "receipt": None,
                      "foreground": children[PLAN.name]["agent_ref"]}
        assert json.loads(client.run([*command, "--inspect"])) == inspection

        if cold:
            session = json.loads(client.run([*attach, "--attach-snapshot"]))["saved"]["session_id"]
            reopen = ("agents.create,agents.send", "--session-id", session,
                      "--server-control-create-harness", "--server-control-child-send", "--server-control-child-agents")
        if restart_pending:
            accepted = stop_with_pending_handoff(client, provider, origin, owner, destination_worker, request, command)
            start("none", "--session-id", session)
            pending = accepted["value"]["value"]["receipt"]
            assert json.loads(client.run([*command, "--inspect"])) == {**inspection, "receipt": pending, "foreground": None}
            assert client.rust(origin, "--operation", key) == accepted
            blocker = client.rust(origin, "--resume-child", PLAN.name, "source-follow-up")
            assert blocker["submission"]["state"] == "settled"
            assert blocker["turn"]["observation"]["result"]["answer"] == "The plan is unchanged."
            assert provider.calls == 2
            start(*reopen)
            verified = exercise_pending(client, provider, intent, pending, command, drive_pending)
        else:
            if restart_owner:
                start(*reopen)
            client.run([*command, "--lose-reply"])
            assert saved_handoff(client)["foreground"] is None
            accepted = client.rust(origin, "--operation", key)
        assert accepted["operation_ref"] == {"origin_agent_ref": origin, "operation_key": key}
        if cold:
            with client.mcp(origin) as (read, _, _):
                settled_input(read, key)
            start("none", "--session-id", session)
        second = json.loads(client.run([*command, "--resume"]))
        assert json.loads(client.run([*command, "--inspect"])) == {
            **inspection, "receipt": second["submission"], "foreground": request["agent_ref"]}
        assert json.loads(client.run([*command, "--resume"])) == second
        assert second["operation_ref"] == accepted["operation_ref"]
        assert second["submission"]["request_id"] == accepted["value"]["value"]["receipt"]["request_id"]

        first = client.rust(origin, "--resume-child", PLAN.name)
        assert first["operation_ref"] == intent["source_operation"] == {
            "origin_agent_ref": origin, "operation_key": PLAN.name}
        assert first["submission"]["request_id"] == intent["source_input"] == children[PLAN.name]["initial_input"]["request_id"]
        assert first["turn"]["execution_ref"] == intent["source_turn"] and first["admitted_harness"] == intent["source_harness"]
        results = [
            (PLAN, first, ["--mcp-child-turn", PLAN.name], provider.plan),
            (REVIEW, second, ["--mcp-child", REVIEW.name, "--mcp-child-send-turn", key], REVIEW.answer),
        ]
        if restart_pending and not drive_pending:
            verify_key = intent["next_request"]["operation_key"]
            follow_up = client.rust(origin, "--resume-child", REVIEW.name, verify_key)
            assert follow_up["operation_ref"] == {"origin_agent_ref": origin, "operation_key": verify_key}
            assert follow_up["submission"] == verified and int(verified["turn_id"]) > int(second["submission"]["turn_id"])
            results.append((REVIEW, follow_up, ["--mcp-child", REVIEW.name, "--mcp-child-send-turn", verify_key], VERIFY_ANSWER))
        for role, run, select, answer in results:
            child = children[role.name]["agent_ref"]
            assert run["agent_ref"] == child and run["submission"]["state"] == "settled"
            turn = f"{child}/t:{run['submission']['turn_id']}"
            with client.mcp(origin, *select) as (read, _, _):
                value = tool(read, "aw_jobs_get", ref=turn)["value"]
            assert value["job"] == run["turn"] and value["job"]["execution_ref"] == turn
            observation = value["job"]["observation"]
            assert observation["status"] == "completed" and observation["result"]["answer"] == answer
            admitted = value["admitted_harness"]
            assert admitted == run["admitted_harness"] and admitted["status"] == "bound"
            binding = admitted["binding"]
            assert binding["agent_ref"] == child
            assert all(binding[field] == bindings[role.name][field] for field in ("revision", "digest"))
        expected_calls = 2 + int(restart_pending) + int("next_request" in intent)
        assert provider.calls == expected_calls, provider.calls


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--observer", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--restart-owner", action="store_true", help="reopen the parent Session before send and recovery")
    mode.add_argument("--restart-pending", action="store_true", help="restart while the destination Input is pending")
    parser.add_argument("--drive-pending", action="store_true",
                        help="explicitly drive the saved, already-accepted send on its original child")
    parser.add_argument("--destination-spec", type=json.loads,
                        help="checkpoint the original taskless creation spec for replay before an unsent handoff")
    parser.add_argument("--next-task", metavar="TEXT", help="checkpoint a separate follow-up for the destination")
    step = parser.add_mutually_exclusive_group()
    step.add_argument("--checkpoint", metavar="PARENT")
    step.add_argument("--send", action="store_true", help="fence the planner and submit the saved handoff once")
    step.add_argument("--lose-reply", action="store_true", help="as --send, dropping its reply")
    step.add_argument("--resume", action="store_true", help="reconcile the saved transfer without a fresh send")
    step.add_argument("--inspect", action="store_true", help="read the saved handoff's current submission receipt")
    args = parser.parse_args()
    if args.drive_pending and not (args.restart_pending or args.resume):
        parser.error("--drive-pending requires --restart-pending or --resume")
    if args.next_task is not None and not args.checkpoint:
        parser.error("--next-task requires --checkpoint")
    aw, observer = args.aw.resolve(), args.observer.resolve()
    if args.checkpoint or args.send or args.lose_reply or args.resume or args.inspect:
        client = Clients(Path.cwd(), os.environ, aw, observer)
        try:
            if args.checkpoint:
                value = saved_handoff(client, args.checkpoint, args.destination_spec, args.next_task)
            elif args.inspect:
                value = inspect_handoff(client)
            else:
                value = resume(client, submit=args.send or args.lose_reply, lose_reply=args.lose_reply,
                               drive_pending=args.drive_pending)
        except ValueError as error:
            sys.exit(str(error))
        print(json.dumps(value))
    else:
        with tempfile.TemporaryDirectory(prefix="aw-join-") as tmp, ThreadingHTTPServer(("127.0.0.1", 0), JoinProvider) as provider:
            provider.calls = 0
            provider.plan = f"{PLAN.answer}\r\nRegression case: α-{uuid4()}.\u0085Use the original input."
            provider.restart_pending = args.restart_pending
            provider.drive_pending = args.drive_pending
            provider.blocker_entered = threading.Event()
            provider.blocker_release = threading.Event()
            provider.review_entered = threading.Event()
            threading.Thread(target=provider.serve_forever, daemon=True).start()
            try:
                exercise(Clients(Path(tmp), owner_env(Path(tmp)), aw, observer), provider,
                         args.restart_owner, args.restart_pending, args.drive_pending)
            finally:
                provider.shutdown()
        if args.drive_pending:
            print("Drove the original pending review by its saved send key. Three fixture model calls.")
        elif args.restart_pending:
            print("Recovered the pending review on the original child. Its separate verification followed in order. Four fixture model calls.")
        else:
            owner_mode = "two owner restarts" if args.restart_owner else "one running owner"
            print(f"Recovered both child Turns after a lost send reply with {owner_mode}. Two fixture model calls.")
