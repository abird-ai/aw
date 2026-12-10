"""Exercise the actual draft publisher after the existing isolated repair.

Git setup and the prepublished candidate head belong to this disposable
operator fixture. The HTTP service models repository facts and commits a PR
before dropping the response; it is not live GitHub qualification.
"""
import argparse
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
from urllib.parse import parse_qs, unquote, urlsplit
from uuid import uuid4

from test_hosted_task import HostedProvider, exercise

REPO = "/repos/fixture/project"
REPO_ID = 4281
PUBLISHER = Path(__file__).with_name("publish_draft.py").resolve()


class RepositoryService(BaseHTTPRequestHandler):
    def reply(self, value, status=200):
        data = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass

    def commit(self, ref):
        return self.server.git("rev-parse", "--verify", "refs/heads/" + ref)

    def do_GET(self):
        parsed = urlsplit(self.path)
        assert self.headers.get("Authorization") is None
        if parsed.path == REPO:
            self.reply({"id": REPO_ID, "full_name": "fixture/project"})
        elif parsed.path.startswith(REPO + "/git/ref/heads/"):
            ref = unquote(parsed.path.split("/git/ref/heads/", 1)[1])
            self.reply({"ref": "refs/heads/" + ref, "object": {"sha": self.commit(ref), "type": "commit"}})
        elif parsed.path.startswith(REPO + "/compare/"):
            base, head = parsed.path.split("/compare/")[1].split("...")
            common = self.server.git("merge-base", base, head)
            self.reply({"status": "ahead" if base == common and base != head else "diverged",
                        "merge_base_commit": {"sha": common}})
        elif parsed.path == REPO + "/pulls":
            query = parse_qs(parsed.query)
            assert query["state"] == ["all"]
            owner, ref = query["head"][0].split(":", 1)
            assert owner == "fixture"
            self.reply([row for row in self.server.rows if row["head"]["ref"] == ref])
        else:
            self.reply({}, 404)

    def do_POST(self):
        assert self.path == REPO + "/pulls" and self.headers.get("Authorization") is None
        data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert data["draft"] is True and data["base"] == "main"
        self.server.posts += 1
        if self.server.apply:
            assert all(row["head"]["ref"] != data["head"] for row in self.server.rows)
            row = {
                "id": 7300 + self.server.posts, "number": self.server.posts, "draft": True,
                "title": data["title"], "body": data["body"], "state": "open",
                "head": {"ref": data["head"], "sha": self.commit(data["head"]), "repo": {"id": REPO_ID}},
                "base": {"ref": data["base"], "sha": self.commit(data["base"]), "repo": {"id": REPO_ID}},
            }
            self.server.rows.append(row)
            if not self.server.drop_reply:
                self.reply(row, 201)
                return
        # A real response loss, including the absent-result variant.
        self.connection.shutdown(socket.SHUT_RDWR)
        self.close_connection = True


