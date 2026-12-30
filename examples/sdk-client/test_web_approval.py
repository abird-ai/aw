"""Review a real test repair, a declined revert, and a write racing a local editor."""
import argparse
from contextlib import closing
import hashlib
import json
import os
from http.server import HTTPServer
from pathlib import Path
import secrets
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import Provider, owner_env
from test_web_steer import BrowserClient, BrowserOwner, composer_api, until, web_server, workspace


ENDPOINT = "prompts/approval"
REPORT_REQUEST = "Summarize in one sentence and include a checklist."
REPORT = "## Summary\nAddition fixed and tested.\n\n## Todo\n- [x] Fix addition\n- [ ] Review the diff"


class WriteProvider(Provider):
    def respond(self, request, number):
        if number in (1, 3):
            self.completion(tool=("bash", {"command": "python3 -B test_add.py"}))
        elif number == 2:
            assert "expected seven" in str(request["messages"][-1]["content"])
            self.completion(tool=("write", self.server.proposals[0]))
        elif number == 4:
            assert self.server.marker in str(request["messages"][-1]["content"])
            self.completion(answer=self.server.marker)
        elif number == 5:
            self.completion(tool=("write", self.server.proposals[1]))
        elif number == 6:
            self.completion(tool=("write", self.server.proposals[2]))
        else:
            assert number == 7 and "source changed" in request["messages"][-1]["content"]
            self.completion(answer="The file changed.")


class CodingProvider(Provider):
    """Advance only on real Tool observations and user decisions from the client."""
    def respond(self, request, number):
        messages = request["messages"]
        users = [m["content"] for m in messages if m["role"] == "user"]
        if number == 1:
            self.completion(tools=[("grep", {"pattern": "def add", "glob": "*.py"}),
                                   ("read", {"path": "calc.py"})])
        elif number == 2:
            assert "calc.py" in messages[-2]["content"] and "a - b" in messages[-1]["content"]
            self.completion(tool=("bash", {"command": "python3 -B test_add.py"}))
        elif number == 3:
            assert "expected seven" in messages[-1]["content"]
            self.completion(tool=("bash", {"command": "sh worker.sh", "timeout_secs": 40}))
        elif number == 4:
            assert users[1:] == ["Retest the repair."]
            self.completion(tool=("bash", {"command": "sh independent.sh", "background": True}))
        elif number == 5:
            self.completion(tool=("ask_user", {"question": "Which change?", "options": ["Fix addition", "Neither"],
                                                "wait_for": "Repair calc.py"}))
        elif number == 6:
            assert json.loads(users[-1]) == {"question_call_id": "call_ask_user_5", "answer": "Fix addition"}
            self.completion(tool=("write", self.server.proposals[0]))
        elif number == 7:
            # Keep this write the latest approval until the browser reopens it.
            assert self.server.reviewed.wait(40)
            self.completion(tool=("bash", {"command": "python3 -B test_add.py"}))
        elif number == 8:
            assert self.server.marker in messages[-1]["content"]
            self.completion(answer=self.server.marker)
        elif number == 9:
            assert users[-1] == REPORT_REQUEST
            self.completion(answer=REPORT)
        elif number == 10:
            assert not self.offered and len(users) == 1
            envelope = json.loads(users[0])
            assert envelope["focus"] == "Describe test coverage."
            assert self.server.marker in str(envelope["evidence"])
            assert "original local draft" not in users[0]
            self.completion(answer="## Summary\nArithmetic covered.\n## Todo\n- [x] Check addition")
        elif number == 11:
            self.completion(tool=("write", self.server.proposals[1]))
        elif number == 12:
            self.completion(tool=("ask_user", {"question": "Continue working?", "wait_for": "More edits"}))
        elif number == 13:
            assert users[-1] == "Report the test result without more edits."
            assert self.server.marker in str(messages)
            self.completion(answer="The addition test passed.")
        elif number == 14:
            assert users == ["Repair the arithmetic."] and "a - b" not in str(messages)
            self.completion(tools=[("read", {"path": "calc.py"}),
                                   ("batch", {"ops": [["read", {"path": "calc.py"}],
                                                      ["read", {"path": "binary.dat"}],
                                                      ["read", {"path": "calc.py"}, "2.fail"]]})])
        elif number == 15:
            assert "a - b" in messages[-2]["content"]
            assert "mixed ok=2 fail=1" in messages[-1]["content"], messages[-1]
            self.completion(tool=("write", self.server.proposals[0]))
        else:
            assert number == 16
            self.completion(answer="Direct repair completed.")


