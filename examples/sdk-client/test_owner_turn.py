"""Discover, observe and cancel exact foreground Turns through stock Rust and MCP attachments."""
import argparse
from contextlib import contextmanager, ExitStack
from http.server import HTTPServer
import json
from pathlib import Path
import subprocess
import tempfile
import threading

from test_owner_copy import Provider, mcp_connection, owner_env, reset_view, stop_owner, submit_losing_reply, wait_for_socket


class TurnProvider(Provider):
    def tool_call(self, number):
        assert not self.offered, self.offered
        if number in self.server.gates:
            entered, release = self.server.gates[number]
            entered.set()
            assert release.wait(30), f"timed out waiting to release request {number}"

    def do_POST(self):
        try:
            super().do_POST()
        except (BrokenPipeError, ConnectionResetError):
            # Cancellation interrupts the caller while the fixture is still parked.
            if self.server.calls not in self.server.gates:
                raise


def exercise(root, aw, consumer, provider):
    env = owner_env(root)
    socket = root / "owner.sock"
    attach = [aw, "attach", "--server-socket", socket]
    server = [aw, "agent", "--server-control", "--server-control-agent", "--server-control-turns",
              "--server-socket", socket, "--state-dir", root / "state", "--workspace-directory", root,
              "--tools-mode", "off", "--provider-profile", "llama", "--model-id", "fixture",
              "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]

    def run(argv, *, data=b"", ok=True):
        proc = subprocess.run(argv, cwd=root, env=env, input=data, capture_output=True, timeout=15)
        assert (proc.returncode == 0) == ok, (argv, proc.stdout, proc.stderr)
        return proc.stdout

    def get(ref, **options):
        return {"name": "aw_jobs_get", "arguments": {"ref": ref, **options}}

    def rust(ref, *args):
        return json.loads(run([consumer, socket, ref, *args]))

    def active_turn(snapshot, origin):
        assert snapshot["status"] == "snapshot" and snapshot["value"]["kind"] == "agent", snapshot
        agent = snapshot["value"]["agent"]
        assert agent["agent_ref"] == origin, agent
        turn_id = agent.get("active_turn")
        return f"{origin}/t:{turn_id}" if turn_id is not None else None

    @contextmanager
    def owner_profile(writes, *session):
        argv = [*server, "--server-control-writes", writes, *session]
        with subprocess.Popen(argv, cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
            try:
                wait_for_socket(owner, socket)
                yield run([*attach, "--attach-control-origin"]).decode().strip()
            finally:
                stop_owner(owner)

    @contextmanager
    def parked(number, prompt):
        entered, release = provider.gates[number]
        with subprocess.Popen([*attach, "--attach-send", prompt], cwd=root, env=env,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
            try:
                assert entered.wait(10), f"provider never received request {number}"
                yield process, release
            finally:
                release.set()
                try:
                    process.communicate(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
                    raise

    def finish(process, code):
        out, err = process.communicate(timeout=8)
        assert process.returncode == code, (process.returncode, out, err)

    with owner_profile("none") as origin:
        view = json.loads(run([*attach, "--attach-snapshot"]))
        prompt = json.dumps({"expected_instance": view["instance"], "locator": {
            "version": "v2", "agent_ref": origin, "original": {
                "request_id": "first-turn", "expected_revision": view["revision"],
                "prompt": "Record a first Turn.", "account_id": view["identity"]["account_id"],
                "model": view["identity"]["model"]}}}).encode()
        run([*attach, "--attach-submit"], data=prompt)  # Discard the acceptance reply.
        last = json.loads(run([*attach, "--attach-observe"], data=prompt).splitlines()[-1])
        assert last["kind"] == "result" and last["value"]["agent_ref"] == origin, last
        first = last["value"]["turn"]
        sibling = f"{origin}/t:{first['id']}"
        mcp = [aw, "mcp", "attach", "--stdio", "--server-socket", socket, origin]
        run([*mcp, "--mcp-turn-history"], ok=False)
        run([consumer, socket, origin, "--turn-history", "1"], ok=False)
        inspect = [*mcp, "--mcp-turn"]
        run([*inspect, f"{origin}-other/t:1"], ok=False)
        run([*inspect, f"{origin}/t:{int(first['id']) + 100}"], ok=False)
        with ExitStack() as scenario:
            agent, send_agent, receive_agent = scenario.enter_context(
                mcp_connection([*mcp, "--mcp-observe-agent"], root, env, expect_resources=True))
            catalog = agent("resources/list", {})["result"]["resources"]
            resource, = catalog
            assert resource["uri"] == "aw://origin/job" and resource["mimeType"] == "application/json", catalog
            assert "error" in agent("resources/read", {"uri": "aw://origin/agent"})
            other = agent("tools/call", get(f"{origin}-other"))["result"]
            assert other["isError"] and other["structuredContent"]["code"] == "unsupported", other
            idle = rust(origin)
            assert active_turn(idle, origin) is None and rust(origin, "--active-turn") is None
            assert agent("tools/call", get(origin))["result"]["structuredContent"] == idle
            waiting = send_agent("tools/call", get(origin, after=idle["version"], wait_ms=15000))
            assert agent("tools/call", {"name": "aw_system_describe", "arguments": {}})["result"]
            submit, release = scenario.enter_context(parked(2, "Wait for a reader."))
            changed = receive_agent(waiting)["result"]["structuredContent"]
            # The first Agent revision can precede Turn admission. The provider
            # is now parked, so a single conditional reread must see the Turn.
            assert changed["version"] != idle["version"], changed
            admitted = changed
            if active_turn(changed, origin) is None:
                admitted = agent("tools/call", get(origin, after=changed["version"]))["result"]["structuredContent"]
            contents, = agent("resources/read", {"uri": resource["uri"]})["result"]["contents"]
            assert contents["uri"] == resource["uri"] and json.loads(contents["text"]) == admitted, contents
            turn = active_turn(admitted, origin)
            assert turn and turn != sibling and rust(origin, "--active-turn") == turn, admitted
            assert rust(origin, admitted["version"]) == {"status": "unchanged", "version": admitted["version"]}
            observe = [consumer, socket, turn]
            running = rust(turn)
            body = running["value"]
            assert body["kind"] == "turn" and body["job"]["execution_ref"] == turn, running
            assert body["job"]["observation"]["status"] == "running", running
            assert body["admitted_harness"] == {"status": "unbound"}, running
            run([*observe, "--cancel", "socket-read-only"], ok=False)
            with mcp_connection([*inspect, turn], root, env) as (call, send, receive):
                tools = {t["name"]: t for t in call("tools/list", {})["result"]["tools"]}
                assert {"aw_jobs_cancel", "aw_jobs_send", "aw_alarm", "aw_fs_watch"}.isdisjoint(tools)
                refs = tools["aw_jobs_get"]["inputSchema"]["properties"]["ref"]
                assert {c["const"] for c in refs.get("anyOf", [refs]) if "const" in c} == {turn}

                denied = call("tools/call", get(sibling))["result"]
                assert denied["isError"] and denied["structuredContent"]["code"] == "unsupported", denied
                assert call("tools/call", get(turn))["result"]["structuredContent"] == running
                waiting = send("tools/call", get(turn, after=running["version"], wait_ms=15000))
                settling = send_agent("tools/call", get(origin, after=admitted["version"], wait_ms=15000))
                release.set()
                finish(submit, 0)
                changed = receive(waiting)["result"]["structuredContent"]
                assert changed["status"] == "snapshot" and changed["version"] != running["version"], changed
                settled = receive_agent(settling)["result"]["structuredContent"]
                assert active_turn(settled, origin) is None and rust(origin, "--active-turn") is None, settled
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
                agent_wait = send_agent("tools/call", get(origin, after=settled["version"], wait_ms=15000))
                describe = {"name": "aw_system_describe", "arguments": {}}
                assert call("tools/call", describe)["result"] and agent("tools/call", describe)["result"]
                reset_view(socket, final["revision"])
                for retired in (receive(waiting)["result"], receive_agent(agent_wait)["result"]):
                    assert retired["isError"] and retired["structuredContent"]["code"] in (
                        "unavailable", "not_found_or_inaccessible"), retired
                assert "error" in agent("resources/read", {"uri": resource["uri"]})
            run(observe, ok=False)
            assert provider.calls == 2

        next_session = json.loads(run([*attach, "--attach-snapshot"]))["saved"]["session_id"]

    with owner_profile("jobs.cancel", "--server-control-turn-history", "--session-id", next_session) as origin:
        # The original locator survives a cold restart on a different active Agent.
        assert origin != last["value"]["agent_ref"]
        assert json.loads(run([*attach, "--attach-status"], data=prompt)) == last["value"]
        inspect = [aw, "mcp", "attach", "--stdio", "--server-socket", socket, origin]
        work = [*inspect, "--mcp-profile", "work", "--mcp-writes", "jobs.cancel"]

        def cancel(turn, key):
            return {"name": "aw_jobs_cancel", "arguments": {"ref": turn, "operation_key": key}}

        def lookup(request, key):
            args = {"name": "aw_operations_get", "arguments": {"operation_key": key}}
            return request("tools/call", args)["result"]["structuredContent"]

        with parked(3, "Hold the first foreground Turn.") as (submit, _):
            first = rust(origin, "--active-turn")
            assert first
            initial = rust(first)
            assert initial["value"]["job"]["observation"]["status"] == "running", initial
            pending = json.loads(run([*attach, "--attach-snapshot"]))["pending"]
            assert f"{origin}/t:{pending['run_id']}" != first, pending
            with mcp_connection([*inspect, "--mcp-turn", first], root, env) as (read, _, _):
                assert read("tools/call", cancel(first, "inspect-only"))["error"]["code"] == -32602
                assert lookup(read, "inspect-only")["operation"] is None
                with mcp_connection([*work, "--mcp-observe-agent"], root, env) as (request, _, _):
                    discovered = request("tools/call", get(origin))["result"]["structuredContent"]
                    assert active_turn(discovered, origin) == first, discovered
                    unselected = request("tools/call", get(first))["result"]
                    assert unselected["isError"] and unselected["structuredContent"]["code"] == "unsupported", unselected
                    tools = request("tools/list", {})["result"]["tools"]
                    assert "aw_jobs_cancel" not in {t["name"] for t in tools}
                    assert request("tools/call", cancel(first, "unselected"))["error"]["code"] == -32602
                    assert lookup(read, "unselected")["operation"] is None
                with mcp_connection([*work, "--mcp-turn", first], root, env) as (request, send, _):
                    catalog = {t["name"]: t for t in request("tools/list", {})["result"]["tools"]}
                    refs = catalog["aw_jobs_cancel"]["inputSchema"]["properties"]["ref"]
                    assert {c["const"] for c in refs.get("anyOf", [refs]) if "const" in c} == {first}
                    compare = cancel(first, "stale-revision")
                    compare["arguments"]["expected_revision"] = "999999"
                    stale = request("tools/call", compare)["result"]
                    assert stale["isError"] and stale["structuredContent"]["code"] == "conflict", stale
                    assert lookup(read, "stale-revision")["operation"] is None
                    receipt = submit_losing_reply(send, lambda key: lookup(read, key), "jobs.cancel", "first-stop", {"ref": first})
                assert receipt["state"] == "applied" and receipt["ref"] == first, receipt
                assert rust(first, "--receipt", "first-stop") == receipt
                finish(submit, 130)
                final = rust(first, initial["version"], "5000")
                assert final["status"] == "snapshot" and final["value"]["job"]["observation"]["status"] == "cancelled", final
                compared = read("tools/call", get(first, after=initial["version"]))["result"]["structuredContent"]
                assert compared == final

        with parked(4, "Complete this successor normally.") as (submit, release):
            second = rust(origin, "--active-turn")
            assert second and second != first
            before = rust(second)
            assert before["value"]["job"]["observation"]["status"] == "running", before
            assert rust(first, "--cancel", "first-stop") == receipt
            # A fresh late request on the old Turn must leave the running successor alone.
            with mcp_connection([*work, "--mcp-turn", first], root, env) as (request, _, _):
                late = request("tools/call", cancel(first, "too-late"))["result"]
                assert late["isError"] and late["structuredContent"]["effect_state"] == "not_started", late
                wrong = request("tools/call", cancel(second, "wrong-target"))["result"]
                assert wrong["isError"] and wrong["structuredContent"]["code"] == "unsupported", wrong
                assert lookup(request, "too-late")["operation"] is None
                assert lookup(request, "wrong-target")["operation"] is None
            run([consumer, socket, second, "--receipt", "first-stop"], ok=False)
            release.set()
            finish(submit, 0)
            completed = rust(second, before["version"])
            observation = completed["value"]["job"]["observation"]
            assert observation["status"] == "completed" and observation["result"]["answer"] == "Job started.", observation

        # The consumer finishes the first page and exits before applying the second.
        output = run([consumer, socket, origin, "--turn-history", "1", "--max-pages", "2"])
        page, unprocessed = map(json.loads, output.splitlines())
        assert page["agent"] == origin and page["turns"] == [second] and page["after"] is None, page
        assert unprocessed["turns"] == [first] and unprocessed["after"] == page["next_cursor"], unprocessed
        checkpoint = root / "processed-turns.cursor"
        checkpoint.write_text(page["next_cursor"])

        def list_turns(ref, limit, **args):
            return {"name": "aw_jobs_list", "arguments": {"scope": "turns", "ref": ref, "limit": limit, **args}}

        with parked(5, "Hold a Turn for the Rust client.") as (submit, _):
            third = rust(origin, "--active-turn")
            assert third and third not in (first, second)
            before = rust(third)
            applied = rust(third, "--cancel", "rust-stop")
            assert applied["ref"] == third and applied["state"] == "applied", applied
            finish(submit, 130)
            assert rust(third, "--receipt", "rust-stop") == applied
            after = rust(third, before["version"])
            assert after["value"]["job"]["observation"]["status"] == "cancelled", after

        with mcp_connection([*inspect, "--mcp-turn-history"], root, env) as (read, _, _):
            tools = {t["name"] for t in read("tools/list", {})["result"]["tools"]}
            assert "aw_jobs_list" in tools and {"aw_jobs_get", "aw_jobs_cancel"}.isdisjoint(tools), tools
            children = {"name": "aw_jobs_list", "arguments": {"ref": second, "limit": 1}}
            for outside in (list_turns(origin + "-other", 1), children):
                denied = read("tools/call", outside)["result"]
                assert denied["isError"] and denied["structuredContent"]["code"] == "unsupported", denied
            cursor = checkpoint.read_text()
            resumed = rust(origin, "--turn-history", "8", cursor, "--max-pages", "2")
            assert resumed["turns"] == [first] and resumed["after"] == cursor and resumed["next_cursor"] is None, resumed
            assert read("tools/call", list_turns(origin, 8, cursor=cursor))["result"]["structuredContent"] == resumed
            current = read("tools/call", list_turns(origin, 8))["result"]["structuredContent"]
            assert current["turns"] == [third, second, first], current
        recovered = current["turns"][1]
        with mcp_connection([*inspect, "--mcp-turn", recovered], root, env) as (read, _, _):
            assert "aw_jobs_list" not in {t["name"] for t in read("tools/list", {})["result"]["tools"]}
            observed = read("tools/call", get(recovered))["result"]["structuredContent"]
            assert observed["value"]["job"]["observation"]["result"]["answer"] == "Job started.", observed
    with owner_profile("none", "--server-control-turn-history", "--session-id", next_session) as reopened:
        assert reopened == origin and rust(origin, "--active-turn") is None
        run([consumer, socket, origin, "--turn-history", "8", cursor], ok=False)
        assert rust(origin, "--turn-history", "8")["turns"] == [third, second, first]
        assert rust(first, "--receipt", "first-stop") == receipt
        assert rust(third, "--receipt", "rust-stop") == applied
        with mcp_connection([*inspect, "--mcp-turn", third], root, env) as (read, _, _):
            for key, original in (("first-stop", receipt), ("rust-stop", applied)):
                assert lookup(read, key)["operation"]["value"] == original
        assert provider.calls == 5


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--observer", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-turn-") as directory, HTTPServer(("127.0.0.1", 0), TurnProvider) as provider:
        provider.calls = 0
        provider.gates = {n: (threading.Event(), threading.Event()) for n in range(2, 6)}
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), args.aw.resolve(), args.observer.resolve(), provider)
        finally:
            provider.shutdown()
    print("stock Rust and MCP discovered active and missed Turns, resumed a fixed history page, and preserved exact cancellation custody")
