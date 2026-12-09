"""Exercise isolated Bash on the stock one-shot and private web owners.

Set AW_TEST_BWRAP, AW_TEST_BASH and AW_TEST_RUNTIME_DIRS as for sandbox_repository.
"""
import argparse
from contextlib import contextmanager
from http.server import HTTPServer
import json
import os
from pathlib import Path
import secrets
import select
import signal
import subprocess
import tempfile
import threading
import time
from uuid import uuid4

from test_owner_copy import Provider, mcp_connection, owner_env, stop_owner, wait_for_socket
from test_web_approval import ENDPOINT
from test_web_steer import BrowserOwner, composer_api, until


CHECK_ARGS = {"command": "source ./check.sh"}
DECLINED_ARGS = {"command": "printf declined >>build/result", "timeout_secs": 17}


class SandboxProvider(Provider):
    def respond(self, request, number):
        server = self.server
        if number == 1:
            args = CHECK_ARGS.copy()
            if server.scenario in ("cancel", "owner-loss"):
                args.update(background=True, timeout_secs=120)
            self.completion(tool=("bash", args))
            return
        server.outputs = [m["content"] for m in request["messages"] if m["role"] == "tool"]
        if server.scenario == "approval" and number == 2:
            self.completion(tool=("bash", DECLINED_ARGS))
            return
        if server.scenario == "owner-loss" and number == 2:
            job = self.handed_off_job()
            self.completion(tool=("jobs_get", {"ref": job, "tail": 0}))
            return
        if server.scenario == "owner-loss":
            assert number == 3, number
            self.await_owner_operation()
            return  # The caller was killed while this request was in flight.
        if server.scenario == "cancel":
            if number == 2:
                job = self.handed_off_job()
                self.await_owner_operation()
                self.completion(tool=("jobs_cancel", {"ref": job}))
                return
            last = server.outputs[-1]
            assert last.split()[0] == server.job, last
            if number == 3:
                assert "cancel=accepted" in last, last
            if "stop=cancelled" not in last:
                assert number < 9, last
                rev, = [word[4:] for word in last.split() if word.startswith("rev=")]
                self.completion(tool=("jobs_get", {"ref": server.job, "rev": int(rev),
                                                   "wait_ms": 1000, "tail": 0}))
                return
        self.completion(answer="Repository check completed.")

    def handed_off_job(self):
        receipt, = self.server.outputs
        job = receipt.split()[0]
        assert job.startswith("j:") and "no-rerun" in receipt, receipt
        self.server.job = job
        return job

    def await_owner_operation(self):
        self.server.ready.set()
        assert self.server.release.wait(30), "owner operation timed out"


CHECK_WORKSPACE = """set -eu
[[ $PWD == /workspace ]]
private_path=$(<private-path)
[[ ! -e "$private_path" ]]
if (printf overwritten >seed) 2>/dev/null; then exit 2; fi
if (printf overwritten >"$private_path") 2>/dev/null; then exit 3; fi
"""


def prepare_descendant(repo, marker):
    os.mkfifo(repo / "build" / "block", 0o600)
    (repo / "check.sh").write_text(CHECK_WORKSPACE + rf"""
(exec -a aw-sandbox-child-{marker} "$BASH" -c '
    set -eu
    trap "" HUP TERM
    exec 3<>build/block
    printf "%s\n" "$(<seed)" >>build/result
    IFS= read -r -u 3
') &
wait "$!"
""")


@contextmanager
def live_descendant(result, marker):
    deadline = time.monotonic() + 15
    while not result.exists() or result.stat().st_size == 0:
        if time.monotonic() >= deadline:
            raise AssertionError("sandbox descendant did not write its startup marker")
        time.sleep(0.025)
    assert result.read_text() == marker + "\n"
    tag = f"aw-sandbox-child-{marker}\0".encode()
    for cmdline in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            if cmdline.read_bytes().startswith(tag):
                break
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
    else:
        raise AssertionError("live sandbox descendant absent from guest /proc")

    # The pidfd belongs to the same process through namespace exit and PID reuse.
    fd = os.pidfd_open(int(cmdline.parent.name))
    try:
        assert cmdline.read_bytes().startswith(tag), "descendant identity changed"
        poll = select.poll()
        poll.register(fd, select.POLLIN)
        assert not poll.poll(0), "descendant exited before the owner operation"

        def assert_retired():
            assert any(mask & select.POLLIN for _, mask in poll.poll(5000)), "sandbox descendant still alive"

        try:
            yield assert_retired
        finally:
            if not poll.poll(0):
                try:
                    signal.pidfd_send_signal(fd, signal.SIGKILL)
                except ProcessLookupError:
                    pass
    finally:
        os.close(fd)


