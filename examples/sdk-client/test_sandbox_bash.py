"""Run stock Bash in a Linux sandbox and recover its original Turn after the CLI exits.

Set AW_TEST_BWRAP, AW_TEST_BASH and AW_TEST_RUNTIME_DIRS as for sandbox_repository.
"""
import argparse
from http.server import HTTPServer
import json
import os
from pathlib import Path
import secrets
import subprocess
import tempfile
import threading

from test_owner_copy import Provider, owner_env


class SandboxProvider(Provider):
    def respond(self, request, number):
        if number == 1:
            self.completion(tool=("bash", {"command": "source ./check.sh"}))
        else:
            self.server.outputs = [m["content"] for m in request["messages"] if m["role"] == "tool"]
            self.completion(answer="Repository check completed.")


def exercise(aw, root, provider, memory_only):
    env = owner_env(root)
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
    (repo / "check.sh").write_text("""set -eu
[[ $PWD == /workspace ]]
private_path=$(<private-path)
[[ ! -e "$private_path" ]]
if (printf overwritten >seed) 2>/dev/null; then exit 2; fi
if (printf overwritten >"$private_path") 2>/dev/null; then exit 3; fi
printf '%s\\n' "$(<seed)" >>build/result
printf 'checked %s\\n' "$(<build/result)"
""")
    runtime = [Path(p) for p in os.environ["AW_TEST_RUNTIME_DIRS"].split(os.pathsep)]
    profile = root / "sandbox.json"
    profile.touch(mode=0o600)
    profile.write_text(json.dumps({
        "launcher": str(Path(os.environ["AW_TEST_BWRAP"]).resolve(strict=True)),
        "bash": os.environ["AW_TEST_BASH"],
        "runtime": [{"source": str(p.resolve(strict=True)), "destination": str(p)} for p in runtime],
        "writable": ["build"],
    }))

    def run(*args):
        proc = subprocess.run([aw, *args], cwd=repo, env=env, stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=30)
        assert proc.returncode == 0, (proc.stderr, proc.stdout)
        return proc.stdout

    storage = ["--state-memory-only"] if memory_only else ["--state-dir", state]
    output = run(*storage, "--workspace-directory", repo, "--tools-root", repo,
                 "--tools-mode", "full", "--tools-allow", "bash", "--tools-bash-sandbox", profile,
                 "--provider-profile", "llama", "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1",
                 "--model-id", "fixture", "--output-print", "--output-format", "jsonl", "Run the repository check.")
    frames = [json.loads(line) for line in output.splitlines()]
    receipt, = [frame["data"] for frame in frames if frame["type"] == "tool_finished"]
    assert frames[-1]["type"] == "settled"
    turn = frames[-1]["data"]["result"]
    assert turn["outcome"] == "completed" and receipt["turn_id"] == turn["turn_id"], frames
    assert receipt["name"] == "bash" and not receipt["result"]["is_error"], receipt
    assert f"checked {marker}" in receipt["result"]["text"], receipt
    assert len(provider.outputs) == 1 and marker in provider.outputs[0], provider.outputs
    assert provider.calls == 2 and result.read_text() == marker + "\n"

    assert seed.read_text() == marker and private.read_text() == "host only"
    if memory_only:
        assert not state.exists(), state
        print(f"Completed memory-only t:{turn['turn_id']} and {receipt['call_id']}; two provider requests, one write.")
        return

    store = ["--state-dir", state, "--output-json"]
    session, = json.loads(run("session", "list", *store))
    view = json.loads(run("session", "show", session["id"], *store))
    saved, = view["history"]["turns"]
    tool, = saved["tool_records"]
    assert view["session"]["id"] == session["id"] and saved["id"] == turn["turn_id"]
    assert saved["outcome"] == turn["outcome"] and saved["answer"] == turn["answer"]
    assert tool["call"]["id"] == receipt["call_id"] and tool["status"] == receipt["status"]
    assert tool["output"]["content"] == receipt["result"]["text"]
    assert provider.calls == 2 and result.read_text() == marker + "\n"
    print(f"Recovered {session['id']} t:{saved['id']} and {receipt['call_id']}; two provider requests, one write.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, default=Path("target/debug/aw"))
    parser.add_argument("--memory-only", action="store_true", help="Run without a persistent Session")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-sandbox-cli-") as tmp, HTTPServer(("127.0.0.1", 0), SandboxProvider) as server:
        server.calls = 0
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(args.aw.resolve(), Path(tmp).resolve(), server, args.memory_only)
        finally:
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
