"""Run tool-free side questions while the stock private web Actor runs a foreground Process."""
import argparse
from hashlib import sha256
from http.server import ThreadingHTTPServer
import json
from pathlib import Path
import re
import secrets
import sqlite3
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import owner_env
from test_web_steer import BrowserClient, BrowserOwner, CodingProvider, until, workspace


SIDE = "prompts/side"
INTRO = "Give me a reference for this session."
QUESTION = "What are the earlier reference and the codeword in my current task?"
LATE = "Hold this side answer until the main task finishes."


class SideProvider(CodingProvider):
    def respond(self, request, number):
        messages = request["messages"]
        if self.offered:
            if messages[-1]["content"] == INTRO:
                self.server.transcript.append(messages)
                self.completion(answer=self.server.reference)
                return
            return super().respond(request, number - 1)
        self.server.transcript.append(messages)
        question = messages[-1]["content"]
        source = " ".join(m["content"] for m in messages if m["role"] == "user")
        token = re.search(r"task-[0-9a-f]{16}", source)
        history = " ".join(m.get("content") or "" for m in messages if m["role"] == "assistant")
        reference = re.search(r"ref-[0-9a-f]{16}", history)
        if LATE in question:
            self.server.asked_late.set()
            if not self.server.release_late.wait(20):
                raise TimeoutError("foreground Turn did not finish during the second side question")
        try:
            answer = f"{reference.group()} {token.group()}" if reference and token else "missing context"
            self.completion(answer="Side answer: " + answer,
                            usage={"prompt_tokens": 17, "completion_tokens": 3, "total_tokens": 20})
        except (BrokenPipeError, ConnectionResetError):
            # The original Turn may cancel its pending auxiliary on settlement.
            if LATE not in question:
                raise


def exercise(root, aw, provider):
    marker = workspace(root)
    codeword = "task-" + secrets.token_hex(8)
    prompt = f"Run the workspace worker and report its marker. The task codeword is {codeword}."
    request_id = str(uuid4())
    with BrowserOwner(root, aw, provider, owner_env(root)) as client:
        view = client.api("session")
        client.api("prompts", {"request_id": str(uuid4()), "expected_revision": view["revision"],
                               "prompt": INTRO, "session_id": view["saved"]["session_id"],
                               "branch_id": view["saved"]["branch_id"]}, status=202)
        def idle():
            state = client.api("session")
            return state if not state["busy"] else None

        view = until(idle, "first Turn")
        assert view["turns"][-1]["answer"] == provider.reference
        original = {"request_id": request_id, "expected_revision": view["revision"], "prompt": prompt,
                    "session_id": view["saved"]["session_id"], "branch_id": view["saved"]["branch_id"]}
        run = client.api("prompts", original, status=202)
        try:
            until(lambda: (root / "tool-started").exists(), "the foreground Process to start")
            pending = client.api("session")["pending"]
            assert pending["side_generation"] == 0 and pending["run_id"] == run["run_id"], pending
            target = {**pending["steer"], "run_id": run["run_id"], "expected_instance": view["instance"]}
            inspect = {**target, "action": "inspect"}
            empty = client.api(SIDE, inspect)
            assert (empty["status"], empty["generation"]) == ("available", 0), empty
            send = {**target, "action": "ask", "generation": 0, "text": QUESTION}
            client.api(SIDE, {**send, "turn_id": target["turn_id"] + 1}, status=409)
            client.api(SIDE, send, drop_reply=True)

            tab = BrowserClient(client.origin)
            tab.cookie = client.cookie
            def completed():
                side = tab.api(SIDE, inspect)
                if side["status"] in ("failed", "cancelled"):
                    raise AssertionError(side)
                return side if side["status"] == "completed" else None

            side = until(completed, "side answer while the Process is still running")
            expected = f"Side answer: {provider.reference} {codeword}"
            assert side["answer"] == expected and side["generation"] == 1, side
            assert tab.api("session")["busy"] and provider.calls == 3
            assert tab.api(SIDE, send)["answer"] == expected
            tab.api(SIDE, {**send, "text": "Changed retry"}, status=409)
            first_operation = side["operation_id"]

            tab.api(SIDE, {**send, "generation": 1, "text": LATE})
            assert provider.asked_late.wait(5), "second side question did not reach the provider"
            tab.api(SIDE, {**target, "action": "cancel", "generation": 1}, status=409)
            tab.api(SIDE, send, status=409)
        finally:
            (root / "release-tool").touch()

        try:
            _, turn = until(idle, "foreground completion while the side provider is held")["turns"]
            assert turn["id"] == target["turn_id"] and turn["answer"] == marker, turn
            assert (root / "tool-started").read_text() == "run"
            assert [m["content"] for m in provider.transcript[-1] if m["role"] == "user"] == [INTRO, prompt]
            for secret in (QUESTION, LATE, expected):
                assert secret not in json.dumps(turn)
        finally:
            provider.release_late.set()
        client.api(SIDE, inspect, status=409)
        assert provider.calls == 5, provider.calls

        # The browser forgets the live slot. Check the original journal for factual settlement.
        database, = (root / "state").rglob("sessions.sqlite3")
        with sqlite3.connect(database.as_uri() + "?mode=ro", uri=True) as db:
            def settled_attempts():
                rows = db.execute("SELECT payload_json FROM commit_log WHERE kind='auxiliary.finished' ORDER BY seq")
                facts = [json.loads(body) for (body,) in rows]
                return facts if len(facts) == 2 else None

            first, late = until(settled_attempts, "both original auxiliary attempts to settle")
            assert first["operation_id"] == first_operation and first["outcome"] == "completed", first
            assert first["metadata"]["usage"] == {"input_tokens": 17, "output_tokens": 3}, first
            assert first["output_sha256"] == sha256(expected.encode()).hexdigest()
            assert late["outcome"] != "completed" and late["output_sha256"] is None, late
    print("PASS: two tool-free side questions, lost-answer recovery, separate usage, one foreground "
          f"Process, late attempt {late['outcome']} with no released result. Five provider requests including one earlier Turn.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), SideProvider) as provider:
        provider.calls, provider.transcript = 0, []
        provider.reference = "ref-" + secrets.token_hex(8)
        provider.asked_late, provider.release_late = threading.Event(), threading.Event()
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(tmp), args.aw.resolve(), provider)
        finally:
            provider.release_late.set()
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
