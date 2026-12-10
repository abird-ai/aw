"""Run one pinned, isolated repository task using the stock private owner.

The repository and runtime are operator-provisioned. No remote service,
credential, PR publication or hosted dispatcher is created. Set the same
AW_TEST_BWRAP, AW_TEST_BASH and AW_TEST_RUNTIME_DIRS as test_sandbox_bash.py.
--admission-only tests bootstrap without launching Bubblewrap.
"""
import argparse
import hashlib
from http.server import HTTPServer
import json
import os
from pathlib import Path
import secrets
import shutil
import signal
import subprocess
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import Provider, owner_env
from test_web_approval import review_repair, workspace_view
from test_web_steer import BrowserOwner, until
from test_sandbox_bash import live_descendant
from publish_draft import Refused, task_witness

PROMPT = "Repair the failing repository check and run it again."
# Native Bash owns the existing Job controls; no other effect tools.
TOOLS = {"bash", "jobs_ack", "jobs_cancel", "jobs_get", "jobs_list", "jobs_read", "jobs_send"}
BEFORE = "add() { printf '%s\\n' \"$(( $1 - $2 ))\"; }\n"
AFTER = BEFORE.replace(" - ", " + ")


class HostedProvider(Provider):
    def respond(self, request, number):
        assert self.offered == TOOLS, self.offered
        if number == 1 or number == 3 and not self.server.owner_loss:
            self.completion(tool=("bash", {"command": "source ./check.sh"}))
        elif number == 2:
            assert "expected seven" in request["messages"][-1]["content"]
            assert self.server.release.wait(25), "original consumer did not detach"
            if self.server.owner_loss:
                self.completion(tool=("bash", {"command": self.server.repair_command,
                                               "background": True, "timeout_secs": 120}))
            else:
                self.completion(tool=("bash", {"command": "printf '%s' " + self.server.repair + " >src/calc.sh"}))
        elif self.server.owner_loss and number == 3:
            output = request["messages"][-1]["content"]
            job = output.split()[0]
            assert job.startswith("j:") and "no-rerun" in output, output
            self.server.job = job
            assert self.server.repair_observed.wait(25), "repair not observed"
            self.completion(tool=("jobs_get", {"ref": job, "tail": 256}))
        elif self.server.owner_loss:
            assert number == 4
            output = request["messages"][-1]["content"]
            assert output.startswith(self.server.job + " bash running "), output
            assert self.server.marker in output, output
            _, provenance = output.split(" provenance=", 1)
            self.server.provenance, _ = json.JSONDecoder().raw_decode(provenance)
            self.server.running_receipt = output
            self.server.ready.set()
            assert self.server.finish.wait(30), "owner loss not observed"
            # Do not send another model answer: this provider attempt lost its owner.
        else:
            assert number == 4 and self.server.marker in request["messages"][-1]["content"]
            self.completion(answer=self.server.marker)


def command(args, cwd, env, data=None, *, ok=True, timeout=30):
    result = subprocess.run(args, cwd=cwd, env=env, input=data, capture_output=True, timeout=timeout)
    assert (result.returncode == 0) == ok, result.stderr.decode(errors="replace")[-2000:]
    return result.stdout if ok else result.stderr.decode(errors="replace")


