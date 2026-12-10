"""Operator-side publication of an already reviewed, separately published Git head.

No Agent tool, branch push, credential discovery, or automatic POST retry.
The application's private intent is written before dispatch. GitHub remains
the authority for whether the original draft exists.
"""
import argparse
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import ssl
import stat
import subprocess
import sys
from urllib.parse import quote, urlencode, urlsplit
from uuid import UUID

MAX_JSON = 2 * 1024 * 1024


class Refused(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise Refused(message)


def safe_reason(error):
    # Never echo HTTP bodies, headers, or credential-bearing exception data.
    return str(error)[:200] if isinstance(error, Refused) else type(error).__name__


def canonical(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=True, separators=(",", ":"), allow_nan=False).encode()


def digest(value):
    return hashlib.sha256(canonical(value)).hexdigest()


def private_parent(path):
    path = Path(path)
    require(path.is_absolute() and path.parent.resolve(strict=True) == path.parent,
            "use a canonical absolute path in a private operator directory")
    info = path.parent.stat()
    require(info.st_uid == os.getuid() and info.st_mode & 0o077 == 0 and stat.S_ISDIR(info.st_mode),
            "operator directory must be private")
    return path


def read_private(path):
    path = private_parent(path)
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW), "rb") as file:
        info = os.fstat(file.fileno())
        require(stat.S_ISREG(info.st_mode) and info.st_uid == os.getuid() and info.st_mode & 0o077 == 0,
                "operator record must be a private regular file")
        data = file.read(MAX_JSON + 1)
    require(len(data) <= MAX_JSON, "operator record exceeds limit")
    return json.loads(data)


def claim(path, value):
    """One immutable decision. A partial file after a crash also refuses replay."""
    path = private_parent(path)
    data = canonical(value)
    require(len(data) <= MAX_JSON, "operator intent exceeds limit")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600), "wb") as file:
        file.write(data)
        file.flush()
        os.fsync(file.fileno())
    fd = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def validate_plan(plan):
    require(isinstance(plan, dict) and set(plan) == {
        "version", "key", "owner", "repo", "repo_id", "base_ref", "base_sha",
        "head_sha", "title", "body", "turn_id", "review_id",
    } and plan["version"] == 1, "invalid publication plan")
    require(isinstance(plan["key"], str) and str(UUID(plan["key"])) == plan["key"],
            "use a canonical publication UUID")
    for name in ("owner", "repo"):
        require(isinstance(plan[name], str) and re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}", plan[name]),
                "invalid repository coordinate")
    require(type(plan["repo_id"]) is int and plan["repo_id"] > 0, "exact repository ID required")
    # Initial profile: same-repository draft with an ordinary named base.
    require(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,99}", plan["base_ref"]),
            "unsupported base branch name")
    for name in ("base_sha", "head_sha"):
        require(re.fullmatch(r"[0-9a-f]{40}", plan[name]), "exact full GitHub commit SHA required")
    require(plan["base_sha"] != plan["head_sha"], "draft requires a different head")
    require(type(plan["turn_id"]) is int and plan["turn_id"] > 0 and
            re.fullmatch(r"[0-9a-f]{64}", plan["review_id"]), "original Turn and selected Git Review required")
    require(isinstance(plan["title"], str) and 0 < len(plan["title"].encode()) <= 256 and
            "\n" not in plan["title"] and "\r" not in plan["title"], "invalid draft title")
    require(isinstance(plan["body"], str) and len(plan["body"].encode()) <= 16384 and
            "<!-- aw-draft:" not in plan["body"] and "\r" not in plan["body"], "invalid draft body")
    return plan


def task_witness(aw, socket, task, plan):
    """Recover the original completed Input; never submit a prompt."""
    require(task["base"] == plan["base_sha"], "publication base differs from original task")
    require(Path(aw).is_absolute() and Path(socket).is_absolute(), "absolute owner paths required")
    env = os.environ.copy()
    env.pop("AW_DRAFT_PR_TOKEN", None)

    def call(flag, value=None):
        result = subprocess.run([aw, "attach", "--server-socket", socket, flag],
                                input=canonical(value) if value is not None else b"",
                                capture_output=True, env=env, timeout=20)
        require(result.returncode == 0, "original owner inspection unavailable")
        return json.loads(result.stdout)

    view = call("--attach-snapshot")
    original = task["request"]["input"]
    saved = view.get("saved") or {}
    require(not view.get("busy") and not view.get("pending") and not view["needs_reconciliation"] and
            saved.get("session_id") == original["session_id"] and saved.get("branch_id") == original["branch_id"],
            "select the original idle Session and branch")

    def inspect(command):
        return call("--attach-command", {"expected_instance": view["instance"], "command": command})

    origin = inspect({"op": "control_origin"})["origin"]
    require(origin == task["origin"], "publication owner differs from original Agent")
    result = inspect({"op": "prompt_status", "original": original})
    receipt, turn = result.get("receipt") or {}, result.get("turn") or {}
    require(result.get("found") is True and result.get("durable") is True and
            receipt.get("state") == "settled" and receipt.get("session_id") == original["session_id"] and
            receipt.get("branch_id") == original["branch_id"] and receipt.get("turn_id") == plan["turn_id"] and
            turn.get("id") == plan["turn_id"] and turn.get("outcome") == "completed" and
            turn.get("needs_reconciliation") is False,
            "original completed Turn is unavailable or requires reconciliation")
    # Bind the original durable result, not the current owner instance or run number.
    return {"origin": origin, "request_id": original["request_id"],
            "turn_ref": origin + "/t:" + str(plan["turn_id"]),
            "input_sha256": digest(original), "turn_sha256": digest(turn),
            "worker_sha256": digest(task)}


