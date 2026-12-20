"""Run the thin editor selection consumer against an original private Linux owner."""
import argparse
from contextlib import contextmanager
from hashlib import sha256
from http.server import HTTPServer
import json
from pathlib import Path
import secrets
import shutil
import subprocess
import tempfile
import threading
import time

from test_owner_copy import native_connection, owner_env, stop_owner, wait_for_socket
from test_responses_input import Responses
from vscode_host import run_vscode


class SelectionProvider(Responses):
    stream_events = True

    def events(self, request):
        server = self.server
        number = server.calls
        assert self.path == "/v1/responses" and request["model"] == "fixture"
        assert not request.get("tools")
        user = [item for item in request["input"] if item.get("role") == "user"][-1]
        assert isinstance(user["content"], str), user
        server.prompts.append(user["content"])
        if number == 3:
            assert user["content"] == "Stream an ordinary answer."
            assert "format" not in request.get("text", {})
            time.sleep(0.4)
            yield {"type": "response.output_text.delta", "delta": "stream-start-" + server.marker}
            # One fixture barrier, not a timing assumption about editor scheduling.
            deadline = time.monotonic() + 20
            while not server.release.exists():
                assert time.monotonic() < deadline, "editor did not observe the first answer chunk"
                time.sleep(0.05)
            yield {"type": "response.output_text.delta", "delta": "\nstream-end-" + server.marker}
            yield {"type": "response.completed", "response": {
                "status": "completed", "usage": {"input_tokens": 7, "output_tokens": 2}}}
            return
        schema = request["text"]["format"]
        assert schema["type"] == "json_schema" and schema["strict"] is True
        assert schema["schema"] == {
            "type": "object", "properties": {
                "replacements": {"type": "array", "items": {"type": "string"}},
                "explanation": {"type": "string"}},
            "required": ["explanation", "replacements"], "additionalProperties": False}
        proposal = json.loads(user["content"].split("\n", 1)[1])
        assert number in (1, 2), number
        texts = (["unsaved-", "helper-"] if number == 1 else ["replacement-", "helper replacement-"])
        assert len(proposal["documents"]) == len(texts)
        for document, path, start in zip(proposal["documents"], ["example.txt", "helper.txt"], texts, strict=True):
            text = start + server.marker
            version = document["version"]
            assert isinstance(version, int) and version > 0
            assert document == {
                "path": path, "version": version, "text": text,
                "sha256": sha256(text.encode()).hexdigest(),
                "range": {"start": {"line": 0, "character": 3},
                          "end": {"line": 0, "character": 3 + len(text)}}}
        assert "disk-only" not in user["content"]
        replacements = (["replacement-" + server.marker + "\nsecond line", "helper replacement-" + server.marker]
                        if number == 1 else ["second replacement-" + server.marker, "second helper-" + server.marker])
        time.sleep(0.5)
        yield {"type": "response.output_text.delta",
               "delta": json.dumps({"replacements": replacements, "explanation": "Replace the selected text."})}
        yield {"type": "response.completed", "response": {
            "status": "completed", "usage": {"input_tokens": 7, "output_tokens": 2}}}