def rendered_repair(root, aw, provider, env, options, chrome, path, fixed):
    from test_remote_workspace import rendered_browser

    repo = path.parent
    options["workspace"] = repo
    workspace(repo)
    (repo / "independent.sh").write_text(
        "set -eu\nwhile [ ! -f release-check ]; do sleep 0.1; done\npython3 -B test_add.py 2> check-result\n")
    provider.reviewed = threading.Event()
    options["tools_allow"] = "ls,find,grep,read,write,bash,ask_user"
    options["extra_args"] += ("--web-approve-bash",)
    with web_server(root, aw, provider, env, **options) as (_, origin, code):
        with rendered_browser(root, env, chrome, origin, "local", provider.marker) as phase:
            try:
                phase("coding_start", code)
                until(lambda: (repo / "tool-started").exists(), "foreground worker")
                assert (repo / "tool-started").read_text() == "run"
                (repo / "release-tool").touch()
                phase("coding_question")
                (repo / "release-check").touch()
                until(lambda: (repo / "check-result").exists() and "expected seven" in
                      (repo / "check-result").read_text(), "independent test while waiting")
                assert provider.calls == 5 and "a - b" in path.read_text()
                phase("coding_approve")
                assert path.read_text() == fixed
                version = file_version(path)
                provider.reviewed.set()
                phase("coding_review")
                snapshot = subprocess.check_output(
                    [aw, "attach", "--server-socket", root / "owner.sock", "--attach-snapshot"],
                    env=env, cwd=root, timeout=15)
                saved = json.loads(snapshot)["saved"]["session_id"]
                phase("coding_center")
            finally:
                for name in ("release-tool", "release-check"):
                    (repo / name).touch(exist_ok=True)
                provider.reviewed.set()
    # Switching Agents retires the original socket and its answer authority.
    options["session_id"] = saved
    with web_server(root, aw, provider, env, **options) as (_, origin, code):
        with rendered_browser(root, env, chrome, origin, "local", provider.marker) as phase:
            phase("coding_stop", code)
    with web_server(root, aw, provider, env, **options) as (_, origin, code):
        with rendered_browser(root, env, chrome, origin, "local", provider.marker) as phase:
            snapshot = phase("coding_reopen", code)
            assert snapshot["saved"]["session_id"] == saved and snapshot["needs_reconciliation"]
            first, followup, declined, stopped = snapshot["turns"]
            assert first["answer"] == provider.marker and first["outcome"] == "completed"
            assert [r["status"] for r in first["tool_records"] if r["call"]["name"] == "write"] == ["succeeded"]
            assert followup["id"] != first["id"] and followup["prompt"] == REPORT_REQUEST
            assert followup["answer"] == REPORT
            assert declined["outcome"] == "failed" and not declined["tool_records"]
            assert stopped["outcome"] == "cancelled"
            question, = stopped["tool_records"]
            assert question["call"]["name"] == "ask_user" and question["status"] == "interrupted"
            assert path.read_text() == fixed and file_version(path) == version and provider.calls == 12
            phase("coding_inspect")
            assert path.read_text() == fixed and file_version(path) == version and provider.calls == 12
            continued = phase("coding_continue")
            assert continued["saved"]["session_id"] == saved and len(continued["turns"]) == 5
            assert continued["turns"][-1]["outcome"] == "completed"
            assert path.read_text() == fixed and file_version(path) == version and provider.calls == 13
    print("PASS: rendered repair, steer, queue, clarification, reviewed write after reply loss, "
          "retest, Git Review, decline, Stop, pinned report, summary recovery, cold inspection and explicit continuation.")
    if sys.platform == "linux":
        rendered_first_send(root / "standalone", aw, provider, chrome)