class Repository:
    """Bounded GitHub REST adapter. Credentials remain in this process."""

    def __init__(self, plan, fixture_api=None):
        self.plan = plan
        self.path = "/repos/" + quote(plan["owner"], safe="") + "/" + quote(plan["repo"], safe="")
        self.token = os.environ.get("AW_DRAFT_PR_TOKEN")
        self.fixture = None
        if fixture_api:
            parsed = urlsplit(fixture_api)
            require(parsed.scheme == "http" and parsed.hostname == "127.0.0.1" and parsed.port and
                    parsed.netloc == f"127.0.0.1:{parsed.port}" and not parsed.path and
                    not parsed.query and not parsed.fragment and not self.token,
                    "fixture API must be explicit loopback without real credentials")
            self.fixture = parsed.port
        else:
            require(self.token and re.fullmatch(r"[A-Za-z0-9_.-]+", self.token),
                    "explicit valid AW_DRAFT_PR_TOKEN required for GitHub")
        self.endpoint = fixture_api or "https://api.github.com"

    def request(self, method, suffix, data=None):
        if self.fixture:
            connection = http.client.HTTPConnection("127.0.0.1", self.fixture, timeout=10)
        else:
            connection = http.client.HTTPSConnection("api.github.com", timeout=10,
                                                     context=ssl.create_default_context())
        headers = {"Accept": "application/vnd.github+json", "User-Agent": "aw-draft-example",
                   "X-GitHub-Api-Version": "2022-11-28"}
        if self.token:
            headers["Authorization"] = "Bearer " + self.token
        if data is not None:
            headers["Content-Type"] = "application/json"
        try:
            connection.request(method, self.path + suffix, canonical(data) if data is not None else None, headers)
            response = connection.getresponse()
            require(response.status == (201 if method == "POST" else 200),
                    f"repository service returned HTTP {response.status}")
            content = response.read(MAX_JSON + 1)
            require(len(content) <= MAX_JSON, "repository response exceeds limit")
            # No redirect, cross-origin pagination, or ambiguous truncated search.
            require('rel="next"' not in (response.getheader("Link") or ""), "publication lookup has further pages")
            return json.loads(content)
        finally:
            connection.close()

    @property
    def head_ref(self):
        return "aw/" + self.plan["key"]

    def check_identity(self):
        repo = self.request("GET", "")
        require(repo.get("id") == self.plan["repo_id"] and
                repo.get("full_name") == self.plan["owner"] + "/" + self.plan["repo"],
                "repository identity differs from approval")

    def check_refs(self):
        self.check_identity()
        for ref, sha in ((self.plan["base_ref"], self.plan["base_sha"]),
                         (self.head_ref, self.plan["head_sha"])):
            result = self.request("GET", "/git/ref/heads/" + quote(ref, safe="/"))
            obj = result.get("object") or {}
            require(result.get("ref") == "refs/heads/" + ref and obj.get("sha") == sha and
                    obj.get("type") == "commit", "remote ref differs from approved commit")
        # First profile: the selected head descends from the approved base.
        comparison = self.request("GET", "/compare/" + self.plan["base_sha"] + "..." + self.plan["head_sha"])
        require(comparison.get("status") == "ahead" and
                (comparison.get("merge_base_commit") or {}).get("sha") == self.plan["base_sha"],
                "approved base is not the original head's ancestor")

    def body(self, approval):
        return self.plan["body"] + "\n\n<!-- aw-draft:" + self.plan["key"] + ":" + approval + " -->"

    def find(self):
        query = urlencode({"state": "all", "head": self.plan["owner"] + ":" + self.head_ref,
                           "per_page": 100})
        rows = self.request("GET", "/pulls?" + query)
        require(isinstance(rows, list) and len(rows) < 100, "publication lookup is incomplete")
        return rows

    def exact_receipt(self, row, approval):
        p = self.plan
        head, base = row.get("head") or {}, row.get("base") or {}
        require((head.get("repo") or {}).get("id") == p["repo_id"] and
                (base.get("repo") or {}).get("id") == p["repo_id"] and
                head.get("ref") == self.head_ref and head.get("sha") == p["head_sha"] and
                base.get("ref") == p["base_ref"] and base.get("sha") == p["base_sha"] and
                row.get("title") == p["title"] and row.get("body") == self.body(approval) and
                row.get("draft") is True and type(row.get("id")) is int and row["id"] > 0 and
                type(row.get("number")) is int and row["number"] > 0,
                "observed PR differs from the exact original draft")
        return {"status": "published", "key": p["key"], "repo_id": p["repo_id"],
                "pr_id": row["id"], "number": row["number"], "base_sha": p["base_sha"],
                "head_sha": p["head_sha"], "head_ref": self.head_ref,
                "url": f"https://github.com/{p['owner']}/{p['repo']}/pull/{row['number']}"}