def run_with_descendant(argv, repo, env, provider, result, marker):
    # Read JSONL after the run. A full stdout pipe must never park the owner before cancellation.
    with tempfile.TemporaryFile(mode="w+") as log, subprocess.Popen(
        argv, cwd=repo, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.PIPE, text=True
    ) as owner:
        try:
            if not provider.ready.wait(15):
                if owner.poll() is not None:
                    log.seek(0)
                    raise AssertionError((log.read(), owner.stderr.read()))
                raise TimeoutError("fixture did not receive the live Job receipt")
            with live_descendant(result, marker) as assert_retired:
                if provider.scenario == "owner-loss":
                    owner.kill()
                    assert owner.wait(timeout=5) == -signal.SIGKILL
                provider.release.set()
                assert_retired()
                _, err = owner.communicate(timeout=20)
                log.seek(0)
                output = log.read()
                if provider.scenario == "cancel":
                    assert owner.returncode == 0, (output, err)
                return output
        finally:
            if owner.poll() is None:
                owner.kill()
            provider.release.set()


def exercise_web(aw, root, repo, env, provider, profile, marker):
    standalone = provider.scenario == "standalone"
    options = ["--tools-bash-sandbox", profile]
    if standalone:
        options.extend(["--web-allow-tools", "--tools-mode", "full", "--tools-allow", "bash"])
    key = {"request_id": str(uuid4())}
    with BrowserOwner(root, aw, provider, env, workspace=repo, single_user=standalone, extra_args=options) as web:
        # Session replacement and later Turns must use the prepared owner capability.
        profile.unlink()
        view = web.api("session")
        request = {**key, "prompt": "Run the repository check."}
        if standalone:
            assert view["saved"] is None
            web.api("settings/profile", {"name": "llama", "kind": "openai",
                    "base_url": f"http://127.0.0.1:{provider.server_port}/v1", "default_model": "fixture",
                    "models": ["fixture"], "make_default": True})
            view = web.api("session")
            request.update(account_id="llama", model="fixture")
        else:
            previous = view["saved"]["session_id"]
            view = web.api("reset", {"expected_revision": view["revision"]})
            saved = view["saved"]
            assert saved["session_id"] != previous
            request.update(session_id=saved["session_id"], branch_id=saved["branch_id"])
        request["expected_revision"] = view["revision"]
        accepted = web.api("prompts", request, status=202)

        def settled():
            receipt = web.api("prompts/receipt", key)["receipt"]
            return receipt if receipt and receipt["state"] == "settled" else None

        receipt = until(settled, "sandbox Bash Turn to settle")
        view = web.api("session")
        turn, = view["turns"]
        assert receipt["run_id"] == accepted["run_id"] and receipt["session_id"] == view["saved"]["session_id"]
        assert receipt["branch_id"] == view["saved"]["branch_id"] and turn["outcome"] == "completed", turn
        tool, = turn["tool_records"]
        assert tool["call"]["name"] == "bash" and tool["call"]["id"] == "call_bash_1"
        assert tool["status"] == "succeeded" and f"checked {marker}" in tool["output"]["content"], tool
        assert provider.calls == 2 and len(provider.outputs) == 1 and marker in provider.outputs[0]
        assert (repo / "build" / "result").read_text() == marker + "\n"

    with BrowserOwner(root, aw, provider, env, workspace=repo, session_id=receipt["session_id"],
                      tools_allow="read") as restored:
        assert restored.api("prompts/receipt", key)["receipt"] == receipt
        view = restored.api("session")
        assert "bash" not in view["tools"] and view["turns"] == [turn]
    assert provider.calls == 2 and (repo / "build" / "result").read_text() == marker + "\n"
    print(f"Recovered {provider.scenario} web {receipt['session_id']} t:{turn['id']} {tool['call']['id']}; "
          "two provider requests, one write.")