def rendered_first_send(root, aw, provider, chrome):
    # Paired agent browsers do not have the standalone owner's file history.
    from test_remote_workspace import rendered_browser

    repo = root / "checkout"
    repo.mkdir(parents=True)
    env = owner_env(root)
    env["AW_GIT"] = shutil.which("git")
    path = repo / "calc.py"
    nested = repo / "nested"
    nested.mkdir()
    leaf = nested / "one.txt"
    leaf.write_text("NestedBase\n")
    # A missing path would reject the whole Graph during footprint preparation.
    (repo / "binary.dat").write_bytes(b"\x00")
    path.write_text("def add(a, b):\n    return 0  # BaseOnly\n")
    linked = root / "linked"

    def git(*args):
        subprocess.run([env["AW_GIT"], *args], cwd=repo, env=env, check=True)

    git("init", "-qb", "main")
    git("add", "--", path.name, "nested/one.txt", "binary.dat")
    git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "base")
    git("worktree", "add", "-q", "--detach", linked)
    (linked / "calc.py").write_text("# OtherCheckout\n")
    leaf.write_text("NestedChange\n")
    path.write_text(provider.proposals[1]["content"])
    git("add", "--", path.name)
    original = file_version(path)
    index = (repo / ".git" / "index").read_bytes()
    options = dict(single_user=True, extra_args=("--web-workspace",))
    plain = root / "plain"
    plain.mkdir()
    (plain / "one.txt").write_text("PlainSource\n")
    for folder, journey in ((plain, "coding_plain"), (nested, "coding_subdir"), (repo, "coding_browse")):
        with BrowserOwner(root, aw, provider, env, workspace=folder, **options) as web:
            with rendered_browser(root, env, chrome, web.origin, "local", provider.marker) as phase:
                phase(journey, str(folder))
            view = web.api("session")
            assert view["saved"] is None and not view["turns"] and provider.calls == 13
    # A standalone web owner retains SQLite even before the first Session.
    database = (root / "state" / "sessions.sqlite3").as_uri() + "?mode=ro"
    with closing(sqlite3.connect(database, uri=True)) as db:
        assert db.execute("SELECT count(*) FROM sessions").fetchone() == (0,)
        assert db.execute("SELECT count(*) FROM agent_state_current").fetchone() == (0,)
        assert db.execute("SELECT count(*) FROM nodes").fetchone() == (0,)
    assert (plain / "one.txt").read_text() == "PlainSource\n"
    options["workspace"] = repo
    assert file_version(path) == original and (repo / ".git" / "index").read_bytes() == index
    options["extra_args"] += ("--web-allow-tools", "--tools-mode", "full", "--tools-allow", "read,write,batch",
                              "--web-approve-write")
    with BrowserOwner(root, aw, provider, env, **options) as web:
        with rendered_browser(root, env, chrome, web.origin, "local", provider.marker) as phase:
            phase("coding_setup", [str(repo), f"http://127.0.0.1:{provider.server_port}/v1"])
            view = web.api("session")
            assert view["saved"] is None and not view["turns"] and provider.calls == 13
            phase("coding_launch")
            fixed = provider.proposals[0]["content"]
            assert path.read_text() == fixed
            phase("coding_files")
            path.write_text(fixed + "# independent editor\n")
            phase("coding_external")
            path.write_text(fixed)
            phase("coding_restored")
            path.write_text(provider.proposals[1]["content"])
            phase("coding_reverted")
            path.rename(repo / "moved.py")
            phase("coding_missing")
            path.write_text("# unrelated replacement\n")
            phase("coding_replacement")
            path.unlink()
            phase("coding_missing")
            phase("coding_moved")
            assert (repo / ".git" / "index").read_bytes() == index
            assert leaf.read_text() == "NestedChange\n"
            assert (linked / "calc.py").read_text() == "# OtherCheckout\n"
        view = web.api("session")
        assert view["saved"] and len(view["turns"]) == 1 and provider.calls == 16
    with closing(sqlite3.connect(database, uri=True)) as db:
        (saved, value), = db.execute("SELECT id, binding_json FROM sessions")
        assert saved == view["saved"]["session_id"]
        binding = json.loads(value)
        assert Path(binding["working_directory"]) == Path(binding["tool_root"]) == repo.resolve()
    # The browser owner has exited. Inspect its recorded write, not the new filesystem state.
    from remote_workspace_native import native_workspace

    with native_workspace(root, aw, env, None, provider, workspace=repo, session_id=view["saved"]["session_id"]) as tui:
        tui.contains("Direct repair completed.")
        tui.action("/activity")
        tui.contains("Enter Open turn")
        os.write(tui.master, b"\x1b[A\r")  # last recorded tool
        tui.contains("Esc Back to Activity")
        tui.redraw(105, 32)
        tui.contains("Wrote calc.py")
        os.write(tui.master, b"\x1b")
        tui.contains("Enter Open turn")
        tui.action(">quit-all")
        tui.wait(lambda: tui.process.poll() is not None, "native exit")
    assert provider.calls == 16 and not path.exists()
    # Same path and exact bytes as the approved write, but no surviving observation.
    path.write_text(fixed)
    replacement = file_version(path)
    with BrowserOwner(root, aw, provider, env, single_user=True, extra_args=("--web-workspace",),
                      workspace=repo, session_id=view["saved"]["session_id"]) as cold:
        resumed = cold.api("session")
        assert resumed["saved"]["session_id"] == view["saved"]["session_id"]
        assert len(resumed["turns"]) == 1 and resumed["turns"][0]["answer"] == "Direct repair completed."
        with rendered_browser(root, env, chrome, cold.origin, "local", provider.marker) as phase:
            phase("coding_cold_files")
    assert file_version(path) == replacement and (repo / ".git" / "index").read_bytes() == index
    assert provider.calls == 16
    print("PASS: local browse, first send, concurrent review, native Activity return and cold file history.")


