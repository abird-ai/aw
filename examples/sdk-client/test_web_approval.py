"""Review a real test repair, a declined revert, and a write racing a local editor."""
import argparse
import hashlib
import json
from http.server import HTTPServer
from pathlib import Path
import secrets
import shutil
import subprocess
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import Provider, owner_env
from test_web_steer import BrowserClient, BrowserOwner, composer_api, until


ENDPOINT = "prompts/approval"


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
            assert number == 7 and "precondition mismatch" in request["messages"][-1]["content"]
            self.completion(answer="The file changed.")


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


def exercise(root, aw, provider, native=False, vscode=None, extra=()):
    env = owner_env(root)
    approval_api = composer_api(root, aw, env, native)
    env["AW_GIT"] = shutil.which("git")
    assert env["AW_GIT"], "git is required for workspace Review"
    path = root / "calc.py"
    path.write_text("def add(a, b):\n    return a - b\n")
    expected_bytes = path.read_bytes()
    # The disposable index supplies the before image for the stock Git Review.
    for command in (("init", "-q"), ("add", "--", path.name)):
        subprocess.run([env["AW_GIT"], *command], cwd=root, env=env, check=True)
    provider.marker = "PASS-" + secrets.token_hex(12)
    (root / "test_add.py").write_text(
        "from calc import add\nassert add(2, 5) == 7, 'expected seven'\n"
        f"print({provider.marker!r})\n")
    fixed = expected_bytes.decode().replace("a - b", "a + b")
    proposals = provider.proposals = [
        {"path": path.name, "content": fixed,
         "expected_sha256": hashlib.sha256(expected_bytes).hexdigest()},
        {"path": path.name, "content": expected_bytes.decode()},
        {"path": path.name, "content": fixed + "# agent note\n",
         "expected_sha256": hashlib.sha256(fixed.encode()).hexdigest()},
    ]
    options = {"tools_allow": "write,bash", "extra_args": ("--web-approve-write", "--web-workspace")}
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
            assert shown.get("expected_sha256") == proposal.get("expected_sha256"), shown
            status = "matched" if "expected_sha256" in proposal else "observed"
            assert shown["review_base"] == {"status": status, "text": expected_bytes.decode()}, shown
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
    args = parser.parse_args()
    aw = args.aw.resolve()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), WriteProvider) as provider:
        provider.calls = 0
        worker = threading.Thread(target=provider.serve_forever, daemon=True)
        worker.start()
        try:
            exercise(Path(tmp), aw, provider, args.native or bool(args.vscode),
                     args.vscode.resolve() if args.vscode else None, args.vscode_arg)
        finally:
            provider.shutdown()
            worker.join()


if __name__ == "__main__":
    main()