def exercise_approval(aw, root, repo, env, provider, profile, marker):
    approval_api = composer_api(root, aw, env, provider.native)
    options = ("--web-approve-bash",)
    if profile is not None:
        options += ("--tools-bash-sandbox", profile)
    result = repo / "build" / "result"
    if provider.vscode:
        from vscode_host import run_vscode

        with BrowserOwner(root, aw, provider, env, workspace=repo, extra_args=options) as web:
            observed = run_vscode(root, env, repo, provider.vscode, provider.vscode_args,
                                  settings={"awSelection.executable": str(aw), "awSelection.socket": str(root / "owner.sock")},
                                  test_host="test_approval_host.cjs",
                                  test_env={"AW_IDE_EXECUTABLE": str(aw), "AW_IDE_SOCKET": str(root / "owner.sock"),
                                            "AW_IDE_MODE": "bash", "AW_IDE_PROPOSALS": json.dumps([CHECK_ARGS, DECLINED_ARGS]),
                                            "AW_IDE_MARKER": marker})
            receipts = []
            for decision in observed["decisions"]:
                inspect = {k: v for k, v in decision["inspect"].items() if k != "op"}
                receipt = approval_api(web, ENDPOINT, inspect)
                assert receipt["status"] == decision["final"]
                receipts.append((inspect, receipt))
            assert len(receipts) == 2 and provider.calls == 2
        with BrowserOwner(root, aw, provider, env, workspace=repo, session_id=observed["session_id"],
                          tools_allow="read") as restored:
            for inspect, receipt in receipts:
                assert approval_api(restored, ENDPOINT, inspect) == receipt
            assert provider.calls == 2 and result.read_text() == marker + "\n"
        print("PASS: real IDE trusted Bash review, one approved Process and one declined call; cold original receipts.")
        return
    key = {"request_id": str(uuid4())}
    lookups = []
    with BrowserOwner(root, aw, provider, env, workspace=repo,
                      extra_args=options) as web:
        view = web.api("session")
        saved = view["saved"]
        request = {**key, "session_id": saved["session_id"], "branch_id": saved["branch_id"],
                   "expected_revision": view["revision"], "prompt": "Run the repository checks."}
        run_id = web.api("prompts", request, status=202)["run_id"]
        for index, (arguments, action) in enumerate(((CHECK_ARGS, "approve"), (DECLINED_ARGS, "decline")), start=1):
            call_id = f"call_bash_{index}"

            def waiting():
                snap = web.api("session")
                pending = snap["pending"]
                if pending and (pending.get("approval") or {}).get("call_id") == call_id:
                    return pending
                if not snap["busy"]:
                    raise AssertionError(("Turn ended before Bash approval", snap["turns"], snap["last_error"]))

            pending = until(waiting, f"approval for {call_id}")
            turn_id = pending["steer"]["turn_id"]
            target = {**key, **pending["approval"]}
            inspect = {**target, "action": "inspect"}
            proposal = approval_api(web, ENDPOINT, inspect)
            assert proposal["tool"] == "bash" and proposal["sandboxed"] == (profile is not None), proposal
            assert proposal["arguments"] == arguments and Path(proposal["root"]) == repo, proposal
            assert proposal["status"] == "pending" and provider.calls == index, proposal
            assert all(record["call"]["id"] != call_id for record in pending["tool_records"])
            decision = {**target, "action": action, "turn_id": turn_id, "run_id": run_id,
                        "expected_instance": view["instance"]}
            if action == "approve":
                first_decision = decision
                assert not result.exists()
                approval_api(web, ENDPOINT, decision, drop_reply=True)
            else:
                assert result.read_text() == marker + "\n"
                assert first_decision["request_sha256"] != target["request_sha256"]
                assert approval_api(web, ENDPOINT, first_decision)["status"] == "consumed"
                assert approval_api(web, ENDPOINT, inspect)["status"] == "pending"
                assert approval_api(web, ENDPOINT, decision)["status"] == "declined"
            lookups.append(inspect)

        def settled():
            snap = web.api("session")
            return snap["turns"] if not snap["busy"] else None

        turn, = until(settled, "the declined Bash call to finish the Turn")
        tool, = turn["tool_records"]
        assert (turn["id"], turn["outcome"]) == (turn_id, "failed")
        assert (tool["call"]["id"], tool["call"]["name"], tool["status"]) == ("call_bash_1", "bash", "succeeded")
        assert f"checked {marker}" in tool["output"]["content"] and result.read_text() == marker + "\n"
        receipt = web.api("prompts/receipt", key)["receipt"]
        assert receipt["state"] == "settled" and receipt["turn_id"] == turn_id
    with BrowserOwner(root, aw, provider, env, workspace=repo, session_id=saved["session_id"],
                      tools_allow="read") as restored:
        for inspect, status in zip(lookups, ("consumed", "declined"), strict=True):
            shown = approval_api(restored, ENDPOINT, inspect)
            assert shown["tool"] == "bash" and shown["status"] == status, shown
        assert restored.api("prompts/receipt", key)["receipt"] == receipt
        assert restored.api("session")["turns"] == [turn]
    assert provider.calls == 2 and result.read_text() == marker + "\n"
    print(f"Recovered {saved['session_id']} t:{turn_id}, call_bash_1 consumed and call_bash_2 declined; "
          "two provider requests, one marker write.")


