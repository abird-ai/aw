"""Recover an application-owned handoff between two private children on a stock Linux owner."""
import argparse
from dataclasses import dataclass
from http.server import HTTPServer
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import Provider, mcp_connection, owner_env, stop_owner, submit_losing_reply, wait_for_socket
from test_owner_delegation import PLAN, REVIEW, child_definition
from test_owner_resume_run import settled_input, tool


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


def choose_handoff(client, origin):
    with client.mcp(origin) as (read, _, _):
        settled = settled_input(read, PLAN.name, "agents.create")
    first = client.rust(origin, "--resume-child", PLAN.name)
    observation = first["turn"]["observation"]
    result = observation["result"]
    if (first["submission"] != settled or observation["status"] != "completed" or result is None
            or result["answer_truncated"] or result["needs_reconciliation"]):
        raise ValueError("the original Turn has no complete answer ready to forward")

    second = client.rust(origin, "--recover-create", REVIEW.name)
    return {"origin": origin, "source_operation": first["operation_ref"],
            "source_input": settled["request_id"], "source_turn": first["turn"]["execution_ref"],
            "source_harness": first["admitted_harness"], "destination_creation_key": REVIEW.name,
            "request": {"operation_key": str(uuid4()), "agent_ref": second["agent_ref"], "text": result["answer"]}}


def saved_handoff(client, origin=None):
    # One private database per handoff. Concurrent callers use the first committed decision.
    with sqlite3.connect(client.root / "handoff.sqlite") as db:
        db.execute("CREATE TABLE IF NOT EXISTS handoff (id INTEGER PRIMARY KEY CHECK (id = 1), intent TEXT NOT NULL)")
        select = "SELECT intent FROM handoff WHERE id = 1"
        row = db.execute(select).fetchone()
        if row is None:
            if origin is None:
                raise ValueError("no handoff has been saved")
            proposed = choose_handoff(client, origin)
            db.execute("INSERT INTO handoff VALUES (1, ?) ON CONFLICT(id) DO NOTHING", (json.dumps(proposed),))
            row = db.execute(select).fetchone()
        intent = json.loads(row[0])
        if origin is not None and intent["origin"] != origin:
            raise ValueError("this handoff belongs to a different parent")
    return intent


def resume(client, *, lose_reply=False):
    intent = saved_handoff(client)
    origin, creation, request = intent["origin"], intent["destination_creation_key"], intent["request"]
    key = request["operation_key"]
    with client.mcp(origin) as (read, _, _):
        def lookup(key):
            return tool(read, "aw_operations_get", operation_key=key)

        operation = lookup(key)["operation"]
        if operation is None:
            with client.mcp(origin, "--mcp-profile", "work", "--mcp-writes", "agents.send",
                            "--mcp-child", creation) as (write, send, _):
                if lose_reply:
                    # The fixture witnesses acceptance separately. No reply reaches the sender.
                    submit_losing_reply(send, lookup, "agents.send", key, request,
                                        ready=lambda value: value.get("receipt") is not None)
                    return
                tool(write, "aw_agents_send", **request)
        elif operation["method"] != "agents.send" or operation["value"]["agent_ref"] != request["agent_ref"]:
            raise ValueError("saved key resolves to a different operation")
        settled = settled_input(read, key)

    second = client.rust(origin, "--resume-child", creation, key)
    assert second["agent_ref"] == request["agent_ref"] and second["submission"] == settled, second
    return second


class JoinProvider(Provider):
    def respond(self, request, number):
        role, prompt, answer = {1: (PLAN, PLAN.task, self.server.plan),
                                2: (REVIEW, self.server.plan, REVIEW.answer)}[number]
        messages = request["messages"]
        assert not self.offered and any(role.instruction in m["content"] for m in messages if m["role"] == "system")
        assert messages[-1]["role"] == "user" and prompt == messages[-1]["content"], messages[-1]
        self.completion(answer=answer)