def exercise(root, aw, provider, admission_only, publish=None, owner_loss=False):
    import shlex

    env = owner_env(root)
    git = Path(shutil.which("git")).resolve()
    env["AW_GIT"] = str(git)
    env["GIT_CONFIG_NOSYSTEM"] = "1"
    env["GIT_CONFIG_GLOBAL"] = "/dev/null"
    origin, checkout = root / "origin", root / "checkout"
    origin.mkdir(mode=0o700)
    marker = provider.marker = "PASS-" + secrets.token_hex(12)
    provider.repair = shlex.quote(AFTER)
    provider.owner_loss = owner_loss
    if owner_loss:
        provider.repair_observed = threading.Event()
        provider.ready = threading.Event()
        provider.finish = threading.Event()
        # One visible effect before an uncompleted command; no passing retest.
        child = ("set -eu; trap '' HUP TERM; exec 3<>build/block; "
                 "printf '%s' " + provider.repair + " >src/calc.sh; "
                 "printf '%s\\n' " + shlex.quote(marker) + "; "
                 "printf '%s\\n' " + shlex.quote(marker) + " >>build/repair-started; "
                 "IFS= read -r -u 3")
        provider.repair_command = (
            '(exec -a ' + shlex.quote("aw-sandbox-child-" + marker) +
            ' "$BASH" -c ' + shlex.quote(child) + ') & wait "$!"')
    private = root / "private"
    private.write_text("outside original worker scope")
    (origin / "src").mkdir()
    (origin / "build").mkdir()
    (origin / "build/.keep").touch()
    (origin / "src/calc.sh").write_text(BEFORE)
    (origin / ".gitignore").write_text("ignored\n")
    (origin / "check.sh").write_text(
        "set -eu\n"
        "[[ $PWD == /workspace ]]\n"
        f"[[ ! -e {shlex.quote(str(private))} ]]\n"
        "if (printf changed >check.sh) 2>/dev/null; then exit 2; fi\n"
        "if (printf changed >.git/HEAD) 2>/dev/null; then exit 3; fi\n"
        # Linux sandbox has no external network or host loopback access.
        f"if ( : >/dev/tcp/127.0.0.1/{provider.server_port}) 2>/dev/null; then exit 4; fi\n"
        "printf run >>build/checks\n"
        "source ./src/calc.sh\n"
        "[[ $(add 2 5) == 7 ]] || { printf 'expected seven\\n'; exit 1; }\n"
        f"printf '%s\\n' {shlex.quote(marker)}\n")
    def repo(path, *args):
        return command([git, *args], path, env).decode().strip()
    repo(origin, "init", "-q")
    repo(origin, "config", "user.name", "Fixture")
    repo(origin, "config", "user.email", "fixture@example.invalid")
    repo(origin, "add", ".")
    repo(origin, "commit", "--no-gpg-sign", "-qm", "pinned repository fixture")
    base = repo(origin, "rev-parse", "HEAD")
    repo(root, "clone", "--no-local", "--no-hardlinks", "--no-checkout", str(origin), str(checkout))
    checkout.chmod(0o700)
    repo(checkout, "checkout", "--detach", base)
    assert repo(checkout, "rev-parse", "HEAD") == base
    profile = root / "sandbox.json"
    runtime = [Path(p) for p in os.environ["AW_TEST_RUNTIME_DIRS"].split(os.pathsep)]
    selection = {
        "launcher": str(Path(os.environ["AW_TEST_BWRAP"]).resolve(strict=True)),
        "bash": os.environ["AW_TEST_BASH"],
        "runtime": [{"source": str(p.resolve(strict=True)), "destination": str(p)} for p in runtime],
        "writable": ["src", "build"], "initial_git_base": base,
    }
    profile.touch(mode=0o600)
    def configure(value):
        profile.write_text(json.dumps(value))
    configure(selection)
    options = ("--tools-bash-sandbox", profile, "--web-workspace")
    args = [aw, "--state-dir", root / "refused-state", "--workspace-directory", checkout,
            "--tools-root", checkout, "--tools-mode", "full", "--tools-allow", "bash",
            "--tools-bash-sandbox", profile, "--provider-profile", "llama",
            "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1",
            "--model-id", "fixture", "--output-print", PROMPT]

    configure({**selection, "initial_git_base": "0" * len(base)})
    assert "approved base" in command(args, checkout, env, ok=False)
    configure({**selection, "writable": ["."]})
    assert "read-only Git metadata" in command(args, checkout, env, ok=False)
    configure(selection)
    (checkout / "ignored").write_text("foreign")
    assert "Git" in command(args, checkout, env, ok=False)
    (checkout / "ignored").unlink()
    assert provider.calls == 0
    workers = []
    with BrowserOwner(root, aw, provider, env, workspace=checkout, extra_args=options,
                      on_start=workers.append if owner_loss else None) as web:
        view = web.api("session")
        assert not view["busy"]
        assert set(view["tools"]) == TOOLS, view["tools"]
        if admission_only:
            assert provider.calls == 0
            print("PASS: pinned worker admission; wrong base, foreign ignored file and writable Git metadata refused before dispatch.")
            return
        attach = [aw, "attach", "--server-socket", root / "owner.sock"]
        def call(*args, data=None):
            return command([*attach, *args], root, env, data)
        view = json.loads(call("--attach-snapshot"))
        agent = call("--attach-control-origin").decode().strip()
        assert set(view["tools"]) == TOOLS, view["tools"]
        saved = view["saved"]
        original = {"expected_instance": view["instance"], "input": {
            "request_id": str(uuid4()), "expected_revision": view["revision"], "prompt": PROMPT,
            "account_id": view["identity"]["account_id"], "model": view["identity"]["model"],
            "session_id": saved["session_id"], "branch_id": saved["branch_id"],
        }}
        # Application-owned custody of the original request and operator pin.
        # This file is not a second execution receipt and is not in the worker.
        record = {"origin": agent, "base": base, "root": str(checkout),
                  "tools": sorted(view["tools"]),
                  "profile_sha256": hashlib.sha256(profile.read_bytes()).hexdigest(),
                  "request": original}
        checkpoint = root / "original.json"
        with checkpoint.open("x") as file:
            os.fchmod(file.fileno(), 0o600)
            json.dump(record, file)
            file.flush()
            os.fsync(file.fileno())
        if owner_loss:
            # The fixture creates the blocking FIFO only after clean-base admission.
            os.mkfifo(checkout / "build/block", 0o600)
        call("--attach-submit", data=json.dumps(original).encode())  # discard reply
        until(lambda: provider.calls == 2, "first test ran; original submitter disconnected")
        assert (checkout / "build/checks").read_text() == "run"
        provider.release.set()
        if owner_loss:
            with live_descendant(checkout / "build/repair-started", marker) as assert_retired:
                job_id = until(lambda: getattr(provider, "job", None), "original repair Job")
                pending = json.loads(call("--attach-snapshot"))["pending"]
                job_ref = f"{agent}/t:{pending['steer']['turn_id']}/{job_id}"

                def read_log():
                    request = {"expected_instance": view["instance"], "request": {
                        "v": 2, "id": "fixture", "method": "jobs.read",
                        "params": {"ref": job_ref, "view": "stdout", "offset": "0", "limit": 256}}}
                    page = json.loads(call("--attach-control-command", agent,
                                           data=json.dumps(request).encode()))["value"]
                    return page if page["text"] == marker + "\n" else None

                until(read_log, "original repair output arrived before owner loss")
                provider.repair_observed.set()
                assert provider.ready.wait(15), "original running Job receipt not journaled"
                live = provider.provenance
                assert live["agent"] == agent and live["job"] == f"{agent}/t:{live['turn']}/{provider.job}"
                assert (checkout / "src/calc.sh").read_text() == AFTER
                assert (checkout / "build/checks").read_text() == "run"
                workers[0].kill()
                assert workers[0].wait(timeout=5) == -signal.SIGKILL
                assert_retired()
                provider.finish.set()
            # The stale pathname is not permission to remove a socket. Reopen
            # the original Store through a new private transport endpoint.
        else:
            frames = [json.loads(line) for line in call(
                "--attach-observe", data=json.dumps(original).encode()).splitlines()]
            result = frames[-1]["value"]
            assert result["found"] and result["durable"]
            receipt, turn = result["receipt"], result["turn"]
            assert receipt["state"] == "settled" and turn["outcome"] == "completed"
            assert turn["answer"] == marker
            tools = turn["tool_records"]
            assert [(r["call"]["name"], r["status"]) for r in tools] == [
                ("bash", "failed"), ("bash", "succeeded"), ("bash", "succeeded")]
            assert "expected seven" in tools[0]["output"]["content"]
            assert marker in tools[2]["output"]["content"]
            assert (checkout / "build/checks").read_text() == "runrun"
            scope, review = review_repair(web, "src/calc.sh", BEFORE, AFTER)
            assert workspace_view(web, scope, op="review", review_id=review["id"]) == review
            assert provider.calls == 4

    # A dirty result must never be treated as a new clean bootstrap.
    assert "Git" in command(args, checkout, env, ok=False)
    socket_path = root / ("recovered.sock" if owner_loss else "owner.sock")
    attach = [aw, "attach", "--server-socket", socket_path]
    with BrowserOwner(root, aw, provider, env, workspace=checkout, session_id=saved["session_id"],
                      tools_allow="read", extra_args=("--web-workspace",), socket_path=socket_path) as restored:
        record = json.loads(checkpoint.read_text())
        assert call("--attach-control-origin").decode().strip() == record["origin"]
        cold = [json.loads(line) for line in call(
            "--attach-observe", data=json.dumps(record["request"]).encode()).splitlines()]
        if owner_loss:
            result = inspect_interrupted(root, aw, env, socket_path, call, restored, record, provider, cold)
        else:
            assert cold == [{"kind": "result", "value": result}]
        _, reobserved = review_repair(restored, "src/calc.sh", BEFORE, AFTER)
        # Git Review IDs derive from the original root, base and exact patch.
        if owner_loss:
            assert reobserved["id"] and reobserved["lines"]
            # The visible repair is not a completed task, and cannot authorize a draft.
            try:
                task_witness(aw, socket_path, record, {
                    "base_sha": base, "turn_id": provider.provenance["turn"],
                    "review_id": reobserved["id"],
                })
            except Refused as error:
                assert "original idle Session" in str(error), error
            else:
                raise AssertionError("interrupted repair was eligible for publication")
        else:
            assert reobserved["id"] == review["id"] and reobserved["lines"] == review["lines"]
            if publish:
                publish(root, aw, env, git, record, result, reobserved)
        assert provider.calls == 4
    assert repo(origin, "status", "--porcelain") == ""
    assert repo(origin, "rev-parse", "HEAD") == record["base"] == repo(checkout, "rev-parse", "HEAD")
    assert (origin / "src/calc.sh").read_text() == BEFORE
    assert private.read_text() == "outside original worker scope"
    assert (checkout / "src/calc.sh").read_text() == AFTER
    if owner_loss:
        assert (checkout / "build/checks").read_text() == "run"
        assert (checkout / "build/repair-started").read_text() == marker + "\n"
        print("PASS: hard worker loss after one repair effect, descendant retired, original interrupted Turn/Job receipt and Git Review recovered, publication refused; four provider calls, no retest or replay.")
    else:
        print("PASS: isolated pinned repository, one repaired line, failing/passing test logs, original Agent/Turn and identical Git Review recovered after restart; four provider calls.")