def prepare(args, repository):
    plan = repository.plan
    witness = task_witness(args.aw, args.socket, read_private(args.task), plan)
    repository.check_refs()
    require(not repository.find(), "original head already has a PR; inspect instead of publishing")
    return {"plan": plan, "endpoint": repository.endpoint, "head_ref": repository.head_ref,
            "task": witness}


def recover(repository, intent):
    repository.check_identity()
    rows = repository.find()
    require(len(rows) == 1, "original publication absent or ambiguous; do not retry")
    return repository.exact_receipt(rows[0], intent["approval_sha256"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("review", "publish", "decline", "recover"))
    parser.add_argument("--state", type=Path, required=True, help="unique private intent path; never delete to retry")
    parser.add_argument("--plan", type=Path)
    parser.add_argument("--task", type=Path)
    parser.add_argument("--aw", type=Path)
    parser.add_argument("--socket", type=Path)
    parser.add_argument("--approval-sha256")
    parser.add_argument("--fixture-api", help=argparse.SUPPRESS)
    args = parser.parse_args()
    try:
        state = private_parent(args.state)
        if args.action == "recover":
            intent = read_private(state)
            approved = intent["approved"]
            plan = validate_plan(approved["plan"])
            require(state.name == plan["key"] + ".json" and
                    approved["head_ref"] == "aw/" + plan["key"] and
                    intent["approval_sha256"] == digest(approved) and
                    intent["decision"] in ("publish", "declined"), "original publication intent differs")
            if intent["decision"] == "declined":
                # A local refusal needs no repository credentials to inspect.
                result = {"status": "declined", "key": plan["key"]}
            else:
                repository = Repository(plan, args.fixture_api)
                require(approved["endpoint"] == repository.endpoint, "original repository endpoint differs")
                try:
                    result = recover(repository, intent)
                except (OSError, ValueError, KeyError, TypeError, AttributeError, http.client.HTTPException) as error:
                    result = {"status": "unknown", "key": plan["key"], "reason": safe_reason(error)}
        else:
            require(not os.path.lexists(state), "original intent exists; recover it, do not republish")
            require(all((args.plan, args.task, args.aw, args.socket)), "plan, task and original owner required")
            repository = Repository(validate_plan(read_private(args.plan)), args.fixture_api)
            require(state.name == repository.plan["key"] + ".json", "intent path must use the original key")
            approved = prepare(args, repository)
            approval = digest(approved)
            if args.action == "review":
                result = {"approved": approved, "approval_sha256": approval}
            else:
                require(args.approval_sha256 == approval, "review digest changed; no publication started")
                decision = "declined" if args.action == "decline" else "publish"
                intent = {"approved": approved, "approval_sha256": approval, "decision": decision}
                claim(state, intent)
                if decision == "declined":
                    result = {"status": "declined", "key": repository.plan["key"]}
                else:
                    try:
                        repository.check_refs()
                        require(not repository.find(), "original head acquired another PR")
                        row = repository.request("POST", "/pulls", {"title": repository.plan["title"],
                            "head": repository.head_ref, "base": repository.plan["base_ref"],
                            "body": repository.body(approval), "draft": True})
                        result = repository.exact_receipt(row, approval)
                    except (OSError, ValueError, KeyError, TypeError, AttributeError, http.client.HTTPException) as error:
                        result = {"status": "unknown", "key": repository.plan["key"], "reason": safe_reason(error)}
        print(json.dumps(result, indent=2))
        return 0 if result.get("status") != "unknown" else 2
    except (OSError, ValueError, KeyError, TypeError, AttributeError, http.client.HTTPException, subprocess.SubprocessError) as error:
        print("Draft publication refused: " + safe_reason(error), file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
