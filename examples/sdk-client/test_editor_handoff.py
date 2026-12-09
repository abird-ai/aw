"""Optional real editor handoff on the disposable native_source_rpc fixture."""
import argparse
import json
import os
from pathlib import Path
import tempfile

from test_owner_copy import owner_env
from vscode_host import run_vscode


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("aw", "state", "approval", "workspace", "target", "vscode"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--parent", required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-editor-handoff-") as tmp:
        root = Path(tmp)
        env = owner_env(root)
        env["AW_GIT"] = os.environ["AW_GIT"]
        result = run_vscode(root, env, args.workspace, args.vscode, [],
                            settings={"awSelection.executable": str(args.aw),
                                      "awSelection.handoffStateDir": str(args.state),
                                      "awSelection.handoffApproval": str(args.approval),
                                      "awSelection.handoffParent": args.parent},
                            test_host="test_handoff_host.cjs",
                            test_env={"AW_IDE_HANDOFF_TARGET": str(args.target)})
        print(json.dumps(result))


if __name__ == "__main__":
    main()
