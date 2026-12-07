"""Observe an exact Turn across stock Linux owner attachments through Rust and MCP."""
import argparse
from http.server import HTTPServer
import json
from pathlib import Path
import subprocess
import tempfile
import threading

from test_owner_copy import Provider, mcp_connection, owner_env, reset_view, stop_owner, wait_for_socket


class TurnProvider(Provider):
    def tool_call(self, number):
        assert not self.offered and number in (1, 2), (self.offered, number)
        if number == 2:
            self.server.entered.set()
            assert self.server.release.wait(30), "timed out waiting for the reader"


def exercise(root, aw, consumer, provider):
    env = owner_env(root)
    socket = root / "owner.sock"
    attach = [aw, "attach", "--server-socket", socket]
    server = [aw, "agent", "--server-control", "--server-control-turns", "--server-control-writes", "none",
              "--server-socket", socket, "--state-dir", root / "state", "--workspace-directory", root,
              "--tools-mode", "off", "--provider-profile", "llama", "--model-id", "fixture",
              "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]

    def run(argv, *, ok=True):
        proc = subprocess.run(argv, cwd=root, env=env, input=b"", capture_output=True, timeout=15)
        assert (proc.returncode == 0) == ok, (argv, proc.stdout, proc.stderr)
        return proc.stdout

    with subprocess.Popen(server, cwd=root, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
        try:
            wait_for_socket(owner, socket)
            origin = run([*attach, "--attach-control-origin"]).decode().strip()
            run([*attach, "--attach-send", "Record a first Turn."])
            first, = json.loads(run([*attach, "--attach-snapshot"]))["turns"]
            sibling = f"{origin}/t:{first['id']}"
            turn = f"{origin}/t:{int(first['id']) + 1}"
            observe = [consumer, socket, turn]
            inspect = [aw, "mcp", "attach", "--stdio", "--server-socket", socket, origin, "--mcp-turn"]
            run([*inspect, f"{origin}-other/t:1"], ok=False)
            run([*inspect, f"{origin}/t:{int(first['id']) + 100}"], ok=False)
            with subprocess.Popen([*attach, "--attach-send", "Wait for a reader."], cwd=root, env=env,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as submit:
                try:
                    assert provider.entered.wait(10)
                    running = json.loads(run(observe))
                    body = running["value"]
                    assert body["kind"] == "turn" and body["job"]["execution_ref"] == turn, running
                    assert body["job"]["observation"]["status"] == "running", running
                    assert body["admitted_harness"] == {"status": "unbound"}, running
                    with mcp_connection([*inspect, turn], root, env) as (call, send, receive):
                        tools = {t["name"]: t for t in call("tools/list", {})["result"]["tools"]}
                        assert {"aw_jobs_cancel", "aw_jobs_send", "aw_alarm", "aw_fs_watch"}.isdisjoint(tools)
                        refs = tools["aw_jobs_get"]["inputSchema"]["properties"]["ref"]
                        assert {c["const"] for c in refs.get("anyOf", [refs]) if "const" in c} == {turn}

                        def get(ref, **options):
                            return {"name": "aw_jobs_get", "arguments": {"ref": ref, **options}}

                        denied = call("tools/call", get(sibling))["result"]
                        assert denied["isError"] and denied["structuredContent"]["code"] == "unsupported", denied
                        assert call("tools/call", get(turn))["result"]["structuredContent"] == running
                        waiting = send("tools/call", get(turn, after=running["version"], wait_ms=15000))
                        provider.release.set()
                        out, err = submit.communicate(timeout=10)
                        assert submit.returncode == 0, (out, err)
                        changed = receive(waiting)["result"]["structuredContent"]
                        assert changed["status"] == "snapshot" and changed["version"] != running["version"], changed
                        final = json.loads(run([*attach, "--attach-snapshot"]))
                        prior, record = final["turns"]
                        assert prior == first and f"{origin}/t:{record['id']}" == turn
                        completed = json.loads(run(observe))
                        job = completed["value"]["job"]
                        assert job["execution_ref"] == turn and job["observation"]["status"] == "completed"
                        assert record["answer"] and job["observation"]["result"]["answer"] == record["answer"]
                        assert completed["value"]["admitted_harness"] == body["admitted_harness"]
                        assert call("tools/call", get(turn))["result"]["structuredContent"] == completed
                        version = completed["version"]
                        unchanged = {"status": "unchanged", "version": version}
                        assert json.loads(run([*observe, version, "25"])) == unchanged
                        assert call("tools/call", get(turn, after=version))["result"]["structuredContent"] == unchanged
                        waiting = send("tools/call", get(turn, after=version, wait_ms=15000))
                        assert call("tools/call", {"name": "aw_system_describe", "arguments": {}})["result"]
                        reset_view(socket, final["revision"])
                        retired = receive(waiting)["result"]
                        assert retired["isError"] and retired["structuredContent"]["code"] in (
                            "unavailable", "not_found_or_inaccessible"), retired
                    run(observe, ok=False)
                    assert provider.calls == 2
                finally:
                    provider.release.set()
        finally:
            stop_owner(owner)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--observer", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-turn-") as directory, HTTPServer(("127.0.0.1", 0), TurnProvider) as provider:
        provider.calls = 0
        provider.entered = threading.Event()
        provider.release = threading.Event()
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), args.aw.resolve(), args.observer.resolve(), provider)
        finally:
            provider.shutdown()
    print("stock Rust and MCP observed the selected Turn running and completed, reconnected, and retired its pending read")
