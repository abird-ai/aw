"""Exercise inline questions, reconnect and independent work on the stock private Linux owner."""
import argparse
import json
from http.server import HTTPServer
from pathlib import Path
import re
import secrets
import subprocess
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import Provider, mcp_connection, owner_env
from test_web_steer import BrowserClient, BrowserOwner, composer_api, run_composer_ide, until, workspace


PROMPT = "Ask how to format the result, then run the workspace worker while waiting for my answer."
REQUIRED_PROMPT = "Start the workspace worker in the background and ask which format to use before writing the report."
QUESTION = "Which format should the report use?"
OPTIONS = ["Concise", "Detailed"]
SECOND_QUESTION = "Is there an optional note for the report?"
ENDPOINT = "prompts/question"


class QuestionProvider(Provider):
    def respond(self, request, number):
        messages = request["messages"]
        self.server.transcript.append(messages)
        if number == 1:
            self.completion(tool=("ask_user", {"question": QUESTION, "options": OPTIONS}))
        elif number == 2:
            self.completion(tool=("ask_user", {"question": SECOND_QUESTION}))
        elif number == 3:
            self.completion(tool=("bash", {"command": "sh worker.sh", "timeout_secs": 40}))
        else:
            tools = " ".join(str(m.get("content")) for m in messages if m["role"] == "tool")
            users = " ".join(str(m.get("content")) for m in messages if m["role"] == "user")
            marker = re.search(r"AW-MARKER-[0-9a-f]{24}", tools)
            answer = re.search(r"AW-ANSWER-[0-9a-f]{16}|Concise|Detailed", users)
            self.completion(answer=f"{marker.group()} {answer.group()}" if marker and answer else "Missing result or answer.")


def check_history(client, saved, turn_id, native, answer=None):
    snap = client.api("session")
    turn, = snap["turns"]
    assert turn["id"] == turn_id
    query = {"expected_instance": snap["instance"], "expected_revision": snap["revision"],
             "session_id": saved["session_id"], "branch_id": saved["branch_id"], "search": ""}

    def check(name, matches):
        page = client.api("prompts/history", {**query, "filter": name})
        assert page == {"matches": matches, "more": False}, (name, page)

    # The opening prompt always came from the browser, even with --native.
    opening = {"turn_index": 0, "message_index": 0, "origin": "human"}
    matches = [opening]
    updates = [(i, m["content"]) for i, m in enumerate(turn["context_messages"]) if i > 0 and m["role"] == "user"]
    if answer is not None:
        (index, content), = updates
        assert json.loads(content) == answer
        matches.insert(0, {"turn_index": 0, "message_index": index, "origin": "unknown" if native else "human"})
    else:
        assert not updates, updates
    check("all", matches)
    check("mine", [opening] if native else matches)
    check("turns", [] if native and answer is not None else matches)