def exercise(client, provider):
    owner_args = [client.aw, "agent", "--state-dir", client.root / "state", "--workspace-directory", client.root,
                  "--tools-mode", "off", "--provider-profile", "llama", "--model-id", "fixture",
                  "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1",
                  "--server-socket", client.socket, "--server-control",
                  "--server-control-writes", "harnesses.prepare,agents.create,agents.send",
                  "--server-control-create-task", "--server-control-create-harness",
                  "--server-control-child-turns", "--server-control-child-send"]
    with subprocess.Popen(owner_args, cwd=client.root, env=client.env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
        try:
            wait_for_socket(owner, client.socket)
            origin = client.run([client.aw, "attach", "--server-socket", client.socket,
                                 "--attach-control-origin"]).decode().strip()
            bindings, children = {}, {}
            with client.mcp(origin, "--mcp-profile", "harness", "--mcp-writes", "harnesses.prepare") as (author, _, _):
                for role in (PLAN, REVIEW):
                    bindings[role.name] = tool(author, "aw_harnesses_prepare", operation_key=f"prepare-{role.name}",
                                               definition=child_definition(role, tools=[]))
                    args = [role.name, role.name, "--harness", bindings[role.name]["revision"]]
                    if role == PLAN:
                        args.append(role.task)
                    children[role.name] = client.rust(origin, "--create-agent", *args)
            assert children[PLAN.name]["agent_ref"] != children[REVIEW.name]["agent_ref"]
            assert children[REVIEW.name].get("initial_input") is None

            # Each invocation is a fresh coordinator. Dispatch and recovery use only the saved intent.
            command = [sys.executable, "-B", Path(__file__).resolve(), "--aw", client.aw, "--observer", client.observer]
            intent = json.loads(client.run([*command, "--checkpoint", origin]))
            assert json.loads(client.run([*command, "--checkpoint", origin])) == intent
            request = intent["request"]
            key = request["operation_key"]
            assert intent["origin"] == origin and request["agent_ref"] == children[REVIEW.name]["agent_ref"]
            assert request["text"] == provider.plan and client.rust(origin, "--operation", key) is None
            assert provider.calls == 1

            client.run([*command, "--lose-reply"])
            accepted = client.rust(origin, "--operation", key)
            assert accepted["operation_ref"] == {"origin_agent_ref": origin, "operation_key": key}
            second = json.loads(client.run([*command, "--resume"]))
            assert second["operation_ref"] == accepted["operation_ref"]
            assert second["submission"]["request_id"] == accepted["value"]["value"]["receipt"]["request_id"]

            first = client.rust(origin, "--resume-child", PLAN.name)
            assert first["operation_ref"] == intent["source_operation"] == {
                "origin_agent_ref": origin, "operation_key": PLAN.name}
            assert first["submission"]["request_id"] == intent["source_input"] == children[PLAN.name]["initial_input"]["request_id"]
            assert first["turn"]["execution_ref"] == intent["source_turn"] and first["admitted_harness"] == intent["source_harness"]
            for role, run, select, answer in [
                (PLAN, first, ["--mcp-child-turn", PLAN.name], provider.plan),
                (REVIEW, second, ["--mcp-child", REVIEW.name, "--mcp-child-send-turn", key], REVIEW.answer),
            ]:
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
            assert provider.calls == 2, provider.calls
        finally:
            stop_owner(owner)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--observer", type=Path, required=True)
    step = parser.add_mutually_exclusive_group()
    step.add_argument("--checkpoint", metavar="PARENT")
    step.add_argument("--lose-reply", action="store_true")
    step.add_argument("--resume", action="store_true")
    args = parser.parse_args()
    aw, observer = args.aw.resolve(), args.observer.resolve()
    if args.checkpoint or args.lose_reply or args.resume:
        client = Clients(Path.cwd(), os.environ, aw, observer)
        if args.checkpoint:
            print(json.dumps(saved_handoff(client, args.checkpoint)))
        else:
            print(json.dumps(resume(client, lose_reply=args.lose_reply)))
    else:
        with tempfile.TemporaryDirectory(prefix="aw-join-") as tmp, HTTPServer(("127.0.0.1", 0), JoinProvider) as provider:
            provider.calls = 0
            provider.plan = f"{PLAN.answer}\nRegression case: {uuid4()}."
            threading.Thread(target=provider.serve_forever, daemon=True).start()
            try:
                exercise(Clients(Path(tmp), owner_env(Path(tmp)), aw, observer), provider)
            finally:
                provider.shutdown()
        print("Recovered both child Turns across coordinator exits and a lost send reply. Two fixture model calls.")