def exercise(aw, root, provider):
    scenario = provider.scenario
    env = owner_env(root)
    if not provider.trusted:
        env["AW_BASH"] = str(root / "absent-ambient-bash")
    repo, state = root / "repo", Path(env["XDG_STATE_HOME"]) / "abird" / "aw"
    repo.mkdir()
    build = repo / "build"
    build.mkdir()
    marker = secrets.token_hex(12)
    seed, private, result = repo / "seed", root / "private", build / "result"
    seed.write_text(marker)
    private.write_text("host only")
    (repo / "private-path").write_text(str(private))
    interrupted = scenario in ("cancel", "owner-loss")
    if interrupted:
        prepare_descendant(repo, marker)
    else:
        (repo / "check.sh").write_text(("set -eu\n" if provider.trusted else CHECK_WORKSPACE) + r"""
printf '%s\n' "$(<seed)" >>build/result
printf 'checked %s\n' "$(<build/result)"
""")
    profile = None
    if not provider.trusted:
        runtime = [Path(p) for p in os.environ["AW_TEST_RUNTIME_DIRS"].split(os.pathsep)]
        profile = root / "sandbox.json"
        profile.touch(mode=0o600)
        profile.write_text(json.dumps({
            "launcher": str(Path(os.environ["AW_TEST_BWRAP"]).resolve(strict=True)),
            "bash": os.environ["AW_TEST_BASH"],
            "runtime": [{"source": str(p.resolve(strict=True)), "destination": str(p)} for p in runtime],
            "writable": ["build"],
        }))

    if scenario in ("paired", "standalone", "approval"):
        workflow = exercise_approval if scenario == "approval" else exercise_web
        workflow(aw, root, repo, env, provider, profile, marker)
        assert seed.read_text() == marker and private.read_text() == "host only"
        return

    def run(*args):
        proc = subprocess.run([aw, *args], cwd=repo, env=env, stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=30)
        assert proc.returncode == 0, (proc.stderr, proc.stdout)
        return proc.stdout

    provider_url = f"http://127.0.0.1:{provider.server_port}/v1"
    storage = ["--state-memory-only"] if scenario == "memory" else ["--state-dir", state]
    tools = {"cancel": "bash,jobs_cancel,jobs_get", "owner-loss": "bash,jobs_get"}.get(scenario, "bash")
    args = [*storage, "--workspace-directory", repo, "--tools-root", repo,
            "--tools-mode", "full", "--tools-allow", tools, "--tools-bash-sandbox", profile,
            "--provider-profile", "llama", "--provider-base-url", provider_url, "--model-id", "fixture",
            "--output-print", "--output-format", "jsonl", "Run the repository check."]
    if interrupted:
        output = run_with_descendant([aw, *args], repo, env, provider, result, marker)
    else:
        output = run(*args)

    calls = provider.calls
    frames = [json.loads(line) for line in output.splitlines()]
    receipts = [frame["data"] for frame in frames if frame["type"] == "tool_finished"]
    bash, = [r for r in receipts if r["name"] == "bash"]
    turn_id = bash["turn_id"]
    assert bash["call_id"] == "call_bash_1" and not bash["result"]["is_error"], bash
    assert seed.read_text() == marker and private.read_text() == "host only"
    assert result.read_text() == marker + "\n"
    if interrupted:
        assert bash["result"]["text"] == provider.outputs[0], bash
    else:
        assert len(receipts) == 1 and calls == 2
        assert f"checked {marker}" in bash["result"]["text"] and marker in provider.outputs[0]
    if scenario == "owner-loss":
        assert calls == 3 and [r["name"] for r in receipts] == ["bash", "jobs_get"], receipts
        assert all(f["type"] != "settled" for f in frames)
        observed = receipts[-1]["result"]
        assert not observed["is_error"] and observed["text"] == provider.outputs[-1], observed
        status, provenance = observed["text"].split(" provenance=", 1)
        assert status.startswith(f"{provider.job} bash running "), status
        original, _ = json.JSONDecoder().raw_decode(provenance)
        assert original["turn"] == turn_id and original["job"] == f"{original['agent']}/t:{turn_id}/{provider.job}"
    else:
        assert frames[-1]["type"] == "settled", frames
        turn = frames[-1]["data"]["result"]
        assert turn["outcome"] == "completed" and turn["turn_id"] == turn_id, turn
        if scenario == "cancel":
            names = [r["name"] for r in receipts]
            assert names[:2] == ["bash", "jobs_cancel"] and set(names[2:]) == {"jobs_get"}, names
            assert len(receipts) + 1 == calls
            assert all(not r["result"]["is_error"] for r in receipts), receipts
            assert " cancel=accepted" in receipts[1]["result"]["text"]
            terminal = receipts[-1]["result"]["text"].splitlines()[0]
            assert terminal.startswith(f"{provider.job} bash cancelled ") and "stop=cancelled" in terminal, terminal

    if scenario == "memory":
        assert not state.exists(), state
        print(f"Completed memory-only t:{turn_id} and {bash['call_id']}; two provider requests, one write.")
        return

    store = ["--state-dir", state, "--output-json"]
    session, = json.loads(run("session", "list", *store))
    view = json.loads(run("session", "show", session["id"], *store))
    saved, = view["history"]["turns"]
    assert view["session"]["id"] == session["id"] and saved["id"] == turn_id
    for tool, receipt in zip(saved["tool_records"], receipts, strict=True):
        assert tool["call"]["id"] == receipt["call_id"] and tool["status"] == receipt["status"], tool
        assert tool["output"]["content"] == receipt["result"]["text"]
    if scenario == "owner-loss":
        assert saved["outcome"] == "failed" and saved["needs_reconciliation"], saved
        inspect_lost_job(aw, repo, env, state, provider_url, session["id"], original)
        again = json.loads(run("session", "show", session["id"], *store))
        assert again["history"]["turns"] == [saved]
        print(f"Owner killed; descendant exited; recovered last running receipt for {original['job']}.")
    else:
        assert saved["outcome"] == turn["outcome"] and saved["answer"] == turn["answer"]
        if scenario == "cancel":
            print(f"Descendant exited; recovered cancellation: {terminal.split(' provenance=')[0]}")
    assert provider.calls == calls and result.read_text() == marker + "\n"
    print(f"Recovered {session['id']} t:{turn_id} and {bash['call_id']}; {calls} provider requests, one write.")