def exercise(root, aw, provider, native=False):
    env = owner_env(root)
    action = composer_api(root, aw, env, native)
    marker = workspace(root)
    answer = "AW-ANSWER-" + secrets.token_hex(8)
    request_id = str(uuid4())

    def lookup(client, call_id):
        return action(client, ENDPOINT, {"action": "inspect", "request_id": request_id, "call_id": call_id})

    with BrowserOwner(root, aw, provider, env, tools_allow="ask_user,bash") as client:
        snap = client.api("session")
        saved = snap["saved"]
        original = client.api("prompts", {"request_id": request_id, "expected_revision": snap["revision"],
                              "session_id": saved["session_id"], "branch_id": saved["branch_id"],
                              "prompt": PROMPT}, status=202)
        try:
            # No browser or MCP connection is open while both tools return and the shell starts.
            until(lambda: (root / "tool-started").exists(), "a real Process to start while questions are unanswered")
            reconnected = BrowserClient(client.origin)
            reconnected.cookie = client.cookie
            pending = reconnected.api("session")["pending"]
            questions = [r["call"] for r in pending["tool_records"] if r.get("call", {}).get("name") == "ask_user"]
            first, second = [call["id"] for call in questions]
            found = lookup(reconnected, first)
            assert found["question"] == {"question": QUESTION, "options": OPTIONS}, found
            assert found["status"] == lookup(reconnected, second)["status"] == "pending"
            shell, = [r["call"]["id"] for r in pending["tool_records"] if r.get("call", {}).get("name") == "bash"]
            action(reconnected, ENDPOINT, {"action": "inspect", "request_id": request_id, "call_id": shell}, status=403)
            assert provider.calls == 3
            turn = pending["steer"]["turn_id"]
            reply = {"action": "answer", "request_id": request_id, "call_id": first,
                     "expected_instance": snap["instance"], "run_id": original["run_id"],
                     "turn_id": turn, "inputs_revision": found["inputs_revision"], "text": answer}
            action(reconnected, ENDPOINT, {**reply, "text": "å" * 2049}, status=413)
            action(reconnected, ENDPOINT, {**reply, "turn_id": turn + 1}, status=409)
            action(reconnected, ENDPOINT, {**reply, "expected_instance": "expired-instance"}, status=409)
            assert lookup(reconnected, first)["status"] == "pending"
            action(reconnected, ENDPOINT, reply, drop_reply=True)
            assert lookup(reconnected, first)["status"] == "accepted"
            assert action(reconnected, ENDPOINT, reply)["status"] == "accepted"
            action(reconnected, ENDPOINT, {**reply, "text": "A different reply"}, status=409)
            assert lookup(reconnected, second)["status"] == "pending" and provider.calls == 3
        finally:
            (root / "release-tool").touch()

        def completed():
            view = client.api("session")
            return view["turns"] if not view["busy"] and view["turns"] else None

        result, = until(completed, "the original Turn to apply one answer and settle")
        assert result["id"] == turn and result["answer"] == f"{marker} {answer}", result["answer"]
        assert lookup(client, first)["status"] == "applied"
        assert lookup(client, second)["status"] == "closed"
        action(client, ENDPOINT, {**reply, "call_id": second}, status=409)
        users = [m["content"] for m in provider.transcript[-1] if m["role"] == "user"]
        assert len(users) == 2 and users[0] == PROMPT and users[1].count(answer) == 1
        expected_answer = {"question_call_id": first, "answer": answer}
        assert json.loads(users[1]) == expected_answer
        assert (root / "tool-started").read_text() == "run" and provider.calls == 4

    with BrowserOwner(root, aw, provider, env, session_id=saved["session_id"], tools_allow="ask_user,bash") as restored:
        assert lookup(restored, first)["status"] == "applied"
        assert lookup(restored, second)["status"] == "closed"
        check_history(restored, saved, turn, native, expected_answer)
        origin = subprocess.check_output([aw, "attach", "--server-socket", root / "owner.sock", "--attach-control-origin"],
                                         cwd=root, env=env, text=True).strip()
        turn_ref = f"{origin}/t:{turn}"
        args = [aw, "mcp", "attach", "--stdio", "--server-socket", root / "owner.sock", origin, "--mcp-turn", turn_ref]
        with mcp_connection(args, root, env) as (call, _, _):
            reply = call("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": turn_ref}})
            observation = reply["result"]["structuredContent"]["value"]["job"]["observation"]
            assert observation["status"] == "completed" and observation["result"]["answer"] == result["answer"]
        assert provider.calls == 4
    print("PASS: two app-authored questions, one independent shell, one applied answer in the original Turn, "
          "one unanswered question closed, lost-reply recovery, cold lookup and MCP result. Four provider requests.")


class RequiredProvider(Provider):
    def respond(self, request, number):
        messages = request["messages"]
        self.server.transcript.append(messages)
        if number == 1:
            self.completion(tool=("bash", {"command": "sh worker.sh > independent-result", "background": True}))
        elif number == 2:
            self.completion(tools=[
                ("ask_user", {"question": QUESTION, "options": OPTIONS, "wait_for": "Write the report"}),
                ("write", {"path": "premature.txt", "content": "Unanswered proposal"}),
            ])
        elif number == 3:
            answers = [json.loads(m["content"]) for m in messages if m["role"] == "user" and m["content"] != REQUIRED_PROMPT]
            reply, = answers
            self.completion(tool=("write", {"path": "report.txt", "content": reply["answer"]}))
        else:
            self.completion(answer="Report written.")


