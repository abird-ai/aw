"""Register and replay directory watches on a stock Linux owner through Rust and MCP."""
import argparse
from contextlib import closing
from http.server import HTTPServer
import json
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import threading

from test_owner_copy import Provider, mcp_connection, owner_env, reset_view, stop_owner, submit_losing_reply, wait_for_socket


class WatchProvider(Provider):
    def tool_call(self, number):
        assert number == 1 and self.offered == {"read"}, self.offered


def exercise(root, aw, consumer, provider):
    source = root / "source"
    watched = source / "watched"
    watched.mkdir(parents=True)
    (source / "unselected").mkdir()
    db_path = root / "index.sqlite"
    env = owner_env(root)
    socket_path = root / "owner.sock"
    server = [aw, "agent", "--server-socket", socket_path, "--server-control", "--server-control-watch-events",
              "--server-control-register-watch", "--state-dir", root / "state",
              "--workspace-directory", source, "--tools-root", source,
              "--tools-mode", "read-only", "--tools-allow", "read", "--provider-profile", "llama",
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
            run(attach + ["--attach-send", "Start the indexing session."])
            snapshot = json.loads(run(attach + ["--attach-snapshot"]))
            turn, = snapshot["turns"]
            parent = f"{origin}/t:{turn['id']}"

            def rpc(method, params, **extra):
                frame = {"v": 2, "id": "watch-fixture", "method": method, "params": params, **extra}
                hello, reply = map(json.loads, run(bridge, json.dumps(frame).encode() + b"\n").splitlines())
                assert hello["type"] == "hello" and reply["id"] == frame["id"]
                return reply

            def lookup(key):
                return rpc("operations.get", {"operation_key": key})["result"]["value"]

            register = [consumer, "--register", socket_path, parent, "unselected", "unselected"]
            rust_registration = json.loads(run(register))
            assert rust_registration == lookup("unselected")["operation"]["value"]
            assert rust_registration["turn"] == parent and rust_registration["condition"]["recursive"]
            assert json.loads(run(register)) == rust_registration
            other = rust_registration["stream"]
            (source / "unselected" / "rust").touch()
            changes = rpc("events.read", {"subject": other["subject"], "after": other["after"], "wait_ms": 5000})
            assert {"kind": "create", "path": "rust"} in [e["data"] for e in changes["result"]["value"]["events"]]

            spec = {"turn": parent, "path": "watched", "on": ["create", "rename"]}
            for key, params in [("with-wake", {**spec, "wake": True}),
                                ("one-shot", {"turn": parent, "path": "file", "until": "present"}),
                                ("missing-parent", {**spec, "turn": f"{origin}/t:{int(turn['id']) + 1}"})]:
                denied = rpc("fs.watch", params, operation_key=key)
                assert "error" in denied and lookup(key)["operation"] is None, denied

            inspect = [aw, "mcp", "attach", "--stdio", "--server-socket", socket_path, origin]
            work = [*inspect, "--mcp-profile", "work", "--mcp-writes", "none"]
            with mcp_connection(work, root, env) as (request, _, _):
                tools = {t["name"] for t in request("tools/list", {})["result"]["tools"]}
                assert "aw_fs_watch" not in tools
            with mcp_connection(work + ["--mcp-register-watch"], root, env) as (request, send, _):
                tools = {t["name"] for t in request("tools/list", {})["result"]["tools"]}
                assert "aw_fs_watch" in tools and "aw_events_read" not in tools
                foreign = {**spec, "turn": f"{origin}-other/t:1", "operation_key": "foreign"}
                refused = request("tools/call", {"name": "aw_fs_watch", "arguments": foreign})["result"]
                assert refused["isError"] and refused["structuredContent"]["code"] == "unsupported", refused
                assert lookup("foreign")["operation"] is None
                lost = submit_losing_reply(send, lookup, "fs.watch", "watched", spec,
                                          ready=lambda receipt: "stream" in receipt)
            assert lost["turn"] == parent
            replay = rpc("fs.watch", spec, operation_key="watched")["result"]["value"]
            assert replay == lost  # Same source Job and registration checkpoint after a lost MCP reply.
            selected = lost["stream"]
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

            def read_args(subject, after, wait_ms=0):
                return {"name": "aw_events_read", "arguments": {"subject": subject, "after": after,
                                                                "wait_ms": wait_ms}}

            with mcp_connection(inspect, root, env) as (request, _, _):
                tools = request("tools/list", {})["result"]["tools"]
                assert {"aw_fs_watch", "aw_events_read"}.isdisjoint(t["name"] for t in tools)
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
                receipt = request("tools/call", {"name": "aw_operations_get", "arguments": {"operation_key": "watched"}})
                assert receipt["result"]["structuredContent"]["operation"]["value"]["stream"] == selected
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
            assert saved() == expected and provider.calls == 1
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
    print("stock directory watches: Rust and MCP Work registration, lost-reply recovery, SQLite resume and scoped Inspect verified")