def inspect_interrupted(root, aw, env, socket_path, call, restored, record, provider, cold):
    assert len(cold) == 1 and cold[0]["kind"] == "result", cold
    result = cold[0]["value"]
    receipt, turn = result["receipt"], result["turn"]
    assert result["found"] and result["durable"] and receipt["state"] == "interrupted", result
    assert receipt["turn_id"] == turn["id"] == provider.provenance["turn"]
    original = record["request"]["input"]
    assert receipt["session_id"] == original["session_id"] and receipt["branch_id"] == original["branch_id"]
    assert turn["outcome"] == "failed" and turn["needs_reconciliation"], turn
    tools = turn["tool_records"]
    assert [r["call"]["name"] for r in tools] == ["bash", "bash", "jobs_get"], tools
    assert tools[0]["status"] == "failed" and "expected seven" in tools[0]["output"]["content"]
    assert tools[1]["status"] == "succeeded" and "no-rerun" in tools[1]["output"]["content"]
    assert tools[2]["status"] == "succeeded" and tools[2]["output"]["content"] == provider.running_receipt
    view = restored.api("session")
    assert view["needs_reconciliation"] and view["turns"] == [turn], view
    origin = record["origin"]
    turn_ref = f"{origin}/t:{turn['id']}"
    attach = [aw, "attach", "--server-socket", socket_path, "--attach-control-command", origin]

    def observe(method, params, ok=True):
        data = {"expected_instance": view["instance"],
                "request": {"v": 2, "id": "fixture", "method": method, "params": params}}
        return command(attach, root, env, json.dumps(data).encode(), ok=ok)

    job = json.loads(observe("jobs.get", {"ref": turn_ref}))["value"]["value"]["job"]
    observed = job["observation"]
    assert job["execution_ref"] == turn_ref and observed["status"] == "interrupted", job
    assert observed["provider_dispatch_unknown"] and observed["result"]["needs_reconciliation"], observed
    # No claim that the old JobManager's finite bytes survived.
    error = observe("jobs.get", {"ref": provider.provenance["job"]}, ok=False)
    assert "PermissionDenied" in error or "permission_denied" in error or "unavailable" in error.lower(), error

    # A fresh explicit submission under the same current owner is still fenced.
    changed = {**original, "request_id": str(uuid4()), "expected_revision": view["revision"]}
    error = command([aw, "attach", "--server-socket", socket_path, "--attach-submit"],
                    root, env, json.dumps({"expected_instance": view["instance"], "input": changed}).encode(), ok=False)
    assert "inspect" in error.lower() or "reconciliation" in error.lower(), error
    assert [json.loads(line) for line in call(
        "--attach-observe", data=json.dumps(record["request"]).encode()).splitlines()] == cold
    assert provider.calls == 4
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--admission-only", action="store_true")
    mode.add_argument("--owner-loss", action="store_true", help="Kill the worker after a repair effect")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-hosted-") as directory, HTTPServer(("127.0.0.1", 0), HostedProvider) as server:
        server.calls = 0
        server.release = threading.Event()
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(directory).resolve(), args.aw.resolve(), server, args.admission_only, owner_loss=args.owner_loss)
        finally:
            server.release.set()
            if args.owner_loss:
                server.repair_observed.set()
                server.finish.set()
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
