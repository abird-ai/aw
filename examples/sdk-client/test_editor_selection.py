"""Run the thin editor selection consumer against an original private Linux owner."""
import argparse
from contextlib import contextmanager
from hashlib import sha256
from http.server import HTTPServer
import json
import os
from pathlib import Path
import secrets
import select
import shutil
import socket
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
                "replacements": {"type": "array", "items": {"type": "string"}},
                "explanation": {"type": "string"}},
            "required": ["explanation", "replacements"], "additionalProperties": False}
        user = [item for item in request["input"] if item.get("role") == "user"][-1]
        assert isinstance(user["content"], str), user
        proposal = json.loads(user["content"].split("\n", 1)[1])
        assert number in (1, 2), number
        texts = (["unsaved-", "helper-"] if number == 1 else ["replacement-", "helper replacement-"])
        assert len(proposal["documents"]) == len(texts)
        server.prompts.append(user["content"])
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


def run_vscode(root, env, workspace, aw, owner_socket, marker, executable, extra):
    """Run the selection workflow in an isolated VS Code development host."""
    extension = Path(__file__).resolve().parents[1] / "vscode"
    profile = root / "editor-profile"
    config = profile / "User"
    config.mkdir(parents=True)
    (config / "settings.json").write_text(json.dumps({
        "awSelection.executable": str(aw), "awSelection.socket": str(owner_socket),
        "telemetry.telemetryLevel": "off", "update.mode": "none",
        "extensions.autoCheckUpdates": False, "extensions.autoUpdate": False,
        "workbench.startupEditor": "none", "window.dialogStyle": "custom",
        "files.autoSave": "off", "files.hotExit": "onExit",
        "window.confirmBeforeClose": "never", "chat.disableAIFeatures": True,
        "security.workspace.trust.enabled": False,
    }))
    result = root / "editor-result.json"
    # VS Code's extensionTestsPath mode refuses modal dialogs. Load the same
    # exercise from a private development extension on an ordinary workbench.
    driver = root / "editor-driver"
    driver.mkdir()
    (driver / "package.json").write_text(json.dumps({
        "name": "aw-selection-qualification", "publisher": "aw-local", "version": "0.0.0",
        "engines": {"vscode": "^1.90.0"}, "main": "./driver.cjs",
        "activationEvents": ["onStartupFinished"], "extensionKind": ["workspace"],
    }))
    (driver / "driver.cjs").write_text("""
const fs = require("node:fs");
const vscode = require("vscode");
exports.activate = async () => {
  try { await require(process.env.AW_IDE_TEST).run(); }
  catch (error) {
    fs.writeFileSync(process.env.AW_IDE_RESULT, JSON.stringify({error: String(error.stack || error)}));
  }
  await vscode.commands.executeCommand("workbench.action.quit");
};
""")
    with socket.socket() as port:
        port.bind(("127.0.0.1", 0))
        cdp = port.getsockname()[1]
    editor_env = {**env, "AW_IDE_EXECUTABLE": str(aw), "AW_IDE_SOCKET": str(owner_socket),
                  "AW_IDE_MARKER": marker, "AW_IDE_CDP": str(cdp), "AW_IDE_RESULT": str(result),
                  "AW_IDE_TEST": str(extension / "test_host.cjs")}
    for key in ("FONTCONFIG_FILE", "FONTCONFIG_PATH"):
        if key in os.environ:
            editor_env[key] = os.environ[key]
    with subprocess.Popen(["Xvfb", "-displayfd", "1", "-screen", "0", "1440x1000x24",
                           "-nolisten", "tcp"], env=editor_env, stdout=subprocess.PIPE) as display:
        try:
            assert select.select([display.stdout], [], [], 8)[0], "Xvfb did not start"
            number = display.stdout.readline().decode().strip()
            assert number.isdigit(), number
            editor_env["DISPLAY"] = ":" + number
            args = [executable, "--user-data-dir", profile, "--extensions-dir", root / "editor-extensions",
                    "--disable-extensions", "--disable-workspace-trust", "--disable-gpu",
                    "--disable-telemetry", "--skip-welcome", "--skip-release-notes",
                    f"--remote-debugging-port={cdp}", "--remote-debugging-address=127.0.0.1",
                    f"--extensionDevelopmentPath={extension}",
                    f"--extensionDevelopmentPath={driver}",
                    "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost", *extra, workspace]
            log = root / "editor.log"
            with log.open("wb") as out:
                run = subprocess.run(args, cwd=root, env=editor_env, stdout=out,
                                     stderr=subprocess.STDOUT, timeout=100)
            if run.returncode or not result.exists():
                raise RuntimeError(log.read_text(errors="replace")[-8000:])
        finally:
            display.terminate()
            display.wait(timeout=5)
    observed = json.loads(result.read_text())
    if "error" in observed:
        raise RuntimeError(observed["error"])
    print(f"VS Code {observed['version']}: real commands, diff previews and versioned editor edits.")
    return observed


def exercise(root, aw, provider, vscode=None, vscode_args=()):
    env = owner_env(root)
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
            observed = run_vscode(root, env, workspace, aw, socket, provider.marker, vscode, vscode_args)
        else:
            node = shutil.which("node")
            assert node, "Node is required for the editor consumer"
            check = Path(__file__).resolve().parents[1] / "vscode" / "test_selection.cjs"
            observed = json.loads(subprocess.check_output([node, check, aw, socket, provider.marker],
                                                          cwd=root, env=env, timeout=90))
        if provider.failure:
            raise provider.failure
        assert provider.calls == 2
        assert provider.prompts == [r["input"]["prompt"] for r in observed["requests"]]
        for request, expected in zip(observed["requests"], observed["receipts"], strict=True):
            original = request["input"]
            assert expected["usage"] == {"model_calls": 1, "input_tokens": 7, "output_tokens": 2,
                                         "calls_without_complete_usage": 0}, expected
            with native_connection(socket) as (_, _, call):
                status = call({"op": "prompt_status", "original": original})
                assert status["found"] and status["turn"]["id"] == expected["turn_id"], status
                changed = {**original, "output_schema": {**original["output_schema"], "title": "Other"}}
                call({"op": "prompt", **changed}, error=409)
        assert provider.calls == 2 and all(source.read_text() == "disk-only original\n" for source in sources)

    with owner("--session-id", observed["receipts"][0]["session_id"]):
        for request, expected in zip(observed["requests"], observed["receipts"], strict=True):
            assert receipt(request["input"]["request_id"]) == expected
    assert provider.calls == 2 and all(source.read_text() == "disk-only original\n" for source in sources)
    print("PASS: original unsaved UTF-16 ranges and strict replacement schema reached the owner; "
          "one two-file edit transaction, stale second document refused without editing either, both receipts recovered after restart. "
          "Two fixture model calls and zero disk edits.")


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