def exercise_required(root, aw, provider, resolution="answer", native=False, vscode=None, extra=()):
    env = owner_env(root)
    action = composer_api(root, aw, env, native)
    marker = workspace(root)
    text = "AW-ANSWER-" + secrets.token_hex(8)
    request_id = str(uuid4())
    tool_grants = "ask_user,bash,write"
    if vscode:
        with BrowserOwner(root, aw, provider, env, tools_allow=tool_grants) as client:
            observed = run_composer_ide(root, aw, env, vscode, extra, AW_IDE_MODE="question",
                                        AW_IDE_PROMPT=REQUIRED_PROMPT, AW_IDE_QUESTION=QUESTION,
                                        AW_IDE_ANSWER=OPTIONS[0], AW_IDE_RESOLUTION=resolution, AW_IDE_MARKER=marker)
            inspect = {"action": "inspect", "request_id": observed["request_id"], "call_id": observed["call_id"]}
            final = action(client, ENDPOINT, inspect)
            assert final["status"] == ("applied" if resolution == "answer" else "skipped")
            assert provider.calls == (4 if resolution == "answer" else 2)
            assert (root / "tool-started").read_text() == "run"
            if resolution == "answer":
                users = [m["content"] for m in provider.transcript[-1] if m["role"] == "user"]
                assert len(users) == 2 and users[0] == REQUIRED_PROMPT
                assert json.loads(users[1]) == {"question_call_id": observed["call_id"], "answer": OPTIONS[0]}
        with BrowserOwner(root, aw, provider, env, session_id=observed["session_id"], tools_allow=tool_grants) as reopened:
            assert action(reopened, ENDPOINT, inspect) == final
            assert provider.calls == (4 if resolution == "answer" else 2)
        print(f"PASS: real IDE required question {resolution}, independent Process, exact original call and cold lookup.")
        return
    with BrowserOwner(root, aw, provider, env, tools_allow=tool_grants) as client:
        view = client.api("session")
        saved = view["saved"]
        original = {"request_id": request_id, "expected_revision": view["revision"],
                    "session_id": saved["session_id"], "branch_id": saved["branch_id"], "prompt": REQUIRED_PROMPT}
        run_id = client.api("prompts", original, status=202)["run_id"]
        tab = BrowserClient(client.origin)
        tab.cookie = client.cookie

        def waiting():
            pending = tab.api("session")["pending"]
            if not pending:
                return None
            for record in pending["tool_records"]:
                if record["call"]["name"] == "ask_user" and record["status"] == "running":
                    key = {"request_id": request_id, "call_id": record["call"]["id"]}
                    result = action(tab, ENDPOINT, {"action": "inspect", **key})
                    if result["status"] == "waiting":
                        return key, result, pending["steer"]["turn_id"]
            return None

        try:
            key, question, turn = until(waiting, "the required question on the reconnected tab")
            assert question["question"]["wait_for"] == "Write the report", question
        finally:
            (root / "release-tool").touch()

        output = root / "independent-result"
        until(lambda: output.exists() and output.read_text().strip() == marker, "independent Process completion")
        lookup = {"action": "inspect", **key}
        assert action(tab, ENDPOINT, lookup)["status"] == "waiting" and provider.calls == 2
        report, premature = root / "report.txt", root / "premature.txt"
        assert not report.exists() and not premature.exists()
        target = {**key, "expected_instance": view["instance"], "run_id": run_id, "turn_id": turn}
        steer = {"action": "inspect", "request_id": request_id, "key": str(uuid4())}
        action(tab, "prompts/steer", {**steer, "action": "send", "expected_instance": view["instance"],
                                  "run_id": run_id, "turn_id": turn, "inputs_revision": question["inputs_revision"],
                                  "text": "Competing steer"}, status=409)
        held = action(tab, "prompts/steer", steer)
        assert held["add"] is None and held["send"] is None, held
        reply = {**target, "action": "answer", "text": text, "inputs_revision": question["inputs_revision"]}
        action(tab, ENDPOINT, {**reply, "turn_id": turn + 1}, status=409)
        if resolution == "answer":
            action(tab, ENDPOINT, reply, drop_reply=True)
        elif resolution == "skip":
            action(tab, ENDPOINT, {**target, "action": "skip"}, drop_reply=True)
        elif resolution == "cancel":
            tab.api("cancel", {"expected_instance": view["instance"], "run_id": run_id})

        def settled():
            snapshot = tab.api("session")
            if snapshot["busy"]:
                return None
            assert snapshot["turns"], (snapshot["last_error"], snapshot["needs_reconciliation"],
                                       tab.api("prompts/receipt", {"request_id": request_id}))
            return snapshot["turns"]

        result, = until(settled, "the original dependent Turn to settle", 42)
        assert result["id"] == turn and not premature.exists()
        assert (root / "tool-started").read_text() == "run"
        expected_answer = None
        if resolution == "answer":
            assert result["outcome"] == "completed" and result["answer"] == "Report written.", result
            assert report.read_text() == text and provider.calls == 4
            writes = [(r["call"]["arguments"]["path"], r["status"]) for r in result["tool_records"]
                      if r["call"]["name"] == "write"]
            assert writes == [("premature.txt", "denied"), ("report.txt", "succeeded")], writes
            users = [m["content"] for m in provider.transcript[-1] if m["role"] == "user"]
            assert len(users) == 2 and users[0] == REQUIRED_PROMPT
            expected_answer = {"question_call_id": key["call_id"], "answer": text}
            assert json.loads(users[1]) == expected_answer
            assert action(tab, ENDPOINT, reply)["status"] == "applied"
            action(tab, ENDPOINT, {**reply, "text": "Changed after settlement"}, status=409)
        else:
            expected = "cancelled" if resolution == "cancel" else "failed"
            assert result["outcome"] == expected and result["needs_reconciliation"], result
            assert tab.api("session")["needs_reconciliation"] and provider.calls == 2
            assert not report.exists()
            action(tab, ENDPOINT, reply, status=409)
        final_status = action(tab, ENDPOINT, lookup)["status"]
        assert final_status == {"answer": "applied", "skip": "skipped", "cancel": "closed", "expire": "expired"}[resolution], final_status
    with BrowserOwner(root, aw, provider, env, tools_allow=tool_grants, session_id=saved["session_id"]) as restored:
        assert action(restored, ENDPOINT, lookup)["status"] == final_status
        check_history(restored, saved, turn, native, expected_answer)
        assert restored.api("prompts", original, status=202)["run_id"] == run_id
        assert provider.calls == (4 if resolution == "answer" else 2)
    print(f"PASS: required question {resolution}, independent Process finished during wait, "
          f"original status {final_status} recovered after restart, {provider.calls} provider calls.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--required", choices=["answer", "skip", "cancel", "expire"],
                        help="Exercise the required question with this resolution.")
    parser.add_argument("--native", action="store_true", help="Exercise the stock native composer command")
    parser.add_argument("--vscode", type=Path, help="Optional real required-question desktop workflow")
    parser.add_argument("--vscode-arg", action="append", default=[])
    args = parser.parse_args()
    if args.vscode and args.required not in ("answer", "skip"):
        parser.error("Desktop workflow requires --required answer or skip")
    aw = args.aw.resolve()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), RequiredProvider if args.required else QuestionProvider) as provider:
        provider.calls, provider.transcript = 0, []
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            if args.required:
                exercise_required(Path(tmp), aw, provider, args.required, args.native or bool(args.vscode),
                                  args.vscode.resolve() if args.vscode else None, args.vscode_arg)
            else:
                exercise(Path(tmp), aw, provider, args.native)
        finally:
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
