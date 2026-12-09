"""Recover a screenshot Turn's validated final result and reported usage after owner restart."""
import argparse
import base64
from http.server import HTTPServer
import json
from pathlib import Path
import secrets
import subprocess
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import owner_env
from test_responses_input import PROMPT, SCHEMA, Responses, png
from test_web_steer import BrowserClient, BrowserOwner, until


def exercise(root, aw, provider):
    env = owner_env(root)
    provider.calls, provider.failure = 0, None
    provider.marker, provider.png = secrets.token_hex(12), png()
    (root / "marker.txt").write_text(provider.marker)
    original_image = base64.b64encode(provider.png).decode("ascii")
    receipts = []
    for mode, status, rounds in [("web_read", "validated", 2), ("schema_only", "invalid", 1)]:
        provider.mode = mode
        before = provider.calls
        key = {"request_id": str(uuid4())}
        with BrowserOwner(root, aw, provider, env, profile="openai-responses", tools_allow="read") as client:
            view = client.api("session")
            assert view["prompt_attachments"] and view["structured_answers"]
            original = {**key, "expected_revision": view["revision"], "prompt": PROMPT,
                        "session_id": view["saved"]["session_id"], "branch_id": view["saved"]["branch_id"],
                        "output_schema": SCHEMA}
            if mode == "web_read":
                original["attachments"] = [original_image]
            else:
                original["prompt"] = "Return a marker."
            client.api("prompts", {**original, "output_schema": None}, status=422)
            assert client.api("prompts/receipt", key)["receipt"] is None
            client.api("prompts", original, drop_reply=True)
            tab = BrowserClient(client.origin)
            tab.cookie = client.cookie

            def settled():
                if provider.failure is not None:
                    raise provider.failure
                receipt = tab.api("prompts/receipt", key)["receipt"]
                return receipt if receipt and receipt.get("usage") is not None else None

            try:
                receipt = until(settled, f"the {status} structured result")
            except TimeoutError as error:
                view = tab.api("session")
                raise AssertionError((mode, provider.calls, tab.api("prompts/receipt", key),
                                      view["last_error"], [(t["outcome"], t["error"]) for t in view["turns"]])) from error
            assert receipt["input_id"] and receipt["turn_id"] and len(receipt["output_schema_sha256"]) == 64
            expected = {"status": status}
            if status == "validated":
                expected["value"] = {"marker": provider.marker}
            assert receipt["structured_answer"] == expected, receipt
            assert receipt["usage"] == {"model_calls": rounds, "input_tokens": 7 * rounds,
                                        "output_tokens": 2 * rounds, "calls_without_complete_usage": 0}, receipt
            assert provider.calls == before + rounds
            changed = {**SCHEMA, "description": "A different contract"}
            tab.api("prompts", {**original, "output_schema": changed}, status=409)
            assert tab.api("prompts", original, status=202)["run_id"] == receipt["run_id"]
            receipts.append((key, receipt, original))

    with BrowserOwner(root, aw, provider, env, session_id=receipts[0][1]["session_id"],
                      profile="openai-responses", tools_allow="read") as restored:
        for key, receipt, original in receipts:
            assert restored.api("prompts/receipt", key)["receipt"] == receipt
            observed = subprocess.run([aw, "attach", "--server-socket", root / "owner.sock",
                                       "--attach-receipt", key["request_id"]], cwd=root, env=env,
                                      capture_output=True, timeout=10, check=True)
            assert json.loads(observed.stdout)["receipt"] == receipt
            assert restored.api("prompts", original, status=202)["run_id"] == receipt["run_id"]
            if "attachments" in original:
                assert restored.api("prompts/attachment", {**key, "part_index": 1}) == provider.png
            else:
                assert "parts" not in receipt
    assert provider.calls == 3
    print("PASS: screenshot and schema across a real file read, validated and invalid results, "
          "per-Turn usage, exact replay and cold browser/native recovery in three provider calls.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    aw = parser.parse_args().aw.resolve()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), Responses) as provider:
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(tmp), aw, provider)
        finally:
            provider.shutdown()
            thread.join()