def exercise(root, aw, provider, vscode=None, vscode_args=()):
    env = owner_env(root)
    provider.release = root / "release-conversation"
    workspace = root / "workspace"
    workspace.mkdir()
    sources = [workspace / name for name in ("example.txt", "helper.txt")]
    for source in sources:
        source.write_text("disk-only original\n")
    socket = root / "owner.sock"
    args = [aw, "agent", "--server-socket", socket, "--server-control",
            "--server-control-writes", "none", "--server-control-turns",
            "--state-dir", root / "state", "--workspace-directory", workspace,
            "--tools-mode", "off", "--provider-profile", "openai-responses", "--model-id", "fixture",
            "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1"]

    @contextmanager
    def owner(*extra):
        with subprocess.Popen([*args, *extra], cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as process:
            try:
                wait_for_socket(process, socket)
                yield
            finally:
                stop_owner(process)

    def receipt(key):
        return json.loads(subprocess.check_output(
            [aw, "attach", "--server-socket", socket, "--attach-receipt", key],
            cwd=root, env=env, timeout=15))["receipt"]

    with owner():
        if vscode:
            observed = run_vscode(root, env, workspace, vscode, vscode_args,
                                  settings={"awSelection.executable": str(aw), "awSelection.socket": str(socket)},
                                  test_host="test_host.cjs",
                                  test_env={"AW_IDE_EXECUTABLE": str(aw), "AW_IDE_SOCKET": str(socket),
                                            "AW_IDE_MARKER": provider.marker, "AW_IDE_RELEASE": str(provider.release)})
        else:
            node = shutil.which("node")
            assert node, "Node is required for the editor consumer"
            check = Path(__file__).resolve().parents[1] / "vscode" / "test_selection.cjs"
            observed = json.loads(subprocess.check_output([node, check, aw, socket, provider.marker, provider.release],
                                                          cwd=root, env=env, timeout=90))
        if provider.failure:
            raise provider.failure
        assert provider.calls == 3
        conversation = observed["conversation"]
        original = conversation["request"]["input"]
        assert provider.prompts == [r["input"]["prompt"] for r in observed["requests"]] + [original["prompt"]]
        assert conversation["result"]["turn"]["answer"] == "stream-start-" + provider.marker + "\nstream-end-" + provider.marker
        for request, expected in zip(observed["requests"], observed["receipts"], strict=True):
            original = request["input"]
            assert expected["usage"] == {"model_calls": 1, "input_tokens": 7, "output_tokens": 2,
                                         "calls_without_complete_usage": 0}, expected
            with native_connection(socket) as (_, _, call):
                status = call({"op": "prompt_status", "original": original})
                assert status["found"] and status["turn"]["id"] == expected["turn_id"], status
                changed = {**original, "output_schema": {**original["output_schema"], "title": "Other"}}
                call({"op": "prompt", **changed}, error=409)
        assert provider.calls == 3 and all(source.read_text() == "disk-only original\n" for source in sources)

    with owner("--session-id", observed["receipts"][0]["session_id"]):
        for request, expected in zip(observed["requests"], observed["receipts"], strict=True):
            assert receipt(request["input"]["request_id"]) == expected

        def lookup(request):
            return json.loads(subprocess.check_output(
                [aw, "attach", "--server-socket", socket, "--attach-status"],
                input=json.dumps(request).encode(), cwd=root, env=env, timeout=15))

        request = conversation["request"]
        status = lookup(request)
        assert status["found"] and status["durable"]
        assert status["turn"] == conversation["result"]["turn"]
        assert "session_id" not in status["receipt"] and "branch_id" not in status["receipt"]
        locator = {"version": "v2", "agent_ref": status["agent_ref"], "original": {
            key: value for key, value in request["input"].items() if key not in ("session_id", "branch_id")}}
        assert lookup({"expected_instance": request["expected_instance"], "locator": locator}) == status
        packets = subprocess.check_output(
            [aw, "attach", "--server-socket", socket, "--attach-observe"], input=json.dumps(conversation["request"]).encode(),
            cwd=root, env=env, timeout=15)
        assert [json.loads(line) for line in packets.splitlines()] == [
            {"kind": "result", "value": conversation["result"]}]
    assert provider.calls == 3 and all(source.read_text() == "disk-only original\n" for source in sources)
    print("PASS: two exact multi-file selection reviews, one edit transaction, stale edit refused; "
          "ordinary answer observed live and recovered by exact Input after restart. "
          "Three fixture model calls and zero disk edits.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--vscode", type=Path, help="Optional real VS Code desktop executable (requires Xvfb)")
    parser.add_argument("--vscode-arg", action="append", default=[], help="Additional local desktop runtime flag")
    args = parser.parse_args()
    aw = args.aw.resolve()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), SelectionProvider) as provider:
        provider.calls, provider.failure, provider.marker = 0, None, secrets.token_hex(12)
        provider.prompts = []
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(tmp), aw, provider, args.vscode.resolve() if args.vscode else None, args.vscode_arg)
        finally:
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
