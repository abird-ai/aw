"""Build Full AW and keep a separate local executable across development builds."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


def main():
    root = Path(__file__).resolve().parents[1]
    out = root / "target" / "aw-daily" / "aw"
    if out.resolve() != out or (out.exists() and not out.is_file()):
        raise SystemExit(f"Expected an ordinary local build path: {out}")

    # Use Cargo's actual artifact, not a possibly stale target/debug/aw.
    build = subprocess.run(
        ["cargo", "build", "--locked", "-p", "aw-cli", "--bin", "aw",
         "--features", "full", "--message-format=json-render-diagnostics"],
        cwd=root, stdout=subprocess.PIPE, check=True,
    )
    (binary,) = (
        Path(event["executable"])
        for line in build.stdout.splitlines()
        if (event := json.loads(line))["reason"] == "compiler-artifact"
        and event["target"]["name"] == "aw" and event.get("executable")
        and "full" in event["features"]
    )
    # Publish only after a complete copy and successful launch. Running
    # owners keep their executable until explicitly stopped and reopened.
    out.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        candidate = Path(tmp) / "aw"
        shutil.copy(binary, candidate)
        subprocess.run([candidate, "--version"], cwd=tmp, check=True)
        candidate.replace(out)
    print(out)


if __name__ == "__main__":
    main()
