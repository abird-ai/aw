"""Register, subscribe, replay and retire directory watches on a stock Linux owner through Rust and MCP."""
import argparse
from contextlib import closing
from http.server import HTTPServer
import json
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import threading
import time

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
              "--server-control-register-watch", "--server-control-writes", "jobs.cancel,events.subscribe",
              "--state-dir", root / "state", "--workspace-directory", source, "--tools-root", source,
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

    def delivered(source_ref):
        # Read only the stock recipient's immutable EventInput evidence; the application uses events.read.
        location = (root / "state" / "sessions.sqlite3").as_uri() + "?mode=ro"
        with closing(sqlite3.connect(location, uri=True)) as db:
            return db.execute(
                "SELECT event_id, recipient_ref, subscription_subject, subscription_generation, data_json "
                "FROM agent_event_inputs WHERE source_ref=? ORDER BY event_position", (source_ref,),
            ).fetchall()

    def await_marker(source_ref, event, origin, generation):
        expected = [(event["id"], origin, event["subject"], int(generation), None)]
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            if delivered(source_ref) == expected:
                return expected
            time.sleep(.025)
        raise AssertionError((delivered(source_ref), expected))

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
                assert {"aw_fs_watch", "aw_events_subscribe"}.isdisjoint(tools)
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
                assert {"aw_fs_watch", "aw_events_read", "aw_events_subscribe"}.isdisjoint(t["name"] for t in tools)
                refused = request("tools/call", read_args(subject, checkpoint))
                assert refused["error"]["code"] == -32602, refused

            run(inspect + ["--mcp-watch", "missing"], ok=False)
            with mcp_connection(inspect + ["--mcp-watch", "watched"], root, env) as (request, send, receive):
                tools = {t["name"]: t for t in request("tools/list", {})["result"]["tools"]}
                schema = tools["aw_events_read"]["inputSchema"]["properties"]["subject"]
                assert schema["const"] == subject and {"aw_jobs_cancel", "aw_events_subscribe"}.isdisjoint(tools)
                refused = request("tools/call", read_args(other["subject"], other["after"]))["result"]
                error = refused["structuredContent"]
                assert refused["isError"] and (error["code"], error["effect_state"]) == ("unsupported", "not_started"), refused

                subscribe = {"subject": subject, "recipient_ref": origin, "enabled": True}
                work_delivery = [*inspect, "--mcp-profile", "work", "--mcp-writes", "events.subscribe",
                                 "--mcp-watch", "watched"]
                with mcp_connection(work_delivery, root, env) as (work_call, work_send, _):
                    catalog = {t["name"]: t for t in work_call("tools/list", {})["result"]["tools"]}
                    selected_scope = catalog["aw_events_subscribe"]["inputSchema"]["properties"]
                    assert selected_scope["subject"]["const"] == subject
                    assert selected_scope["recipient_ref"]["const"] == origin and "aw_jobs_cancel" not in catalog
                    for outside in ({"subject": other["subject"]}, {"recipient_ref": origin + "-other"}):
                        args = {**subscribe, **outside, "operation_key": "outside-delivery"}
                        denied = work_call("tools/call", {"name": "aw_events_subscribe", "arguments": args})["result"]
                        assert denied["isError"] and denied["structuredContent"]["code"] == "unsupported", denied
                    assert lookup("outside-delivery")["operation"] is None
                    enabled = submit_losing_reply(work_send, lookup, "events.subscribe", "enable-watched", subscribe,
                                                  ready=lambda receipt: receipt["changed"])
                assert enabled["subscription"] == subscribe and int(enabled["generation"]) > 0, enabled
                delivery = [consumer, "--delivery", socket_path, origin, "watched"]
                replay_enable = json.loads(run([*delivery, "enable", "enable-watched"]))
                assert replay_enable["disposition"] == "applied" and replay_enable["value"] == enabled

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

                original_input = await_marker(lost["ref"], event, origin, enabled["generation"])
                withdrawn = json.loads(run([*delivery, "disable", "withdraw-watched"]))
                assert withdrawn["disposition"] == "applied"
                assert withdrawn["value"] == {
                    "subscription": {**subscribe, "enabled": False}, "changed": True, "generation": enabled["generation"],
                }
                assert lookup("withdraw-watched")["operation"]["value"] == withdrawn["value"]
                # Recovering the original enable after withdrawal must not re-arm the old generation.
                assert json.loads(run([*delivery, "enable", "enable-watched"])) == replay_enable

                # Both Rust invocations are now disconnected. The original watcher keeps running.
                (watched / "entry").rename(watched / "moved")
                args = read_args(subject, committed, 5000)
                second = request("tools/call", args)["result"]["structuredContent"]
                event, = second["events"]
                assert event["subject"] == subject
                assert event["data"] == {"kind": "rename", "from": "entry", "to": "moved"}, second
                job, other_job = lost["ref"], rust_registration["ref"]

                def status(ref, *after):
                    return json.loads(run([consumer, "--status", socket_path, ref, *after]))

                waiting = status(job)
                assert waiting["value"]["job"]["ref"] == job
                assert waiting["value"]["job"]["observation"]["state"] == "waiting", waiting
                assert status(job, waiting["version"])["status"] == "unchanged"
                wait = {"ref": job, "after": waiting["version"], "wait_ms": 15000}
                pending = send("tools/call", {"name": "aw_jobs_get", "arguments": wait})
                cancel = [*inspect, "--mcp-profile", "work", "--mcp-writes", "jobs.cancel", "--mcp-watch", "watched"]
                with mcp_connection(cancel, root, env) as (work_call, work_send, _):
                    for method in ("aw_jobs_get", "aw_jobs_cancel"):
                        outside = {"ref": other_job}
                        if method == "aw_jobs_cancel":
                            outside["operation_key"] = "outside-watch"
                        denied = work_call("tools/call", {"name": method, "arguments": outside})["result"]
                        assert denied["isError"] and denied["structuredContent"]["code"] == "unsupported", denied
                    assert lookup("outside-watch")["operation"] is None
                    accepted = submit_losing_reply(work_send, lookup, "jobs.cancel", "stop-watched", {"ref": job})
                assert accepted["ref"] == job and accepted["state"] == "applied"
                changed = receive(pending)["result"]["structuredContent"]
                assert changed["status"] == "snapshot" and changed["version"] != waiting["version"], changed
                assert changed["value"]["job"]["observation"]["state"] == "cancelled", changed
                assert status(job, waiting["version"]) == changed
                run([*delivery, "enable", "retired-delivery"], ok=False)
                assert lookup("retired-delivery")["operation"] is None

                # The other watch still records changes. The retired watch retains only its old history.
                baseline = rpc("events.read", {"subject": other["subject"], "after": "now"})["result"]["value"]["next"]
                once = json.loads(run([consumer, "--delivery", socket_path, origin, "unselected", "once", "once-other"]))
                assert once["value"]["subscription"]["once"] and once["value"]["changed"]
                (watched / "after-stop").touch()
                # Publish one directory entry at a time, with no open/write on the watched name.
                fixture_file = root / "outside-watch"
                fixture_file.touch()
                (source / "unselected" / "still-running").hardlink_to(fixture_file)
                active = rpc("events.read", {"subject": other["subject"], "after": baseline, "wait_ms": 5000})
                event, = active["result"]["value"]["events"]
                assert event["data"] == {"kind": "create", "path": "still-running"}
                other_input = await_marker(other_job, event, origin, once["value"]["generation"])
                (source / "unselected" / "after-once").hardlink_to(fixture_file)
                tail = rpc("events.read", {"subject": other["subject"], "after": active["result"]["value"]["next"],
                                           "wait_ms": 5000})["result"]["value"]
                assert any(e["data"] == {"kind": "create", "path": "after-once"} for e in tail["events"])
                stopped = json.loads(run([consumer, "--cancel", socket_path, other_job, "stop-other"]))
                assert stopped == lookup("stop-other")["operation"]["value"] and stopped["state"] == "applied"
                assert status(other_job)["value"]["job"]["observation"]["state"] == "cancelled"

                # The disconnected Rust consumer has yet to read the rename. Both endpoints can still replay it.
                replay = request("tools/call", read_args(subject, first["next"]))["result"]["structuredContent"]
                assert replay["events"] == second["events"]
                run(index)
                committed, paths = saved()
                assert paths == {**dirty, "entry": committed, "moved": committed}
                assert run(index).decode().strip() == "no matching changes on this page"
                assert delivered(job) == original_input and delivered(other_job) == other_input
                expected = saved()
                assert expected[1] == paths
                tail = request("tools/call", read_args(subject, expected[0]))["result"]["structuredContent"]
                assert tail["status"] == "page" and not tail["events"]

                # Reattach to the settled watch, then retire both its status and replay readers.
                with mcp_connection(inspect + ["--mcp-watch", "watched"], root, env) as (check, watch, finish):
                    after = {"ref": job, "after": changed["version"], "wait_ms": 15000}
                    pending_status = watch("tools/call", {"name": "aw_jobs_get", "arguments": after})
                    assert check("tools/call", {"name": "aw_system_describe", "arguments": {}})["result"]
                    pending = send("tools/call", read_args(subject, expected[0], 15000))
                    assert request("tools/call", {"name": "aw_system_describe", "arguments": {}})["result"]
                    reset_view(socket_path, snapshot["revision"])
                    hidden = finish(pending_status)["result"]
                    assert hidden["isError"] and hidden["structuredContent"]["code"] in (
                        "unavailable", "not_found_or_inaccessible"), hidden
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
    print("stock directory watches: registration, selected delivery, receipt recovery, withdrawal, conditional status and retained SQLite/MCP replay verified")
