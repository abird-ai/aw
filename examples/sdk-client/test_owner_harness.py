"""Select a private child's skill and tools, then change its harness on the same worker."""
import argparse
from contextlib import contextmanager
from http.server import HTTPServer
import json
import os
import select
from pathlib import Path
import subprocess
import tempfile
import threading

from test_owner_copy import Provider, mcp_connection, native_connection, owner_env, reset_view, stop_owner, submit_losing_reply, wait_for_socket
from test_owner_delegation import REVIEW, child_definition
from test_owner_resume_run import settled_input, tool


REMOTE_TOOL = "mcp__notes__aw_system_describe"
UNGRANTED_TOOL = "mcp__notes__aw_operations_get"
REQUESTED_TOOLS = ["read", REMOTE_TOOL, UNGRANTED_TOOL]
SIBLING_TASK = "Which tools can the sibling use?"
WITHDRAWN_TASK = "Which selected tools are still available?"
SKILL_NAME = "concise-feedback"
SKILL_TEXT = "Keep the review to one sentence."
UPDATED_SKILL_TEXT = "Conclude with a paragraph of suggested changes."
PRIVATE_SKILL_TEXT = "This skill belongs only to the local owner."
HARNESS_READS = {"aw_harnesses_get", "aw_harnesses_diff"}
HARNESS_LIST = {"aw_harnesses_list"}
RECEIPT_TOOLS = {"aw_system_describe", "aw_operations_get"}
FOLLOW_UP = "Which part of the change should I test first?"
FOLLOW_UP_ANSWER = "Test the boundary case first."
NOTE = "boundary.txt"
NOTE_TEXT = "The boundary input is an empty line."
COLD_TASK = "Which tools did the owner restore?"
COLD_ANSWER = "No tools are available."
RESTORED_TASK = "Which tools can you use now?"
RESTORED_ANSWER = "The host offers ls, read and write."


class ReviewerProvider(Provider):
    def respond(self, request, number):
        messages = request["messages"]
        last = messages[-1]
        system = "\n".join(m["content"] for m in messages if m["role"] == "system")
        assert REVIEW.instruction in system, system
        assert UPDATED_SKILL_TEXT not in system and PRIVATE_SKILL_TEXT not in system, system
        if number <= 4:
            assert system.count(SKILL_TEXT) == 1 and self.offered == {"read", REMOTE_TOOL}, (system, self.offered)
        if number == 1:
            assert last["role"] == "user" and REVIEW.task in last["content"], last
            self.completion(tool=("read", {"path": NOTE}))
        elif number == 2:
            assert last["role"] == "tool" and NOTE_TEXT in last["content"], last
            self.completion(tool=(REMOTE_TOOL, {}))
        elif number == 3:
            assert last["role"] == "tool", last
            description, _ = json.JSONDecoder().raw_decode(last["content"])
            assert description["api_version"] == 2 and "operations.get" in description["capabilities"]["methods"], description
            self.server.peer_origin = description["origin_agent_ref"]
            self.completion(tool=("write", {"path": NOTE, "content": "changed"}), allow_undeclared=True)
        elif number == 4:
            assert last["role"] == "tool" and "not declared" in last["content"], last
            self.completion(answer=REVIEW.answer)
        else:
            assert last["role"] == "user", last
            prompt = last["content"]
            if FOLLOW_UP in prompt:
                assert not self.offered and SKILL_TEXT not in system
                assert any(m["role"] == "assistant" and REVIEW.answer in m["content"] for m in messages), messages
                self.server.entered.set()
                assert self.server.release.wait(30), "follow-up did not finish"
                self.completion(answer=FOLLOW_UP_ANSWER)
            elif SIBLING_TASK in prompt or WITHDRAWN_TASK in prompt:
                assert self.offered == {"read"} and system.count(SKILL_TEXT) == 1, (self.offered, system)
                self.completion(answer="Only read is available.")
            elif COLD_TASK in prompt:
                assert not self.offered and SKILL_TEXT not in system
                self.completion(answer=COLD_ANSWER)
            else:
                assert RESTORED_TASK in prompt and system.count(SKILL_TEXT) == 1, (last, system)
                assert self.offered == {"ls", "read", "write"}, self.offered
                self.completion(answer=RESTORED_ANSWER)


