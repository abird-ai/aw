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


class SelectionProvider(Responses):
    def events(self, request):
        server = self.server
        number = server.calls
        assert self.path == "/v1/responses" and request["model"] == "fixture"
        assert not request.get("tools")
        schema = request["text"]["format"]
        assert schema["type"] == "json_schema" and schema["strict"] is True
        assert schema["schema"] == {
            "type": "object", "properties": {
                "replacement": {"type": "string"}, "explanation": {"type": "string"}},
            "required": ["explanation", "replacement"], "additionalProperties": False}
        user = [item for item in request["input"] if item.get("role") == "user"][-1]
        assert isinstance(user["content"], str), user
        proposal = json.loads(user["content"].split("\n", 1)[1])
        text = ("unsaved-" if number == 1 else "replacement-") + server.marker
        assert number in (1, 2), number
        assert proposal["document"] == {
            "path": "example.txt", "version": 6 + number, "text": text,
            "sha256": sha256(text.encode()).hexdigest(),
            "range": {"start": {"line": 0, "character": 3},
                      "end": {"line": 0, "character": 3 + len(text)}}}
        assert "disk-only" not in user["content"]
        replacement = ("replacement-" + server.marker + "\nsecond line" if number == 1
                       else "second replacement-" + server.marker)
        time.sleep(0.5)
        yield {"type": "response.output_text.delta",
               "delta": json.dumps({"replacement": replacement, "explanation": "Replace the selected text."})}
        yield {"type": "response.completed", "response": {
            "status": "completed", "usage": {"input_tokens": 7, "output_tokens": 2}}}


def exercise(root, aw, provider):
    env = owner_env(root)
    workspace = root / "workspace"
    workspace.mkdir()
    source = workspace / "example.txt"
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
        node = shutil.which("node")
        assert node, "Node is required for the editor consumer"
        check = Path(__file__).resolve().parents[1] / "vscode" / "test_selection.cjs"
        observed = json.loads(subprocess.check_output([node, check, aw, socket, provider.marker],
                                                      cwd=root, env=env, timeout=90))
        if provider.failure:
            raise provider.failure
        assert provider.calls == 2
        for request, expected in zip(observed["requests"], observed["receipts"], strict=True):
            original = request["input"]
            assert expected["usage"] == {"model_calls": 1, "input_tokens": 7, "output_tokens": 2,
                                         "calls_without_complete_usage": 0}, expected
            with native_connection(socket) as (_, _, call):
                status = call({"op": "prompt_status", "original": original})
                assert status["found"] and status["turn"]["id"] == expected["turn_id"], status
                changed = {**original, "output_schema": {**original["output_schema"], "title": "Other"}}
                call({"op": "prompt", **changed}, error=409)
        assert provider.calls == 2 and source.read_text() == "disk-only original\n"

    with owner("--session-id", observed["receipts"][0]["session_id"]):
        for request, expected in zip(observed["requests"], observed["receipts"], strict=True):
            assert receipt(request["input"]["request_id"]) == expected
    assert provider.calls == 2 and source.read_text() == "disk-only original\n"
    print("PASS: original unsaved UTF-16 range and strict replacement schema reached the owner; "
          "one versioned buffer edit, concurrent edit refused, both receipts recovered after restart. "
          "Two fixture model calls and zero disk edits.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    aw = parser.parse_args().aw.resolve()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), SelectionProvider) as provider:
        provider.calls, provider.failure, provider.marker = 0, None, secrets.token_hex(12)
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(tmp), aw, provider)
        finally:
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