def inspect_lost_job(aw, repo, env, state, provider_url, session_id, original):
    socket = Path(env["XDG_RUNTIME_DIR"]) / "inspect.sock"
    owner_args = [aw, "agent", "--server-socket", socket, "--server-control", "--server-control-turns",
                  "--server-control-writes", "none", "--state-dir", state, "--session-id", session_id,
                  "--workspace-directory", repo, "--tools-root", repo, "--tools-mode", "off",
                  "--tools-allow", "jobs_get", "--provider-profile", "llama", "--model-id", "fixture",
                  "--provider-base-url", provider_url]
    with subprocess.Popen(owner_args, cwd=repo, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
        try:
            wait_for_socket(owner, socket)
            origin = subprocess.check_output([aw, "attach", "--server-socket", socket, "--attach-control-origin"],
                                             cwd=repo, env=env, text=True, timeout=10).strip()
            assert origin == original["agent"]
            turn = f"{origin}/t:{original['turn']}"
            inspect = [aw, "mcp", "attach", "--stdio", "--server-socket", socket, origin, "--mcp-turn", turn]
            with mcp_connection(inspect, repo, env) as (call, _, _):
                def get(ref):
                    return call("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": ref}})["result"]

                result = get(turn)
                assert not result["isError"], result
                recovered = result["structuredContent"]["value"]["job"]
                observation = recovered["observation"]
                assert recovered["execution_ref"] == turn and observation["status"] == "interrupted", recovered
                assert observation["provider_dispatch_unknown"] and observation["result"]["needs_reconciliation"], observation

                # The original JobManager died. The new owner can still read the parent Turn.
                result = get(original["job"])
                assert result["isError"], result
                error = result["structuredContent"]
                assert (error["code"], error["effect_state"]) == ("permission_denied", "not_started"), error
                print(f"Cold inspection: Turn interrupted, dispatch unknown; finite Job read {error['code']}.")
        finally:
            stop_owner(owner)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, default=Path("target/debug/aw"))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--memory-only", dest="scenario", action="store_const", const="memory",
                      help="Run without a persistent Session")
    mode.add_argument("--cancel", dest="scenario", action="store_const", const="cancel",
                      help="Cancel a running isolated Bash Job")
    mode.add_argument("--owner-loss", dest="scenario", action="store_const", const="owner-loss",
                      help="Kill the owner with Bash running and inspect the original Job")
    mode.add_argument("--web-approval", dest="scenario", action="store_const", const="approval",
                      help="Approve one Bash command and decline the next in the same private browser Turn")
    mode.add_argument("--trusted-approval", dest="scenario", action="store_const", const="trusted-approval",
                      help="Run the same approval fixture with trusted local Bash, without sandbox requirements")
    mode.add_argument("--web", dest="scenario", nargs="?", choices=("paired", "standalone"), const="paired",
                      help="Run through the paired web Agent (default) or the standalone web owner")
    parser.set_defaults(scenario="complete")
    parser.add_argument("--native", action="store_true", help="Use native approval commands for the approval fixture")
    parser.add_argument("--vscode", type=Path, help="Optional trusted Bash desktop approval workflow")
    parser.add_argument("--vscode-arg", action="append", default=[])
    args = parser.parse_args()
    if args.vscode and args.scenario != "trusted-approval":
        parser.error("The desktop fixture requires --trusted-approval")
    if args.native and args.scenario not in ("approval", "trusted-approval"):
        parser.error("--native selects the approval command path")
    with tempfile.TemporaryDirectory(prefix="aw-sandbox-cli-") as tmp, HTTPServer(("127.0.0.1", 0), SandboxProvider) as server:
        server.calls = 0
        server.trusted = args.scenario == "trusted-approval"
        server.scenario = "approval" if server.trusted else args.scenario
        server.native = args.native or bool(args.vscode)
        server.vscode = args.vscode.resolve() if args.vscode else None
        server.vscode_args = args.vscode_arg
        server.ready = threading.Event()
        server.release = threading.Event()
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(args.aw.resolve(), Path(tmp).resolve(), server)
        finally:
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
