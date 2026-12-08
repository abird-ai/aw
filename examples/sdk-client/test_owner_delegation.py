"""Run a selected child from an actual parent Turn, then recover its funding and first result."""
import argparse
from dataclasses import dataclass
from http.server import HTTPServer
import json
from pathlib import Path
import subprocess
import tempfile
import threading

from test_owner_copy import Provider, mcp_connection, owner_env, stop_owner, wait_for_socket
from test_owner_resume_run import tool


@dataclass(frozen=True)
class RoleExample:
    name: str
    instruction: str
    task: str
    answer: str

    def parent_task(self):
        return f"Prepare a {self.name} and delegate this task: {self.task}"


REVIEW = RoleExample("reviewer", "Report the most important finding first.",
                     "Review the proposed change.", "The proposed change fixes the boundary.")
PLAN = RoleExample("planner", "Give an ordered plan with a check for each step.",
                   "Plan the boundary fix.", "1. Reproduce the empty input. 2. Fix and rerun the case.")


def child_definition(example, *, tools=None):
    slots = {role: {"role": role, "owner": "aw.cli", "id": "created-agent", "revision": "fixed-v1",
                    "contract_version": 1} for role in ("context", "strategy", "route", "toolset")}
    definition = {"definition_schema": 1, "name": example.name, "instructions": [example.instruction],
                  **slots, "components": [{"component": slot} for slot in slots.values()],
                  "limits": {"max_model_rounds": 1, "max_tool_calls": 0, "max_children": 64,
                             "max_depth": 8, "max_output_bytes": 4096}}
    if tools is not None:
        definition["tools"] = tools
    return definition


class DelegationProvider(Provider):
    def respond(self, request, number):
        assert request["model"] == "fixture", request["model"]
        example = self.server.example
        messages = request["messages"]
        last = messages[-1]
        if number == 1:
            assert last["role"] == "user" and example.parent_task() in last["content"], last
            definition = child_definition(example, tools=self.server.child_tools)
            definition["limits"]["max_tool_calls"] = 1
            self.completion(tool=("harness", {"operation_key": f"prepare-{example.name}", "definition": definition}))
        elif number == 2:
            assert last["role"] == "tool", last
            candidate = json.loads(last["content"])
            self.completion(tool=("agent", {"title": example.name, "task": example.task, "background": False,
                                           "harness_revision": candidate["revision"]}))
        elif number == 3:
            assert last["role"] == "user" and example.task in last["content"], last
            assert any(example.instruction in m["content"] for m in messages if m["role"] == "system"), messages
            if self.server.child_tools is not None:
                # Selecting a tool and budgeting a call cannot grant filesystem access.
                assert not request.get("tools"), request.get("tools")
            self.completion(answer=example.answer, usage={"prompt_tokens": 6, "completion_tokens": 4})
        else:
            assert number == 4 and last["role"] == "tool" and example.answer in last["content"], last
            self.completion(answer="Child result received.")


