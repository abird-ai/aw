"""Recover a settled standalone Agent Input on a read-only Linux owner socket."""
import argparse
from http.server import HTTPServer
import json
from pathlib import Path
import subprocess
import tempfile
import threading
import time

from test_owner_copy import Provider, mcp_connection, owner_env, stop_owner, wait_for_socket


class TextProvider(Provider):
    def tool_call(self, number):
        assert number == 1 and not self.offered, (number, self.offered)


def tool(call, name, **arguments):
    result = call("tools/call", {"name": name, "arguments": arguments})["result"]
    assert not result.get("isError"), result
    return result["structuredContent"]


def exercise(root, aw, observer, provider):
    env = owner_env(root)
    owner_args = ["--state-dir", root / "state", "--workspace-directory", root, "--tools-mode", "off",
                  "--provider-profile", "llama", "--model-id", "fixture",
                  "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]
    key = "review-one"
    with mcp_connection([aw, "mcp", "serve", "--stdio", "--mcp-profile", "work",
                         *owner_args], root, env) as (producer, _, _):
        origin = tool(producer, "aw_system_describe")["origin_agent_ref"]
        # Discard the send response. The queue driver must stay alive until its work settles.
        producer("tools/call", {"name": "aw_agents_send", "arguments": {
            "agent_ref": origin, "text": "Complete this input.", "operation_key": key}})
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            operation = tool(producer, "aw_operations_get", operation_key=key)["operation"]
            if operation and operation["value"]["receipt"]["state"] == "settled":
                break
            time.sleep(.03)
        else:
            raise TimeoutError("standalone Input never settled")

    socket = root / "owner.sock"
    argv = [aw, "agent", "--session-resume", "--server-control", "--server-control-turns",
            "--server-control-writes", "none", "--server-socket", socket, *owner_args]
    with subprocess.Popen(argv, cwd=root, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as owner:
        try:
            wait_for_socket(owner, socket)
            run = json.loads(subprocess.check_output(
                [observer, socket, origin, "--resume-run", key], cwd=root, env=env, timeout=15))
            assert run["operation_ref"] == {"origin_agent_ref": origin, "operation_key": key}, run
            mcp = [aw, "mcp", "attach", "--stdio", "--server-socket", socket, origin]
            with mcp_connection(mcp, root, env) as (read, _, _):
                tools = {t["name"] for t in read("tools/list", {})["result"]["tools"]}
                assert {"aw_agents_send", "aw_jobs_get"}.isdisjoint(tools), tools
                recovered = tool(read, "aw_operations_get", operation_key=key)["operation"]
            assert recovered["method"] == "agents.send" and recovered["value"] == {
                "agent_ref": origin, "receipt": run["submission"]}, recovered
            receipt = run["submission"]
            assert run["agent_ref"] == origin and receipt["state"] == "settled", run
            turn = f"{origin}/t:{receipt['turn_id']}"
            with mcp_connection([*mcp, "--mcp-turn", turn], root, env) as (read, _, _):
                value = tool(read, "aw_jobs_get", ref=turn)["value"]
            assert run["turn"] == value["job"] and run["turn"]["execution_ref"] == turn, run
            observation = run["turn"]["observation"]
            assert observation["status"] == "completed" and observation["result"]["answer"] == "Job started."
            assert run["admitted_harness"] == value["admitted_harness"] == {"status": "unbound"}
            assert provider.calls == 1
        finally:
            stop_owner(owner)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--observer", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-resume-") as directory, HTTPServer(("127.0.0.1", 0), TextProvider) as provider:
        provider.calls = 0
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        try:
            exercise(Path(directory), args.aw.resolve(), args.observer.resolve(), provider)
        finally:
            provider.shutdown()
    print("stock Rust and MCP recovered the settled Input, original Turn and admitted harness on a read-only owner")