def publish(root, aw, env, git, task, result, review):
    checkout = Path(task["root"])
    remote, candidate = root / "remote.git", root / "candidate"

    def run(path, *args):
        return subprocess.check_output([git, *args], cwd=path, env=env).decode().strip()

    # Explicit disposable repository setup; never let the model stage, sign,
    # push, choose a destination, or publish.
    run(root, "clone", "--bare", "--no-local", str(root / "origin"), str(remote))
    run(remote, "update-ref", "refs/heads/main", task["base"])
    run(root, "clone", "--no-local", "--no-hardlinks", str(remote), str(candidate))
    run(candidate, "checkout", "--detach", task["base"])
    run(candidate, "config", "user.name", "Fixture")
    run(candidate, "config", "user.email", "fixture@example.invalid")
    (candidate / "src/calc.sh").write_bytes((checkout / "src/calc.sh").read_bytes())
    run(candidate, "add", "--", "src/calc.sh")
    run(candidate, "commit", "--no-gpg-sign", "-qm", "Reviewed fixture repair")
    head = run(candidate, "rev-parse", "HEAD")
    assert run(candidate, "diff", "--name-only", task["base"], head) == "src/calc.sh"
    diff = ("diff", "--binary", "--full-index", "--no-ext-diff", "--no-textconv", "--no-renames")
    assert run(candidate, *diff, task["base"], head, "--") == run(checkout, *diff, task["base"], "--")
    authority = root / "publication"
    authority.mkdir(mode=0o700)

    with HTTPServer(("127.0.0.1", 0), RepositoryService) as service:
        service.git = lambda *args: run(remote, *args)
        service.rows = []
        service.posts = 0
        service.apply = True
        service.drop_reply = True
        thread = threading.Thread(target=service.serve_forever, daemon=True)
        thread.start()
        try:
            endpoint = f"http://127.0.0.1:{service.server_port}"
            cli = [sys.executable, PUBLISHER]
            # Keep the fixture independent of any real caller credential.
            publisher_env = {**env, "PYTHONDONTWRITEBYTECODE": "1"}
            publisher_env.pop("AW_DRAFT_PR_TOKEN", None)

            def proposal():
                key = str(uuid4())
                plan = {
                    "version": 1, "key": key, "owner": "fixture", "repo": "project", "repo_id": REPO_ID,
                    "base_ref": "main", "base_sha": task["base"], "head_sha": head,
                    "turn_id": result["turn"]["id"], "review_id": review["id"],
                    "title": "Reviewed repository repair", "body": "Original check failed; repaired and retested.",
                }
                # Already approved and published to the local fixture bare
                # repository by the independent setup actor.
                run(candidate, "push", str(remote), head + ":refs/heads/aw/" + key)
                path = authority / (key + ".plan.json")
                path.touch(mode=0o600)
                path.write_text(json.dumps(plan))
                state = authority / (key + ".json")
                return plan, path, state

            def invoke(action, item, approval=None, status=0, task_file=None):
                _, path, state = item
                args = [*cli, action, "--state", state, "--fixture-api", endpoint]
                if action != "recover":
                    args += ["--plan", path, "--task", task_file or root / "original.json",
                             "--aw", aw, "--socket", root / "owner.sock"]
                if approval is not None:
                    args += ["--approval-sha256", approval]
                proc = subprocess.run(args, cwd=root, env=publisher_env, capture_output=True, timeout=40)
                assert proc.returncode == status, (action, proc.stderr.decode(errors="replace"), proc.stdout.decode(errors="replace"))
                return json.loads(proc.stdout) if status in (0, 2) else proc.stderr.decode()

            declined = proposal()
            reviewed = invoke("review", declined)
            assert reviewed["approved"]["task"]["turn_ref"] == task["origin"] + "/t:" + str(result["turn"]["id"])
            assert "digest changed" in invoke("publish", declined, "0" * 64, status=1)
            assert not declined[2].exists() and service.posts == 0
            approval = reviewed["approval_sha256"]
            assert invoke("decline", declined, approval)["status"] == "declined"
            # Local decline lookup requires neither the owner nor a repository endpoint/token.
            local = subprocess.check_output([*cli, "recover", "--state", declined[2]],
                                            cwd=root, env=publisher_env)
            assert json.loads(local)["status"] == "declined"
            assert "recover" in invoke("publish", declined, approval, status=1)
            assert service.posts == 0

            selected = proposal()
            reviewed = invoke("review", selected)
            approval = reviewed["approval_sha256"]
            ref = "refs/heads/aw/" + selected[0]["key"]
            run(remote, "update-ref", ref, task["base"], head)
            assert "approved commit" in invoke("publish", selected, approval, status=1)
            assert not selected[2].exists() and service.posts == 0
            run(remote, "update-ref", ref, head, task["base"])

            # A changed original prompt cannot authorize publication.
            altered = authority / "altered.json"
            altered.touch(mode=0o600)
            changed = json.loads(json.dumps(task))
            changed["request"]["input"]["prompt"] += " changed"
            altered.write_text(json.dumps(changed))
            invoke("publish", selected, approval, status=1, task_file=altered)
            assert service.posts == 0 and not selected[2].exists()

            assert invoke("publish", selected, approval, status=2)["status"] == "unknown"
            assert service.posts == len(service.rows) == 1
            # Fresh executable, original durable intent, no owner consultation.
            receipt = invoke("recover", selected)
            assert receipt["status"] == "published" and receipt["pr_id"] == service.rows[0]["id"]
            assert receipt["head_sha"] == head and receipt["base_sha"] == task["base"]
            assert invoke("recover", selected) == receipt
            assert "recover" in invoke("publish", selected, approval, status=1)
            assert service.posts == 1

            # Refuse a result that no longer describes the exact original head.
            service.rows[0]["head"]["sha"] = task["base"]
            assert invoke("recover", selected, status=2)["status"] == "unknown"
            service.rows[0]["head"]["sha"] = head
            assert invoke("recover", selected) == receipt

            # No observed PR after a failed delivery is not permission to replay.
            absent = proposal()
            approval = invoke("review", absent)["approval_sha256"]
            service.apply = False
            assert invoke("publish", absent, approval, status=2)["status"] == "unknown"
            assert invoke("recover", absent, status=2)["status"] == "unknown"
            assert "recover" in invoke("publish", absent, approval, status=1)
            assert service.posts == 2 and len(service.rows) == 1

            # A normal 201 is checked by the same exact-result projector.
            direct = proposal()
            approval = invoke("review", direct)["approval_sha256"]
            service.apply = True
            service.drop_reply = False
            receipt = invoke("publish", direct, approval)
            assert receipt["status"] == "published"
            assert invoke("recover", direct) == receipt
            assert service.posts == 3 and len(service.rows) == 2
        finally:
            service.shutdown()
            thread.join()
    print("PASS: reviewed committed repair, explicit draft decision, stale/refusal paths, one created PR after lost response, exact cold lookup, absent outcome not replayed, normal 201.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-draft-") as directory, HTTPServer(("127.0.0.1", 0), HostedProvider) as server:
        server.calls = 0
        server.release = threading.Event()
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(directory).resolve(), args.aw.resolve(), server, False, publish=publish)
            assert server.calls == 4
        finally:
            server.release.set()
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