def exercise(root, aw, observer, provider):
    env = owner_env(root)
    path = root / "owner.sock"
    workspace = root / "workspace"
    workspace.mkdir()
    note = workspace / NOTE
    note.write_text(NOTE_TEXT)
    config = root / "aw.toml"
    skill_source = root / "concise.md"
    private_source = root / "private.md"
    skill_source.write_text(SKILL_TEXT)
    private_source.write_text(PRIVATE_SKILL_TEXT)
    args = ["--config-file", config, "--state-dir", root / "state", "--workspace-directory", workspace,
            "--provider-profile", "llama", "--model-id", "fixture",
            "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]
    file_grants = ["--tools-root", workspace, "--tools-mode", "workspace", "--tools-allow", "ls,read,write"]
    attach = [aw, "attach", "--server-socket", path]

    def run(argv, *, denied=False):
        process = subprocess.run(argv, cwd=root, env=env, input=b"", capture_output=True, timeout=10)
        assert (process.returncode != 0) == denied, (argv, process.stdout, process.stderr)
        return process.stderr if denied else process.stdout

    run([aw, "skill", "add", SKILL_NAME, skill_source, "--config-file", config])
    run([aw, "skill", "add", "private-skill", private_source, "--config-file", config])

    @contextmanager
    def foreground(writes, *options):
        with subprocess.Popen([aw, "agent", *args, *file_grants, "--server-socket", path, "--server-control",
                               "--server-control-writes", writes, *options], cwd=root, env=env,
                              stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
            try:
                wait_for_socket(owner, path)
                yield run([*attach, "--attach-control-origin"]).decode().strip(), owner
            finally:
                stop_owner(owner)

    def check_raw_reads_withheld(upgrade, methods):
        with native_connection(path) as (peer, stream, request):
            request(upgrade)
            assert json.loads(stream.readline())["type"] == "hello"
            for method, params in methods:
                peer.sendall(json.dumps({"v": 2, "id": method, "method": method, "params": params}).encode() + b"\n")
                assert json.loads(stream.readline())["error"]["code"] == "unsupported"

    key, title = "create-reviewer", "Selected reviewer"
    peer_state = root / "external-state"
    peer_args = ["mcp", "serve", "--stdio", "--mcp-profile", "inspect", "--state-dir", peer_state,
                 "--provider-profile", "llama", "--model-id", "fixture",
                 "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]
    peer_options = ["--server-control-child-mcp", key, "--mcp-stdio", f"notes={aw}",
                    # The revision selects describe, omits agents.get, and requests an ungranted operations.get.
                    "--mcp-allow", "notes:aw_system_describe", "--mcp-allow", "notes:aw_agents_get"]
    for arg in peer_args:
        peer_options += ["--mcp-arg", f"notes={arg}"]
    for var in env:
        if var.startswith("XDG_") or var == "HOME":
            peer_options += ["--mcp-pass-env", f"notes={var}"]
    listing = ("harnesses.list", {"limit": 1})

    def check_withheld(call, probe, spec):
        catalog = {t["name"]: t for t in call("tools/list", {})["result"]["tools"]}
        assert "harness_revision" not in catalog["aw_agents_create"]["inputSchema"]["properties"], catalog
        refused = call("tools/call", {"name": "aw_agents_create", "arguments": {"operation_key": probe, **spec}})
        assert refused.get("error") or refused["result"]["isError"], refused
        assert tool(call, "aw_operations_get", operation_key=probe)["operation"] is None

    def skill_request(name):
        return {"from": base["revision"], "changes": {"append_skill": name, "tools": REQUESTED_TOOLS}}

    def check_skill_withheld(call, op_key, name):
        denied = call("tools/call", {"name": "aw_harnesses_prepare", "arguments": {
            "operation_key": op_key, **skill_request(name)}})
        assert denied.get("error") or denied["result"]["isError"], denied
        assert tool(call, "aw_operations_get", operation_key=op_key)["operation"] is None

    def inspect_candidates(read, summaries):
        views = []
        for prepare_key, receipt in (("prepare", base), ("alternative", candidate)):
            summary = next(row for row in summaries if row["digest"] == receipt["digest"])
            revision = tool(read, "aw_harnesses_get", revision=summary["revision"])
            assert revision == json.loads(run([*rust, "--get-candidate", prepare_key]))
            assert all(revision[field] == receipt[field] for field in ("revision", "scope_agent_ref", "digest"))
            views.append(revision)
        before, after = views
        assert before["definition"]["instructions"] == [REVIEW.instruction]
        assert before["definition"]["toolset"] == after["definition"]["toolset"]
        assert before["definition"]["tools"] == []
        assert after["definition"]["tools"] == sorted(REQUESTED_TOOLS)
        assert after["definition"]["instructions"] == [REVIEW.instruction, SKILL_TEXT]
        assert str(skill_source) not in json.dumps(after["definition"])
        diff = tool(read, "aw_harnesses_diff", before=before["revision"], after=after["revision"])
        assert diff == json.loads(run([*rust, "--diff-candidates", before["revision"], after["revision"]]))
        assert diff == {"before": before["revision"], "after": after["revision"],
                        "diff": {"fields": ["instructions", "tools"], "settings": [], "components": []}}
        return after

    with foreground("harnesses.prepare,harnesses.activate,agents.create,agents.send", "--server-control-create-task",
                    "--server-control-child-agents", "--server-control-create-harness", "--server-control-child-send", "--server-control-harness-reads",
                    "--server-control-harness-list", "--server-control-skill", SKILL_NAME, *peer_options) as (origin, owner):
        session = json.loads(run([*attach, "--attach-snapshot"]))["saved"]["session_id"]
        same_session = ["--session-id", session]
        rust = [observer, path, origin]
        create = [*rust, "--create-agent", key, title, "--harness"]
        mcp = [aw, "mcp", "attach", "--stdio", "--server-socket", path, origin]
        harness = [*mcp, "--mcp-profile", "harness", "--mcp-writes", "harnesses.prepare"]
        work = [*mcp, "--mcp-profile", "work", "--mcp-writes", "agents.create", "--mcp-create-task"]

        read_harness = [*mcp, "--mcp-profile", "harness", "--mcp-writes", "none"]
        with mcp_connection(harness, root, env) as (author, _, _):
            catalog = {t["name"] for t in author("tools/list", {})["result"]["tools"]}
            assert catalog == RECEIPT_TOOLS | HARNESS_READS | HARNESS_LIST | {"aw_harnesses_prepare"}, catalog
            empty = child_definition(REVIEW, tools=[])
            empty["limits"].update(max_model_rounds=4, max_tool_calls=3)

            def prepare_losing_reply(operation_key, params):
                with mcp_connection(harness, root, env) as (_, send, _):
                    return submit_losing_reply(send, lambda k: tool(author, "aw_operations_get", operation_key=k),
                                               "harnesses.prepare", operation_key, params,
                                               ready=lambda r: r.get("revision"))

            base = prepare_losing_reply("prepare", {"definition": empty})
            assert json.loads(run([*rust, "--recover-prepare", "prepare"])) == base
            check_skill_withheld(author, "unexported-skill", "private-skill")
            candidate = prepare_losing_reply("alternative", skill_request(SKILL_NAME))
            replay_skill = [*rust, "--prepare-skill", "alternative", base["revision"], SKILL_NAME, *REQUESTED_TOOLS]
            assert json.loads(run(replay_skill)) == candidate
            assert base["scope_agent_ref"] == candidate["scope_agent_ref"] == origin
            assert base["revision"] != candidate["revision"] and base["digest"] != candidate["digest"]
        with mcp_connection(read_harness, root, env) as (read, _, _):
            assert {t["name"] for t in read("tools/list", {})["result"]["tools"]} == RECEIPT_TOOLS | HARNESS_READS | HARNESS_LIST
            first = json.loads(run([*rust, "--list-candidates", "1"]))
            cursor = first["next_after"]
            last = tool(read, "aw_harnesses_list", limit=1, after=cursor)
            summaries = first["candidates"] + last["candidates"]
            expected = sorted(({"revision": r["revision"], "digest": r["digest"]} for r in (base, candidate)),
                              key=lambda row: row["digest"])
            assert first == {"scope_agent_ref": origin, "candidates": expected[:1], "next_after": expected[0]["digest"]}
            assert last == {"scope_agent_ref": origin, "candidates": expected[1:], "next_after": None}
            reviewed = inspect_candidates(read, summaries)
            revision = reviewed["revision"]
            assert provider.calls == 0
        spec = {"title": title, "task": REVIEW.task, "harness_revision": revision}
        with mcp_connection(work, root, env) as (lookup, _, _):
            check_withheld(lookup, key, spec)
            catalog = {t["name"] for t in lookup("tools/list", {})["result"]["tools"]}
            assert catalog.isdisjoint(HARNESS_READS | HARNESS_LIST | {"aw_harnesses_prepare"}), catalog
            assert provider.calls == 0
            with mcp_connection([*work, "--mcp-create-harness"], root, env) as (_, send, _):
                published = submit_losing_reply(send, lambda k: tool(lookup, "aw_operations_get", operation_key=k),
                                                "agents.create", key, spec, ready=lambda r: r.get("initial_input"))
            settled = settled_input(lookup, key, "agents.create")
            assert published["initial_input"]["request_id"] == settled["request_id"] and settled["turn_id"] == "1"
            original = tool(lookup, "aw_operations_get", operation_key=key)["operation"]["value"]
        assert original["initial_input"] == settled and original["agent_ref"] == published["agent_ref"]
        assert json.loads(run([*rust, "--recover-create", key])) == json.loads(run([*create, revision, REVIEW.task])) == original
        assert b"Conflict" in run([*create, base["revision"], REVIEW.task], denied=True)
        assert provider.calls == 4 and note.read_text() == NOTE_TEXT and provider.peer_origin != origin

        # Keep the exact process identity across Session replacement.
        children = {pid for entry in Path(f"/proc/{owner.pid}/task").glob("*/children")
                    for pid in entry.read_text().split()}
        peer_pid, = (pid for pid in children if os.fsencode(peer_state) in
                     Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0"))
        peer_fd = os.pidfd_open(int(peer_pid))

        child = original["agent_ref"]
        check_raw_reads_withheld({"op": "attach_control", "origin": origin}, [
            ("harnesses.list", {"scope_agent_ref": child, "limit": 1})])
        check_raw_reads_withheld({"op": "attach_child", "origin": origin, "creation_key": key}, [listing])
        with mcp_connection(read_harness, root, env) as (read, _, _):
            wrong = read("tools/call", {"name": "aw_harnesses_list", "arguments": {
                "scope_agent_ref": child, "limit": 1}})
            assert wrong.get("error") or wrong["result"]["isError"], wrong
        with mcp_connection([*mcp, "--mcp-profile", "work", "--mcp-writes", "agents.send"], root, env) as (parent, _, _):
            denied = parent("tools/call", {"name": "aw_agents_send", "arguments": {
                "agent_ref": child, "text": FOLLOW_UP, "operation_key": "unselected-child"}})
            assert denied.get("error") or denied["result"]["isError"], denied
            assert tool(parent, "aw_operations_get", operation_key="unselected-child")["operation"] is None

        # A client can choose the next revision from the current Agent without reading any Turn.
        inspect_child = [*mcp, "--mcp-profile", "inspect", "--mcp-child", key]
        observe = [*rust, "--observe-child", key]
        run([*rust, "--resume-child", key], denied=True)
        before = json.loads(run(observe))
        assert before["value"]["agent"]["agent_ref"] == child and before["value"]["kind"] == "agent", before
        first_binding = before["value"]["selected_harness"]["binding"]
        assert first_binding == {"agent_ref": child, "binding_revision": "1",
                                 "revision": revision, "digest": reviewed["digest"]}
        activation_key = "restore-original-instructions"
        expected_binding = first_binding["binding_revision"]
        replacement = base["revision"]
        switch = [*mcp, "--mcp-profile", "harness", "--mcp-writes", "harnesses.activate", "--mcp-child", key]
        activate = [*rust, "--activate-child", key]
        request = {"agent_ref": child, "revision": replacement, "expected_binding": expected_binding,
                   "boundary": "next_turn"}
        with mcp_connection(switch, root, env) as (control, _, _):
            catalog = {t["name"]: t for t in control("tools/list", {})["result"]["tools"]}
            assert set(catalog) == RECEIPT_TOOLS | {"aw_harnesses_activate"}, catalog
            assert catalog["aw_harnesses_activate"]["inputSchema"]["properties"]["agent_ref"]["const"] == child
            wrong = control("tools/call", {"name": "aw_harnesses_activate", "arguments": {
                **request, "agent_ref": origin, "operation_key": "wrong-agent"}})
            assert wrong.get("error") or wrong["result"]["isError"], wrong
            assert tool(control, "aw_operations_get", operation_key="wrong-agent")["operation"] is None
            with mcp_connection(inspect_child, root, env) as (read, watch, receive):
                assert tool(read, "aw_jobs_get", ref=child) == before
                pending = watch("tools/call", {"name": "aw_jobs_get", "arguments": {
                    "ref": child, "after": before["version"], "wait_ms": 15000}})
                with mcp_connection(switch, root, env) as (_, send, _):
                    changed = submit_losing_reply(send, lambda k: tool(control, "aw_operations_get", operation_key=k),
                                                  "harnesses.activate", activation_key, request, ready=lambda r: "binding" in r)
                after = receive(pending)["result"]["structuredContent"]
            assert after["status"] == "snapshot" and after["version"] != before["version"], after
            assert after["value"]["selected_harness"] == {"status": "bound", "binding": changed["binding"]}
            assert json.loads(run([*observe, after["version"], "25"])) == {"status": "unchanged", "version": after["version"]}
        saved = json.loads(run([*rust, "--operation", activation_key]))
        assert saved["operation_ref"] == {"origin_agent_ref": origin, "operation_key": activation_key}
        assert saved["disposition"] == "applied" and saved["value"] == {"method": "harnesses.activate", "value": changed}
        assert changed["binding"] == {"agent_ref": child, "binding_revision": "2",
                                      "revision": replacement, "digest": base["digest"]}
        replay_activation = [*activate, activation_key, expected_binding, replacement]
        assert json.loads(run(replay_activation)) == changed
        assert b"Conflict" in run([*activate, "stale-binding", expected_binding, revision], denied=True)
        assert json.loads(run([*rust, "--operation", "stale-binding"])) is None
        assert provider.calls == 4

        send_key = "review-follow-up"
        child_work = [*mcp, "--mcp-profile", "work", "--mcp-writes", "agents.send", "--mcp-child", key]
        rust_send = [*rust, "--send-child", key, send_key]
        with mcp_connection(child_work, root, env) as (selected, _, _):
            tools = {t["name"]: t for t in selected("tools/list", {})["result"]["tools"]}
            assert set(tools) == {"aw_system_describe", "aw_operations_get", "aw_agents_send"}, tools
            assert tools["aw_agents_send"]["inputSchema"]["properties"]["agent_ref"]["const"] == child
            wrong = selected("tools/call", {"name": "aw_agents_send", "arguments": {
                "agent_ref": origin, "text": FOLLOW_UP, "operation_key": "wrong-target"}})
            assert wrong.get("error") or wrong["result"]["isError"], wrong
            assert tool(selected, "aw_operations_get", operation_key="wrong-target")["operation"] is None
            try:
                with mcp_connection(child_work, root, env) as (_, send, _):
                    sent = submit_losing_reply(send, lambda k: tool(selected, "aw_operations_get", operation_key=k),
                                              "agents.send", send_key, {"agent_ref": child, "text": FOLLOW_UP},
                                              ready=lambda value: value.get("receipt"))
                assert provider.entered.wait(10), "the reviewer's worker never received the follow-up"
                assert sent["agent_ref"] == child
                running = json.loads(run([*observe, after["version"]]))
                assert running["value"]["agent"]["active_turn"] == "2", running
                run([*rust, "--resume-child", key, send_key], denied=True)
                run([*mcp, "--mcp-child", key, "--mcp-child-send-turn", send_key], denied=True)
                assert running["value"]["selected_harness"] == after["value"]["selected_harness"]
                # Replaying the committed operation during the active Turn cannot reinstall it.
                assert json.loads(run(replay_activation)) == changed
                run([*activate, "busy-child", "2", revision], denied=True)
                assert json.loads(run([*rust, "--operation", "busy-child"])) is None
                replay = json.loads(run([*rust_send, FOLLOW_UP]))
                assert replay["request_id"] == sent["receipt"]["request_id"]
                assert b"Conflict" in run([*rust_send, "Different follow-up."], denied=True)
            finally:
                provider.release.set()
            follow_up = settled_input(selected, send_key)
            assert follow_up["request_id"] == replay["request_id"] and follow_up["turn_id"] == "2"
            assert provider.calls == 5

        sibling_key = "sibling-with-same-revision"
        sibling = json.loads(run([*rust, "--create-agent", sibling_key, "Sibling", "--harness", revision, SIBLING_TASK]))
        with mcp_connection(work, root, env) as (lookup, _, _):
            assert settled_input(lookup, sibling_key, "agents.create")["turn_id"] == "1"
            assert sibling["agent_ref"] != child and provider.calls == 6
            try:
                assert not select.select([peer_fd], [], [], 0)[0], "peer exited before Session replacement"
                snapshot = json.loads(run([*attach, "--attach-snapshot"]))
                reset_view(path, snapshot["revision"])
                assert select.select([peer_fd], [], [], 5)[0], "external MCP server survived Session replacement"
                assert owner.poll() is None
            finally:
                os.close(peer_fd)
            stale = lookup("tools/call", {"name": "aw_operations_get", "arguments": {"operation_key": key}})["result"]
            assert stale["isError"] and stale["structuredContent"]["code"] == "unavailable", stale

    # The same registered name now has different bytes and later owners do not export it.
    skill_source.write_text(UPDATED_SKILL_TEXT)
    exact_reads = (("harnesses.get", {"revision": revision}),
                   ("harnesses.diff", {"before": base["revision"], "after": revision}))

    with foreground("agents.create,agents.send,harnesses.activate", "--server-control-create-task",
                    "--server-control-child-send", *same_session) as (reopened, _):
        assert reopened == origin
        assert json.loads(run(replay_activation)) == changed
        run([*activate, "cold-activate", "2", revision], denied=True)
        assert json.loads(run([*rust, "--operation", "cold-activate"])) is None
        with mcp_connection(harness, root, env) as (limited, _, _):
            assert {t["name"] for t in limited("tools/list", {})["result"]["tools"]} == RECEIPT_TOOLS
            denied = limited("tools/call", {"name": "aw_harnesses_prepare",
                             "arguments": {"operation_key": "no-prepare", "definition": child_definition(REVIEW)}})
            assert denied.get("error") or denied["result"]["isError"], denied
            assert tool(limited, "aw_operations_get", operation_key="no-prepare")["operation"] is None
        check_raw_reads_withheld({"op": "attach_control", "origin": origin}, [*exact_reads, listing])
        run([*rust, "--resume-child", key, send_key], denied=True)
        # Receipt replay still works after shutdown. A new send needs the original child worker.
        assert json.loads(run([*rust_send, FOLLOW_UP])) == follow_up
        run([*rust, "--send-child", key, "cold-fresh", "New work."], denied=True)
        with mcp_connection(mcp, root, env) as (read, _, _):
            assert tool(read, "aw_operations_get", operation_key="cold-fresh")["operation"] is None
        run([*rust, "--create-agent", "withheld", title, "--harness", revision, REVIEW.task], denied=True)
        with mcp_connection([*work, "--mcp-create-harness"], root, env) as (limited, _, _):
            check_withheld(limited, "withheld", spec)

    # Reopen with metadata-only Harness access; child inspection still has its own scope.
    with foreground("none", "--server-control-harness-list", "--server-control-child-turns", *same_session) as (reopened, _):
        assert reopened == origin
        with mcp_connection(read_harness, root, env) as (read, _, _):
            assert {t["name"] for t in read("tools/list", {})["result"]["tools"]} == RECEIPT_TOOLS | HARNESS_LIST
            assert tool(read, "aw_harnesses_list", scope_agent_ref=origin, limit=1) == first
            assert json.loads(run([*rust, "--list-candidates", "1", cursor])) == last
        check_raw_reads_withheld({"op": "attach_control", "origin": origin}, exact_reads)
        check_raw_reads_withheld({"op": "attach_child_turn", "origin": origin, "creation_key": key}, [listing])
        check_raw_reads_withheld({"op": "attach_child", "origin": origin, "creation_key": key, "send_key": send_key}, [listing])
        assert provider.calls == 6

    with foreground("none", "--server-control-child-turns", "--server-control-harness-reads",
                    "--server-control-child-agents", *same_session) as (reopened, _):
        assert reopened == origin
        cold = json.loads(run(observe))
        with mcp_connection(inspect_child, root, env) as (read, _, _):
            assert tool(read, "aw_jobs_get", ref=child) == cold
        assert cold["value"]["agent"].get("active_turn") is None
        assert cold["value"]["selected_harness"] == after["value"]["selected_harness"]
        run([*rust, "--send-child", key, "read-only-send", FOLLOW_UP], denied=True)
        assert json.loads(run([*rust, "--operation", activation_key])) == saved
        with mcp_connection(read_harness, root, env) as (read, _, _):
            assert {t["name"] for t in read("tools/list", {})["result"]["tools"]} == RECEIPT_TOOLS | HARNESS_READS
            for prepare_key, receipt in (("prepare", base), ("alternative", candidate)):
                recovered = tool(read, "aw_operations_get", operation_key=prepare_key)["operation"]["value"]
                assert recovered == json.loads(run([*rust, "--recover-prepare", prepare_key])) == receipt
            assert inspect_candidates(read, summaries) == reviewed
            assert provider.calls == 6
        check_raw_reads_withheld({"op": "attach_control", "origin": origin}, [listing])
        check_raw_reads_withheld({"op": "attach_child_turn", "origin": origin, "creation_key": key}, exact_reads)
        run_result = json.loads(run([*rust, "--resume-child", key]))
        target = f"{original['agent_ref']}/t:{settled['turn_id']}"
        with mcp_connection([*mcp, "--mcp-child-turn", key], root, env) as (inspect, _, _):
            assert tool(inspect, "aw_operations_get", operation_key=key)["operation"]["value"] == original
            observed = tool(inspect, "aw_jobs_get", ref=target)["value"]
        assert run_result["submission"] == settled and run_result["turn"] == observed["job"]
        assert observed["job"]["observation"]["result"]["answer"] == REVIEW.answer
        selected = run_result["admitted_harness"]
        assert selected == observed["admitted_harness"] and selected["status"] == "bound", selected
        binding = selected["binding"]
        assert binding["agent_ref"] == original["agent_ref"] and binding["binding_revision"] == "1", binding
        assert binding["revision"] == revision and binding["digest"] == reviewed["digest"], binding

        continued = json.loads(run([*rust, "--resume-child", key, send_key]))
        follow_up_turn = f"{child}/t:{follow_up['turn_id']}"
        with mcp_connection([*mcp, "--mcp-child", key, "--mcp-child-send-turn", send_key], root, env) as (read, _, _):
            catalog = {t["name"] for t in read("tools/list", {})["result"]["tools"]}
            assert catalog == {"aw_system_describe", "aw_operations_get", "aw_jobs_get"}, catalog
            denied = read("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": target}})
            assert denied.get("error") or denied["result"]["isError"], denied
            result = tool(read, "aw_jobs_get", ref=follow_up_turn)["value"]
            assert tool(read, "aw_operations_get", operation_key="read-only-send")["operation"] is None
        assert continued["operation_ref"] == {"origin_agent_ref": origin, "operation_key": send_key}
        assert continued["submission"] == follow_up and continued["turn"] == result["job"]
        assert continued["admitted_harness"] == result["admitted_harness"] == {
            "status": "bound", "binding": changed["binding"]}
        assert result["job"]["observation"]["result"]["answer"] == FOLLOW_UP_ANSWER

    # Restore this exact child, then check its original host ceiling on the live worker.
    with foreground("agents.create,agents.send,harnesses.prepare,harnesses.activate", "--server-control-create-task",
                    "--server-control-create-harness", "--server-control-child-send", "--server-control-child-turns",
                    *same_session) as (reopened, _):
        assert reopened == origin and json.loads(run([*create, revision, REVIEW.task])) == original
        assert provider.calls == 6

        def check_next_turn(send_key, task, turn_id, answer, binding):
            run([*rust, "--send-child", key, send_key, task])
            with mcp_connection(child_work, root, env) as (lookup, _, _):
                assert settled_input(lookup, send_key)["turn_id"] == turn_id
            final = json.loads(run([*rust, "--resume-child", key, send_key]))
            assert final["turn"]["observation"]["result"]["answer"] == answer
            assert final["admitted_harness"]["binding"] == binding

        check_next_turn("after-wake", COLD_TASK, "3", COLD_ANSWER, changed["binding"])
        restored = json.loads(run([*activate, "reselect-remote", "2", revision]))
        check_next_turn("without-remote", WITHDRAWN_TASK, "4", "Only read is available.", restored["binding"])
        with mcp_connection(harness, root, env) as (author, _, _):
            assert json.loads(run(replay_skill)) == candidate
            assert tool(author, "aw_operations_get", operation_key="alternative")["operation"]["value"] == candidate
            check_skill_withheld(author, "withdrawn-skill", SKILL_NAME)
            def with_rounds(rounds):
                limits = {**empty["limits"], "max_model_rounds": rounds}
                return tool(author, "aw_harnesses_prepare", operation_key=f"rounds-{rounds}",
                            **{"from": candidate["revision"], "changes": {"tools": None, "limits": limits}})
            too_large = with_rounds(32)
            two_rounds = with_rounds(2)
        run([*activate, "change-rounds", "3", too_large["revision"]], denied=True)
        assert json.loads(run([*rust, "--operation", "change-rounds"])) is None
        updated = json.loads(run([*activate, "change-rounds", "3", two_rounds["revision"]]))
        assert updated["binding"] == {"agent_ref": child, "binding_revision": "4",
                                      "revision": two_rounds["revision"], "digest": two_rounds["digest"]}
        assert json.loads(run(replay_activation)) == changed
        assert provider.calls == 8
        check_next_turn("after-restore", RESTORED_TASK, "5", RESTORED_ANSWER, updated["binding"])

    with mcp_connection([aw, "mcp", "serve", "--stdio", "--mcp-profile", "inspect", *args, *same_session],
                        root, env, expect_resources=True) as (inspect, _, _):
        page = tool(inspect, "aw_agents_list", project_ref=origin.rsplit("/", 1)[0], limit=64)
        assert page["next_after"] is None, page
        assert [a["agent_ref"] for a in page["agents"] if a["title"] == title] == [child], page
        assert [a["agent_ref"] for a in page["agents"] if a["title"] == "Sibling"] == [sibling["agent_ref"]], page
    assert provider.calls == 9 and note.read_text() == NOTE_TEXT


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--observer", required=True, type=Path)
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-selected-child-") as directory, HTTPServer(("127.0.0.1", 0), ReviewerProvider) as provider:
        provider.calls = 0
        provider.entered, provider.release = threading.Event(), threading.Event()
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), options.aw.resolve(), options.observer.resolve(), provider)
        finally:
            provider.shutdown()
    print("One selected child called the external MCP tool. Its sibling used the same revision and saw only read. "
          "Empty selection hid all tools; the saved revision respected withdrawal after restart. "
          "Six Turns, nine fixture calls, zero from preparation, activation, replay or observation.")
