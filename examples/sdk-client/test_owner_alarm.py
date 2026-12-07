"""Register an alarm and recover its changing Job through separate Linux owner attachments."""
import argparse
from http.server import HTTPServer
import json
from pathlib import Path
import subprocess
import tempfile
import threading
import time

from test_owner_changes import WatchProvider
from test_owner_copy import mcp_connection, owner_env, reset_view, stop_owner, submit_losing_reply, wait_for_socket


def exercise(root, aw, consumer, provider):
    source = root / "source"
    source.mkdir()
    env = owner_env(root)
    socket = root / "owner.sock"
    server = [aw, "agent", "--server-socket", socket, "--server-control",
              "--server-control-register-alarm", "--server-control-alarms",
              "--server-control-register-watch", "--state-dir", root / "state",
              "--workspace-directory", source, "--tools-mode", "read-only", "--tools-allow", "read",
              "--tools-root", source, "--provider-profile", "llama",
              "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1", "--model-id", "fixture"]

    def run(argv, data=b"", ok=True):
        result = subprocess.run(argv, input=data, capture_output=True, timeout=20, env=env, cwd=source)
        assert (result.returncode == 0) == ok, (argv, result.stdout, result.stderr)
        return result.stdout

    with subprocess.Popen(server, cwd=source, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
        try:
            wait_for_socket(owner, socket)
            attach = [aw, "attach", "--server-socket", socket]
            origin = run([*attach, "--attach-control-origin"]).decode().strip()
            run([*attach, "--attach-send", "Open the scheduling session."])
            turn, = json.loads(run([*attach, "--attach-snapshot"]))["turns"]
            parent = f"{origin}/t:{turn['id']}"

            def rpc(method, params, **extra):
                frame = {"v": 2, "id": "alarm-test", "method": method, "params": params, **extra}
                rows = run([*attach, "--attach-control-stdio", origin], json.dumps(frame).encode() + b"\n")
                hello, reply = map(json.loads, rows.splitlines())
                assert hello["type"] == "hello" and reply["id"] == frame["id"]
                return reply

            def lookup(key):
                return rpc("operations.get", {"operation_key": key})["result"]["value"]

            # A real sibling alarm and a different kind of Source Job under this same Turn.
            later = str(time.time_ns() // 1_000_000 + 120_000)
            register = [consumer, "register", socket, parent, "later", later]
            sibling = json.loads(run(register))
            assert lookup("later")["operation"]["value"] == sibling == json.loads(run(register))
            watch = rpc("fs.watch", {"turn": parent, "path": ".", "on": ["create"]},
                        operation_key="directory")["result"]["value"]
            assert "error" in rpc("jobs.get", {"ref": watch["ref"]})
            inspect = [aw, "mcp", "attach", "--stdio", "--server-socket", socket, origin]
            run([*inspect, "--mcp-alarm", "directory"], ok=False)
            run([*inspect, "--mcp-alarm", "missing"], ok=False)
            run([consumer, "status", socket, origin, "directory"], ok=False)

            work = [*inspect, "--mcp-profile", "work", "--mcp-writes", "none"]
            with mcp_connection(work, root, env) as (request, _, _):
                assert "aw_alarm" not in {t["name"] for t in request("tools/list", {})["result"]["tools"]}
            with mcp_connection([*work, "--mcp-register-alarm"], root, env) as (request, send, _):
                tools = {t["name"]: t for t in request("tools/list", {})["result"]["tools"]}
                assert tools["aw_alarm"]["inputSchema"]["properties"]["wake"]["const"] is False
                assert {"aw_fs_watch", "aw_events_subscribe"}.isdisjoint(tools)
                base = {"turn": parent, "at": later}
                for key, invalid in [("waking", {**base, "wake": True}),
                                     ("foreign", {**base, "turn": f"{origin}-other/t:1"}),
                                     ("missing-parent", {**base, "turn": f"{origin}/t:{int(turn['id']) + 1}"})]:
                    args = {**invalid, "operation_key": key}
                    denied = request("tools/call", {"name": "aw_alarm", "arguments": args})["result"]
                    assert denied["isError"] and lookup(key)["operation"] is None, denied
                    assert "error" in rpc("alarm", invalid, operation_key=key) and lookup(key)["operation"] is None
                due = str(time.time_ns() // 1_000_000 + 7_000)
                selected = submit_losing_reply(send, lookup, "alarm", "deadline", {"turn": parent, "at": due},
                                               ready=lambda registration: "ref" in registration)
            job = selected["ref"]
            assert selected == {"ref": job, "turn": parent, "condition": {"kind": "alarm", "at": due}}
            status = [consumer, "status", socket, origin, "deadline"]
            waiting = json.loads(run(status))
            assert waiting["value"]["job"]["ref"] == job
            assert waiting["value"]["job"]["observation"]["state"] == "waiting", waiting

            with mcp_connection([*inspect, "--mcp-alarm", "deadline"], root, env) as (request, send, receive):
                tools = {t["name"]: t for t in request("tools/list", {})["result"]["tools"]}
                refs = tools["aw_jobs_get"]["inputSchema"]["properties"]["ref"]
                assert {choice["const"] for choice in refs.get("anyOf", [refs]) if "const" in choice} == {job}
                assert {"aw_alarm", "aw_events_read", "aw_jobs_cancel"}.isdisjoint(tools)
                for ref in [sibling["ref"], watch["ref"]]:
                    denied = request("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": ref}})["result"]
                    assert denied["isError"] and denied["structuredContent"]["code"] == "unsupported", denied
                version = waiting["version"]
                wait = {"name": "aw_jobs_get", "arguments": {"ref": job, "after": version, "wait_ms": 15000}}
                pending = send("tools/call", wait)
                recovered = request("tools/call", {"name": "aw_operations_get", "arguments": {"operation_key": "deadline"}})
                assert recovered["result"]["structuredContent"]["operation"]["value"] == selected
                settled = json.loads(run([*status, version]))
                assert receive(pending)["result"]["structuredContent"] == settled
                assert settled["status"] == "snapshot" and settled["version"] != version, settled
                observation = settled["value"]["job"]["observation"]
                assert (observation["kind"], observation["state"]) == ("alarm", "completed"), observation
                final = json.loads(run([*attach, "--attach-snapshot"]))
                assert final["turns"] == [turn] and provider.calls == 1
                wait["arguments"]["after"] = settled["version"]
                pending = send("tools/call", wait)
                assert request("tools/call", {"name": "aw_system_describe", "arguments": {}})["result"]
                reset_view(socket, final["revision"])
                retired = receive(pending)["result"]
                assert retired["isError"] and retired["structuredContent"]["code"] in (
                    "unavailable", "not_found_or_inaccessible"), retired
        finally:
            stop_owner(owner)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--alarm", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-alarm-") as directory, HTTPServer(("127.0.0.1", 0), WatchProvider) as provider:
        provider.calls = 0
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), args.aw.resolve(), args.alarm.resolve(), provider)
        finally:
            provider.shutdown()
    print("stock alarm registered, recovered and observed to completion through Rust and selected MCP")
