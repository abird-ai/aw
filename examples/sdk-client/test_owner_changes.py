"""Exercise one stock Linux owner's directory change stream through Rust and MCP Inspect."""
import argparse
from contextlib import closing
from http.server import HTTPServer
import json
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import threading

from test_owner_copy import Provider, mcp_connection, owner_env, reset_view, stop_owner, wait_for_socket


class WatchProvider(Provider):
    def tool_call(self, number):
        if number in (1, 2):
            directory = ("watched", "unselected")[number - 1]
            return "fs_watch", {"operation_key": directory, "path": directory, "on": ["create", "rename"]}
        assert number == 3


def exercise(root, aw, consumer, provider):
    source = root / "source"
    watched = source / "watched"
    watched.mkdir(parents=True)
    (source / "unselected").mkdir()
    db_path = root / "index.sqlite"
    env = owner_env(root)
    socket_path = root / "owner.sock"
    server = [aw, "agent", "--server-socket", socket_path, "--server-control", "--server-control-watch-events",
              "--state-dir", root / "state", "--workspace-directory", source, "--tools-root", source,
              "--tools-mode", "read-only", "--tools-allow", "read,fs_watch", "--provider-profile", "llama",
              "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1", "--model-id", "fixture"]
    attach = [aw, "attach", "--server-socket", socket_path]

    def run(args, data=b"", ok=True):
        proc = subprocess.run(args, input=data, capture_output=True, timeout=20, cwd=source, env=env)
        assert (proc.returncode == 0) == ok, (args, proc.stdout, proc.stderr)
        return proc.stdout

    def saved():
        with closing(sqlite3.connect(db_path)) as db:
            checkpoint, = db.execute("SELECT checkpoint FROM aw_watch WHERE id=1").fetchone()
            dirty = dict(db.execute("SELECT path, at_checkpoint FROM aw_dirty"))
        return checkpoint, dirty

    with subprocess.Popen(server, cwd=source, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
        try:
            wait_for_socket(owner, socket_path)
            origin = run(attach + ["--attach-control-origin"]).decode().strip()
            bridge = attach + ["--attach-control-stdio", origin]
            index = [consumer, db_path, "stock-owner", origin, "watched", "--", *bridge]
            run(attach + ["--attach-send", "Register both directory watches."])
            snapshot = json.loads(run(attach + ["--attach-snapshot"]))
            turn, = snapshot["turns"]

            def rpc(method, params):
                frame = {"v": 2, "id": "watch-fixture", "method": method, "params": params}
                hello, reply = map(json.loads, run(bridge, json.dumps(frame).encode() + b"\n").splitlines())
                assert hello["type"] == "hello" and reply["id"] == frame["id"]
                return reply

            def stream(key):
                reply = rpc("operations.get", {"operation_key": key})
                receipt = reply["result"]["value"]["operation"]
                assert receipt and receipt["method"] == "fs.watch", reply
                assert receipt["value"]["turn"] == f"{origin}/t:{turn['id']}"
                return receipt["value"]["stream"]

            selected, other = stream("watched"), stream("unselected")
            assert selected["subject"] != other["subject"]
            subject = selected["subject"]
            wildcard = subject.removesuffix(".e:changed") + ".e:*"
            guessed = subject.rsplit(".j:", 1)[0] + ".j:src_" + "0" * 32 + ".e:changed"
            for pattern, code in [(wildcard, "unsupported"), (guessed, "not_found_or_inaccessible")]:
                denied = rpc("events.read", {"subject": pattern, "after": "now"})["error"]
                assert (denied["code"], denied["effect_state"]) == (code, "not_started"), denied
            stale = rpc("events.read", {"subject": subject, "after": other["after"]})["result"]["value"]
            assert stale == {"status": "checkpoint_stale"}, stale
            run(index)
            checkpoint, dirty = saved()
            assert dirty == {".": selected["after"]}, dirty
            inspect = [aw, "mcp", "attach", "--stdio", "--server-socket", socket_path, origin]

            def read_args(subject, after, wait_ms=0):
                return {"name": "aw_events_read", "arguments": {"subject": subject, "after": after,
                                                                "wait_ms": wait_ms}}

            with mcp_connection(inspect, root, env) as (request, _, _):
                tools = request("tools/list", {})["result"]["tools"]
                assert "aw_events_read" not in [tool["name"] for tool in tools]
                refused = request("tools/call", read_args(subject, checkpoint))
                assert refused["error"]["code"] == -32602, refused

            run(inspect + ["--mcp-watch", "missing"], ok=False)
            with mcp_connection(inspect + ["--mcp-watch", "watched"], root, env) as (request, send, receive):
                tools = {t["name"]: t for t in request("tools/list", {})["result"]["tools"]}
                schema = tools["aw_events_read"]["inputSchema"]["properties"]["subject"]
                assert schema["const"] == subject
                refused = request("tools/call", read_args(other["subject"], other["after"]))["result"]
                error = refused["structuredContent"]
                assert refused["isError"] and (error["code"], error["effect_state"]) == ("unsupported", "not_started"), refused

                pending = send("tools/call", read_args(subject, checkpoint, 15000))
                # Another request on the same MCP stream must complete before the change.
                lookup = request("tools/call", {"name": "aw_operations_get", "arguments": {"operation_key": "watched"}})
                assert lookup["result"]["structuredContent"]["operation"]["value"]["stream"] == selected
                (watched / "entry").touch()
                first = receive(pending)["result"]["structuredContent"]
                event, = first["events"]
                assert event["subject"] == subject and event["data"] == {"kind": "create", "path": "entry"}
                run(index)
                committed, paths = saved()
                assert paths == {**dirty, "entry": committed}

                # Both Rust invocations are now disconnected. The original watcher keeps running.
                (watched / "entry").rename(watched / "moved")
                args = read_args(subject, committed, 5000)
                second = request("tools/call", args)["result"]["structuredContent"]
                event, = second["events"]
                assert event["subject"] == subject
                assert event["data"] == {"kind": "rename", "from": "entry", "to": "moved"}, second
                # Independent readers can receive different opaque tokens at the same position.
                replay = request("tools/call", read_args(subject, first["next"]))["result"]["structuredContent"]
                assert replay["events"] == second["events"]
                run(index)
                committed, paths = saved()
                assert paths == {**dirty, "entry": committed, "moved": committed}
                assert run(index).decode().strip() == "no matching changes on this page"
                expected = saved()
                assert expected[1] == paths
                tail = request("tools/call", read_args(subject, expected[0]))["result"]["structuredContent"]
                assert tail["status"] == "page" and not tail["events"]

                pending = send("tools/call", read_args(subject, expected[0], 15000))
                assert request("tools/call", {"name": "aw_system_describe", "arguments": {}})["result"]
                reset_view(socket_path, snapshot["revision"])
                fenced = receive(pending)["result"]
                result = fenced["structuredContent"]
                assert result == {"status": "authorization_unavailable"} or (
                    fenced.get("isError") and result["code"] == "unavailable"
                ), fenced
                refused = request("tools/call", args)["result"]
                assert refused["isError"] and refused["structuredContent"]["code"] == "unavailable", refused
            run(index, ok=False)
            assert saved() == expected and provider.calls == 3
        finally:
            stop_owner(owner)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--changes", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-index-") as directory, HTTPServer(("127.0.0.1", 0), WatchProvider) as provider:
        provider.calls = 0
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), args.aw.resolve(), args.changes.resolve(), provider)
        finally:
            provider.shutdown()
    print("stock watch replay: SQLite resume, scoped MCP Inspect, concurrent lookup and stale attachment verified")