def file_version(path):
    info = path.stat()
    return info.st_ino, info.st_mtime_ns


def workspace_view(client, scope, **request):
    return client.api("workspace/action", {"op": "view", **scope, "request": request})["result"]


def review_repair(client, path, before, after):
    caps = client.api("workspace")["capabilities"]
    scope = {"source_id": caps["source_id"], "scope_id": caps["view_root"]["id"]}
    inventory = workspace_view(client, scope, op="git_list", mode="changes")
    item, = [item for item in inventory["items"] if item["group"] == "Unstaged" and item["path"] == path]
    review = workspace_view(client, scope, op="git_open", inventory_id=inventory["inventory_id"], item_id=item["id"])
    assert review["basis"] == "index → working tree" and not review["truncated"] and not review["binary"], review
    rows = review["lines"]
    assert [r["text"][1:] for r in rows if r["kind"] in ("context", "removed")] == before.splitlines()
    assert [r["text"][1:] for r in rows if r["kind"] in ("context", "added")] == after.splitlines()
    return scope, review


def exercise(root, aw, provider, native=False, vscode=None, extra=(), chrome=None):
    env = owner_env(root)
    approval_api = composer_api(root, aw, env, native)
    env["AW_GIT"] = shutil.which("git")
    assert env["AW_GIT"], "git is required for workspace Review"
    repo = root / "repo" if chrome else root
    if chrome:
        repo.mkdir()
    path = repo / "calc.py"
    path.write_text("def add(a, b):\n    return a - b\n")
    expected_bytes = path.read_bytes()
    # The disposable index supplies the before image for the stock Git Review.
    for command in (("init", "-q"), ("add", "--", path.name)):
        subprocess.run([env["AW_GIT"], *command], cwd=repo, env=env, check=True)
    provider.marker = "PASS-" + secrets.token_hex(12)
    (repo / "test_add.py").write_text(
        "from calc import add\nassert add(2, 5) == 7, 'expected seven'\n"
        f"print({provider.marker!r})\n")
    fixed = expected_bytes.decode().replace("a - b", "a + b")
    proposals = provider.proposals = [
        {"path": path.name, "content": fixed},
        {"path": path.name, "content": expected_bytes.decode()},
        {"path": path.name, "content": fixed + "# agent note\n"},
    ]
    options = {"tools_allow": "write,bash", "extra_args": ("--web-approve-write", "--web-workspace")}
    if chrome:
        return rendered_repair(root, aw, provider, env, options, chrome, path, fixed)
    if vscode:
        from vscode_host import run_vscode

        with BrowserOwner(root, aw, provider, env, **options) as browser:
            observed = run_vscode(root, env, root, vscode, extra,
                                  settings={"awSelection.executable": str(aw), "awSelection.socket": str(root / "owner.sock")},
                                  test_host="test_approval_host.cjs",
                                  test_env={"AW_IDE_EXECUTABLE": str(aw), "AW_IDE_SOCKET": str(root / "owner.sock"),
                                            "AW_IDE_PROPOSALS": json.dumps(proposals), "AW_IDE_MARKER": provider.marker})
            receipts = []
            for decision in observed["decisions"]:
                lookup = {k: v for k, v in decision["inspect"].items() if k != "op"}
                receipt = approval_api(browser, ENDPOINT, lookup)
                assert receipt["status"] == decision["final"]
                receipts.append((lookup, receipt))
            assert provider.calls == 7 and len(receipts) == 3
        with BrowserOwner(root, aw, provider, env, session_id=observed["session_id"], **options) as restored:
            for lookup, receipt in receipts:
                assert approval_api(restored, ENDPOINT, lookup) == receipt
            assert provider.calls == 7
            assert path.read_text() == fixed + "# concurrent workspace edit\n"
        print("PASS: real IDE approved repair, declined revert and stale conditional write; all original decisions recovered after restart.")
        return

    decisions = []
    with BrowserOwner(root, aw, provider, env, **options) as browser:
        scenarios = [("repair", "Fix the failing addition test.", 2),
                     ("decline", "Revert the fix.", 5),
                     ("stale", "Add a note to the repaired file.", 6)]
        for (scenario, prompt, calls), proposal in zip(scenarios, proposals, strict=True):
            action = "decline" if scenario == "decline" else "approve"
            snap = browser.api("session")
            saved = snap["saved"]
            original = {"request_id": str(uuid4()), "expected_revision": snap["revision"],
                        "session_id": saved["session_id"], "branch_id": saved["branch_id"],
                        "prompt": prompt}
            run = browser.api("prompts", original, status=202)["run_id"]
            tab = BrowserClient(browser.origin)
            tab.cookie = browser.cookie

            def waiting():
                view = tab.api("session")
                pending = view["pending"]
                if pending and pending.get("approval"):
                    return pending
                if not view["busy"] and view["turns"]:
                    raise AssertionError(("Turn settled before approval", view["turns"][-1]))
                return None

            pending = until(waiting, "the proposed write on a reconnected client")
            turn = pending["steer"]["turn_id"]
            key = {"request_id": original["request_id"], **pending["approval"]}
            lookup = {"action": "inspect", **key}
            shown = approval_api(tab, ENDPOINT, lookup)
            assert shown["status"] == "pending" and shown["path"] == path.name, shown
            assert shown["content"] == proposal["content"] and Path(shown["root"]) == root, shown
            assert shown["expected_sha256"] == hashlib.sha256(expected_bytes).hexdigest(), shown
            assert shown["review_base"] == {"status": "matched", "text": expected_bytes.decode()}, shown
            assert provider.calls == calls and path.read_bytes() == expected_bytes
            assert not any(r["call"]["name"] == "write" for r in pending["tool_records"])
            decision = {**key, "action": action, "expected_instance": snap["instance"],
                        "run_id": run, "turn_id": turn}
            approval_api(tab, ENDPOINT, {**decision, "turn_id": turn + 1}, status=409)
            if decisions:
                old = decisions[0][1]["request_sha256"]
                assert old != key["request_sha256"]
                approval_api(tab, ENDPOINT, {**decision, "action": "approve", "request_sha256": old}, status=409)
            assert path.read_bytes() == expected_bytes and approval_api(tab, ENDPOINT, lookup)["status"] == "pending"
            if scenario == "stale":
                expected_bytes += b"# concurrent workspace edit\n"
                path.write_bytes(expected_bytes)
                expected_version = file_version(path)
                assert approval_api(tab, ENDPOINT, lookup)["review_base"] == {"status": "changed"}
                # A second tab can still submit the decision from its earlier matching view.
            approval_api(tab, ENDPOINT, decision, drop_reply=True)

            def settled():
                view = browser.api("session")
                if not view["busy"]:
                    return next((t for t in view["turns"] if t["id"] == turn), None)
                return None

            result = until(settled, "the original Turn outcome")
            records = [(r["call"]["name"], r["status"]) for r in result["tool_records"]]
            if scenario == "repair":
                assert records == [("bash", "failed"), ("write", "succeeded"), ("bash", "succeeded")], records
                assert result["outcome"] == "completed" and result["answer"] == provider.marker, result
                scope, review = review_repair(browser, path.name, expected_bytes.decode(), proposal["content"])
                expected_bytes = proposal["content"].encode()
                expected_version = file_version(path)
            elif scenario == "decline":
                assert records == [] and result["outcome"] == "failed", result
            else:
                assert records == [("write", "failed")] and result["answer"] == "The file changed.", result
            assert path.read_bytes() == expected_bytes
            assert file_version(path) == expected_version
            final = approval_api(browser, ENDPOINT, lookup)["status"]
            assert final == ("consumed" if action == "approve" else "declined"), final
            assert approval_api(browser, ENDPOINT, decision)["status"] == final
            opposite = "approve" if action == "decline" else "decline"
            approval_api(browser, ENDPOINT, {**decision, "action": opposite}, status=409)
            decisions.append((original, lookup, final, run))

        assert workspace_view(tab, scope, op="review", review_id=review["id"]) == review

    assert provider.calls == 7
    with BrowserOwner(root, aw, provider, env, session_id=saved["session_id"], **options) as restored:
        for original, lookup, final, run in decisions:
            assert approval_api(restored, ENDPOINT, lookup)["status"] == final
            assert restored.api("prompts", original, status=202)["run_id"] == run
        assert provider.calls == 7 and path.read_bytes() == expected_bytes
        assert file_version(path) == expected_version
    print("PASS: reviewed repair passed its test; decline and stale conditional write preserved the file. "
          "Original Git Review recovered after concurrent edit, all three decisions recovered after restart. "
          "Seven provider requests.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--native", action="store_true", help="Exercise the native approval command")
    parser.add_argument("--vscode", type=Path, help="Optional real desktop workflow")
    parser.add_argument("--vscode-arg", action="append", default=[])
    parser.add_argument("--chrome", type=Path, help="Run the combined daily coding loop in Chrome/Xvfb")
    args = parser.parse_args()
    if args.chrome and (args.native or args.vscode):
        parser.error("choose either Chrome or native/VS Code")
    aw = args.aw.resolve()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), CodingProvider if args.chrome else WriteProvider) as provider:
        provider.calls = 0
        worker = threading.Thread(target=provider.serve_forever, daemon=True)
        worker.start()
        try:
            exercise(Path(tmp), aw, provider, args.native or bool(args.vscode),
                     args.vscode.resolve() if args.vscode else None, args.vscode_arg, args.chrome)
        finally:
            provider.shutdown()
            worker.join()


if __name__ == "__main__":
    main()
