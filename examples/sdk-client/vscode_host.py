"""Shared optional desktop qualification runner; no normal editor profile."""
import json
import os
from pathlib import Path
import select
import socket
import subprocess


def run_vscode(root, env, workspace, executable, extra, *, settings, test_host, test_env):
    """Run an editor consumer in an isolated VS Code development host."""
    extension = Path(__file__).resolve().parents[1] / "vscode"
    profile = root / "editor-profile"
    config = profile / "User"
    config.mkdir(parents=True)
    (config / "settings.json").write_text(json.dumps({
        **settings,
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
        "name": "aw-editor-qualification", "publisher": "aw-local", "version": "0.0.0",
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
    editor_env = {**env, **test_env, "AW_IDE_CDP": str(cdp), "AW_IDE_RESULT": str(result),
                  "AW_IDE_TEST": str(extension / test_host)}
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
    print(f"VS Code {observed['version']}: {test_host} passed.")
    return observed