def exercise(root, aw, observer, provider):
    example = provider.example
    env = owner_env(root)
    socket = root / "owner.sock"
    state = root / "state"
    args = ["--state-dir", state, "--workspace-directory", root, "--provider-profile", "llama",
            "--model-id", "fixture", "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]

    def run(argv):
        proc = subprocess.run(argv, cwd=root, env=env, input=b"", capture_output=True, timeout=15)
        assert proc.returncode == 0, (argv, proc.stdout, proc.stderr)
        return proc.stdout

    # Only this native foreground parent has received the delegation grant.
    output = run([aw, *args, "--output-print", "--subagent-enabled", "--subagent-tools", "off",
                  "--subagent-max-model-attempts", "1", "--tools-mode", "read-only",
                  "--tools-allow", "harness", example.parent_task()])
    assert b"Child result received." in output, output

    listing = json.loads(run([aw, "subagent", "list", "--state-dir", state, "--output-json"]))
    entry, = listing["subagents"]
    budget, = listing["delegation_roots"]
    relation, allocation = entry["subagent"], entry["allocation"]
    session = relation["parent_session_id"]
    child_session = relation["child_session_id"]
    parent = json.loads(run([aw, "session", "show", session, "--state-dir", state, "--output-json"]))
    turn, = parent["history"]["turns"]
    prepare, delegate = turn["tool_records"]
    assert [t["call"]["name"] for t in (prepare, delegate)] == ["harness", "agent"]
    assert delegate["execution_site"] == "local" and turn["prompt"] == example.parent_task(), turn
    candidate = json.loads(prepare["output"]["content"])
    summary = delegate["output"]["content"].splitlines()[0].split()
    child = summary[0]
    coordinate = next(word.removeprefix("turn=") for word in summary if word.startswith("turn="))
    assert coordinate == "t:1", summary
    target = f"{child}/{coordinate}"
    assert budget["root_session_id"] == session and budget["root_branch_id"] == relation["parent_branch_id"]
    assert budget["root_turn_id"] == relation["parent_turn_id"] == turn["id"]
    assert relation["delegation_root_id"] == allocation["root_id"] == budget["id"]
    assert relation["delegation_allocation_id"] == allocation["id"] and allocation["child_session_id"] == child_session
    identity = relation["identity"]
    assert identity == allocation["selected_identity"], allocation
    assert [invocation["identity"] for invocation in turn["invocations"]] == [identity] * 3
    assert identity["account_id"] == "llama" and identity["inference_executor"] == "local", identity
    assert identity["payer"] == {"kind": "user", "id": parent["session"]["owner"]}, identity
    assert budget["limits"]["max_model_attempts"] == 1, budget
    assert budget["children_created"] == budget["model_attempts_started"] == budget["model_attempts_finished"] == 1, budget
    assert (budget["input_tokens_known"], budget["output_tokens_known"], budget["calls_without_complete_usage"]) == (6, 4, 0), budget

    child_history = json.loads(run([aw, "session", "show", child_session, "--state-dir", state, "--output-json"]))
    child_turn, = child_history["history"]["turns"]
    assert child_turn["prompt"] == example.task and not child_turn["tool_records"], child_turn

    # Inspect uses the original parent's current grant; this is a model delegation.
    with mcp_connection([aw, "mcp", "serve", "--stdio", "--mcp-profile", "inspect", "--session-id", session,
                         *args], root, env, expect_resources=True) as (inspect, _, _):
        assert tool(inspect, "aw_system_describe")["origin_agent_ref"] == candidate["scope_agent_ref"]
        value = tool(inspect, "aw_jobs_get", ref=target)["value"]
        assert value["job"]["execution_ref"] == target and value["job"]["observation"]["result"]["answer"] == example.answer, value
        selected = value["admitted_harness"]
        assert selected["status"] == "bound" and selected["binding"]["agent_ref"] == child, selected
        binding = selected["binding"]
        assert binding["binding_revision"] == "1", binding
        assert binding["revision"] == candidate["revision"] and binding["digest"] == candidate["digest"], binding

    # Reopen the child's own Session with only Turn reads. Rust observes the same admission.
    with subprocess.Popen([aw, "agent", *args, "--session-id", child_session, "--server-socket", socket,
                           "--server-control", "--server-control-writes", "none", "--server-control-turns"],
                          cwd=root, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                          stderr=subprocess.PIPE) as owner:
        try:
            wait_for_socket(owner, socket)
            assert json.loads(run([observer, socket, target]))["value"] == value
        finally:
            stop_owner(owner)
    assert provider.calls == 4, provider.calls


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--observer", required=True, type=Path)
    args = parser.parse_args()
    for example, tools in ((REVIEW, None), (PLAN, ["read"])):
        with tempfile.TemporaryDirectory(prefix="aw-delegate-") as tmp, HTTPServer(("127.0.0.1", 0), DelegationProvider) as server:
            server.example, server.child_tools, server.calls = example, tools, 0
            threading.Thread(target=server.serve_forever, daemon=True).start()
            try:
                exercise(Path(tmp), args.aw.resolve(), args.observer.resolve(), server)
            finally:
                server.shutdown()
        print(f"Recovered the application-defined {example.name} through Rust and MCP: one child, one budgeted child call.")
