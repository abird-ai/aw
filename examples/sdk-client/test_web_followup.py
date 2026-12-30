"""Run a private browser follow-up across disconnect or explicit cold resume on a stock owner."""
import argparse
from datetime import datetime, timedelta, timezone
from email.utils import formatdate
from http.server import HTTPServer
from pathlib import Path
import re
import secrets
import signal
import tempfile
import threading
import time
from uuid import uuid4

from test_owner_copy import mcp_connection, owner_env
from test_web_steer import BrowserOwner, CodingProvider, PROMPT, composer_api, native_command, run_composer_ide, until, workspace


FOLLOWUP = "Read the separate follow-up marker in a new Turn."
REVIEW = "Review the previous answer without running another command."
WINDOW = 4  # Real UTC seconds per short Session allowance.


def attempt_status(limit, used, seconds, reset, *, block=None, recovery=None):
    balance = {"kind": "balance", "scope": "session", "limit": {"attempts": limit},
               "period": {"interval": {"seconds": seconds, "anchor_seconds": reset % seconds}},
               "used": used, "reserved": 0, "remaining": limit - used, "renews_at": reset * 1_000_000}
    expected = {"budget": None, "balances": [balance], "retries": []}
    if block:
        scope, at = block
        reason = f"{scope} chat attempt budget exhausted"
        expected["budget"] = {"reason": reason, "reset_at": at * 1_000}
        expected["balances"].append({"kind": "blocked", "reason": reason, "renews_at": at * 1_000_000})
    if recovery:
        expected["recovery"] = recovery
    return expected


def fresh_window():
    # Give the two real local requests a full window, not a race with its last milliseconds.
    now = time.time()
    end = (int(now) // WINDOW + 1) * WINDOW
    if end - now < WINDOW - 1:
        time.sleep(end - now)
        end += WINDOW
    return end


class FollowupProvider(CodingProvider):
    def respond(self, request, number):
        if self.server.owner_loss:
            # Hold the request before proposing a Process that could outlive the owner.
            self.server.release.wait(30)
            return
        messages = request["messages"]
        if self.server.provider_wait and number <= 2:
            self.server.transcript.append(messages)
            if number == 1:
                if self.server.release.wait(30):  # Publish both follow-ups before the Read.
                    self.completion(tool=("read", {"path": "marker"}))
                return
            # Same HTTP status, different structured evidence. This loopback endpoint
            # has no authority to supply the OpenAI preset's later reset.
            body = (b'{"error":{"code":"insufficient_credits","type":"invalid_request_error"}}'
                    if self.server.provider_wait == "credit" else
                    b'{"error":{"code":"rate_limit_exceeded","type":"tokens"}}')
            self.send_response(429)
            self.send_header("Retry-After", formatdate(self.server.retry_at, usegmt=True))
            self.send_header("x-ratelimit-reset-tokens", "1h")
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        user = max(i for i, message in enumerate(messages) if message["role"] == "user")
        if messages[user]["content"] == REVIEW:
            self.server.review_at = time.time()
            self.server.transcript.append(messages)
            self.completion(answer="Review complete.")
            return
        if messages[user]["content"] != FOLLOWUP:
            return super().respond(request, number)
        self.server.transcript.append(messages)
        tools = [m["content"] for m in messages[user + 1:] if m["role"] == "tool"]
        if not tools:
            self.completion(tool=("bash", {"command": "sh followup.sh", "timeout_secs": 40}))
            return
        marker = re.search(r"AW-FOLLOW-[0-9a-f]{24}", str(tools))
        self.completion(answer=marker.group() if marker else "Follow-up marker missing.")


def exercise(root, aw, provider, restart, native=False, vscode=None, extra=(), *, owner_loss=False, provider_wait=None):
    provider.owner_loss = owner_loss
    provider.provider_wait = provider_wait
    env = owner_env(root)
    if owner_loss or provider_wait:
        config = Path(env["XDG_CONFIG_HOME"]) / "abird/aw/config.toml"
        config.parent.mkdir(mode=0o700, parents=True)
    if provider_wait:
        def set_monthly(attempts):
            config.write_text('[model_policy.organization.scheduled_retry]\nautonomous = true\nmax_attempts = 3\n'
                              '[[chat_budget]]\nscope = "workspace"\nperiod = "monthly"\n'
                              f'attempts = {attempts}\n[[chat_budget]]\nscope = "session"\nattempts = 2\n'
                              f'period = {{ interval = {{ seconds = {WINDOW} }} }}\n')
            config.chmod(0o600)

        set_monthly(2)
    if owner_loss:
        # Both owners must load the policy; only the journaled attempt survives restart.
        reset = int(time.time()) + 3_600
        config.write_text('[[chat_budget]]\nscope = "session"\nattempts = 1\n'
                          f'period = {{ interval = {{ seconds = 86400, anchor_seconds = {reset % 86400} }} }}\n')
        config.chmod(0o600)
    action = composer_api(root, aw, env, native)
    first_marker = workspace(root)
    second_marker = "AW-FOLLOW-" + secrets.token_hex(12)
    (root / "followup-marker").write_text(second_marker + "\n")
    (root / "followup.sh").write_text(
        "set -eu\nprintf run >>followup-started\n"
        "while [ ! -f release-followup ]; do sleep 0.1; done\ncat followup-marker\n")
    if vscode:
        with BrowserOwner(root, aw, provider, env) as client:
            observed = run_composer_ide(root, aw, env, vscode, extra, AW_IDE_MODE="followup",
                                        AW_IDE_PROMPT=PROMPT, AW_IDE_FOLLOWUP=FOLLOWUP,
                                        AW_IDE_MARKER=first_marker, AW_IDE_SECOND_MARKER=second_marker)
            inspect = {"action": "inspect", "request_id": observed["request_id"], "key": observed["key"]}
            original = action(client, "prompts/followup", inspect)
            assert original["queue"]["state"] == "settled" and original["queue"]["turn_id"] == observed["turn_id"]
            assert provider.calls == 4
            assert (root / "followup-started").read_text() == (root / "tool-started").read_text() == "run"
            assert [m["content"] for m in provider.transcript[-1] if m["role"] == "user"] == [PROMPT, FOLLOWUP]
        with BrowserOwner(root, aw, provider, env, session_id=observed["session_id"]) as reopened:
            assert action(reopened, "prompts/followup", inspect) == original
            assert provider.calls == 4
        print("PASS: real IDE queued follow-up, two exact Turns, one Process per Turn, cold receipt lookup.")
        return

    request_id = str(uuid4())
    inspect = {"action": "inspect", "request_id": request_id, "key": str(uuid4())}
    review = {**inspect, "key": str(uuid4())}
    web_queue = (restart or owner_loss) and not native
    path = "prompts/followup"

    def queue(client):
        return action(client, path, inspect)["queue"]

    def completed(client):
        item = queue(client)
        return item if item["state"] == "settled" else None

    def observe(turn_id):
        turn_ref = f"{origin}/t:{turn_id}"
        args = [aw, "mcp", "attach", "--stdio", "--server-socket", root / "owner.sock", origin,
                "--mcp-turn", turn_ref]
        with mcp_connection(args, root, env) as (call, _, _):
            result = call("tools/call", {"name": "aw_jobs_get", "arguments": {"ref": turn_ref}})
            observed = result["result"]["structuredContent"]["value"]["job"]
            assert observed["execution_ref"] == turn_ref
            return observed["observation"]

    def control(client, operation, item=None, *, status=200, drop_reply=False, **fields):
        snap = client.api("session")
        if item is not None:
            fields.update(id=item["id"], revision=item["revision"])
        result = client.api("prompts/queue", {
            "expected_instance": snap["instance"], "expected_revision": snap["revision"],
            "session_id": saved["session_id"], "branch_id": saved["branch_id"],
            "action": operation, **fields,
        }, status=status, drop_reply=drop_reply)
        if status == 200 and not drop_reply and operation not in ("list", "status", "preview", "inspect"):
            assert result == {}
        return result

    def queue_page(client, *receipts, held=False):
        page = control(client, "list")
        assert page.keys() == {"items", "admission"}
        admission = page["admission"]
        assert admission.keys() == {"held", "revision"} and admission["held"] is held, admission
        revision = admission["revision"]
        assert type(revision) is int and 0 < revision < 2**53, admission
        items = page["items"]
        assert [i["id"] for i in items] == [r["request_id"] for r in receipts], items
        assert all(i.keys() == {"id", "revision", "after", "interrupted", "next"}
                   and i["after"] == first_turn and i["interrupted"] is owner_loss
                   and i["next"] == (n == 0 and not owner_loss and not held) for n, i in enumerate(items))
        return items, revision

    def ordered(client, *receipts):
        items, _ = queue_page(client, *receipts)
        return items

    def still_pending(client):
        assert ready_snapshot(client, 1) and queue(client) == pending
        assert provider.calls == 1 and not (root / "followup-started").exists()

    def arrange(client):
        followup, original, _ = ordered(client, pending, review_pending, discard)
        control(client, "move", original, anchor=followup["id"], anchor_revision=followup["revision"], before=True)
        moved, followup, _ = ordered(client, review_pending, pending, discard)
        assert moved["revision"] > original["revision"]
        control(client, "inspect", original, status=409)  # Same ciphertext, different selection.
        control(client, "edit", original, text="Stale replacement.", status=409)
        assert control(client, "preview", moved) == {"text": another["text"]}
        control(client, "run", followup, status=409)  # No longer first.
        control(client, "move", moved, anchor=followup["id"], anchor_revision=followup["revision"], before=False)
        before, revision = queue_page(client, pending, review_pending, discard)
        _, draft, extra = before
        assert draft["revision"] > moved["revision"]
        if web_restart:
            control(client, "hold", agent_revision=revision)
            control(client, "resume", agent_revision=revision, status=409)
            held, current = queue_page(client, pending, review_pending, discard, held=True)
            assert current > revision and held == [{**item, "next": False} for item in before]
        control(client, "edit", draft, text=REVIEW)
        control(client, "drop", extra)
        updated, revision = queue_page(client, pending, review_pending, held=web_restart)
        head, edited = updated
        assert head == {**before[0], "next": not (web_restart or owner_loss)}
        assert edited["revision"] > draft["revision"]
        assert control(client, "preview", edited) == {"text": REVIEW}
        if web_restart:
            control(client, "run", head, status=403)
            still_pending(client)
            # Queue Resume only reopens admission. The caller must still Run this exact head.
            control(client, "resume", agent_revision=revision)
            control(client, "hold", agent_revision=revision, status=409)
            resumed, current = queue_page(client, pending, review_pending)
            assert current > revision and resumed == [before[0], edited]
            head = resumed[0]
        still_pending(client)
        return head, edited

    def verify(client, edited=None):
        expected = {**review_pending, "revision": edited["revision"]} if edited else review_pending
        try:
            until(lambda: (root / "followup-started").exists(), "second Process to start")
            running = queue(client)
            assert running["state"] == "accepted" and running["request_id"] == pending["request_id"], running
            assert running["turn_id"] is not None and running["turn_id"] != first_turn, running
            assert observe(running["turn_id"])["status"] == "running"
            assert action(client, path, review)["queue"] == expected
            if edited:
                control(client, "inspect", edited, status=409)  # Busy foreground Agent.
            action(client, path, send, status=409)
        finally:
            (root / "release-followup").touch()
        item = until(lambda: completed(client), "original follow-up to settle")
        assert item["request_id"] == running["request_id"] and item["turn_id"] == running["turn_id"]
        if restart or provider_wait:
            # Running one exact Input isn't authority for the rest.
            snap = until(lambda: ready_snapshot(client, 2), "the explicitly requested Turn")
            assert action(client, path, review)["queue"] == expected
            resume = {**review, "action": "resume", "expected_instance": snap["instance"],
                      "expected_revision": snap["revision"]}
            if provider_wait:
                # Two starts spent the whole fresh allowance. No catch-up credits.
                report = control(client, "status")
                assert report == attempt_status(2, 2, WINDOW, renewed, block=("Session", renewed)), report
                assert provider.calls == 4 and time.time() < renewed
            if edited:
                # Even at the head, the original Send cannot resume a revised Input.
                action(client, path, resume, status=409)
                assert ordered(client, review_pending) == [{**edited, "next": True}] and provider.calls == 3
                assert control(client, "inspect", edited) == {"queue": expected}
                control(client, "run", edited, drop_reply=True)
            else:
                reply = action(client, path, resume)
                if provider_wait:
                    assert reply["queue"] == expected and client.api("session")["busy"]
        snapshot = until(lambda: ready_snapshot(client, 3), "three settled foreground Turns")
        first, second, third = snapshot["turns"]
        history = client.api("prompts/history", {
            "expected_instance": snapshot["instance"], "expected_revision": snapshot["revision"],
            "session_id": saved["session_id"], "branch_id": saved["branch_id"],
            "filter": "all", "search": "",
        })
        queued_origin = "unknown" if native else "human"
        origins = ("human", queued_origin, "unknown" if edited else queued_origin)
        assert history == {"matches": [
            {"turn_index": i, "message_index": 0, "origin": origins[i]} for i in (2, 1, 0)
        ], "more": False}, history
        final = action(client, path, review)
        assert final["queue"]["state"] == "settled"
        if edited:
            # Inspect retains publication, not a Turn witness for the replacement.
            assert final["send"] == review_sent["send"] and final["queue"]["request_id"] == edited["id"]
            assert final["queue"]["turn_id"] is None
            ordered(client)
            assert third["id"] not in (first["id"], second["id"])
            result = observe(third["id"])
            assert result["status"] == "completed" and result["result"]["answer"] == third["answer"]
        else:
            assert final["queue"]["turn_id"] == third["id"]
        assert third["prompt"] == REVIEW and third["answer"] == "Review complete."
        assert [m["content"] for m in provider.transcript[-1] if m["role"] == "user"][-2:] == [FOLLOWUP, REVIEW]
        assert first["id"] == first_turn and second["id"] == item["turn_id"], item
        assert second["prompt"] == FOLLOWUP and second["answer"] == second_marker, second["outcome"]
        if provider_wait:
            assert provider.review_at >= renewed
            assert first == failed and observe(first_turn)["provider_dispatch_unknown"]
            assert first_marker not in str(provider.transcript[2:])
            assert [r["call"]["name"] for t in snapshot["turns"] for r in t["tool_records"]] == ["read", "bash"]
            assert all(i["identity"] == selected for t in snapshot["turns"] for i in t["invocations"])
            assert not (root / "tool-started").exists()
            ordered(client)
        elif not restart:
            assert first["answer"] == first_marker, first["outcome"]
        finished = observe(item["turn_id"])
        assert finished["status"] == "completed" and finished["result"]["answer"] == second_marker
        calls = 4 if restart else 5
        assert provider.calls == calls, provider.calls
        assert (root / "followup-started").read_text() == "run"
        if not provider_wait:
            assert (root / "tool-started").read_text() == "run"
        resume = {**inspect, "action": "resume", "expected_instance": snapshot["instance"],
                  "expected_revision": snapshot["revision"]}
        action(client, path, resume, status=409)
        assert queue(client) == item and provider.calls == calls
        return third["id"]

    def ready_snapshot(client, count):
        snap = client.api("session")
        return snap if not snap["busy"] and len(snap["turns"]) == count else None

    owners = []
    web_restart = restart and web_queue
    tools = ("--web-allow-tools", "--tools-mode", "full", "--tools-allow", "bash") if web_restart else ()
    grants = "read,bash" if provider_wait else "bash"
    with BrowserOwner(root, aw, provider, env, single_user=web_restart, extra_args=tools, tools_allow=grants,
                      on_start=owners.append if owner_loss else None) as client:
        if web_restart:
            # Bind the first Input to the second personal profile, not the Settings default.
            connection = {"kind": "openai", "base_url": f"http://127.0.0.1:{provider.server_port}/v1",
                          "auth": "none", "default_model": "fixture", "models": ["fixture"]}
            client.api("settings/profile", {**connection, "name": "primary", "make_default": True})
            client.api("settings/profile", {**connection, "name": "llama", "make_default": False})
        snap = client.api("session")
        saved = snap["saved"]
        if web_restart:
            assert saved is None and snap["identity"]["account_id"] == "primary"
            target = {"account_id": "llama", "model": "fixture"}
        else:
            target = {"session_id": saved["session_id"], "branch_id": saved["branch_id"]}
        if owner_loss:
            assert control(client, "status") == attempt_status(1, 0, 86400, reset)
        if provider_wait:
            reset = fresh_window()
            # Distinct from both budget clocks and still in the future on cold open.
            provider.retry_at = reset + 2 * WINDOW - 1
            month = datetime.now(timezone.utc).replace(day=1, hour=0, minute=0, second=0, microsecond=0)
            monthly = ("Workspace", int((month + timedelta(days=32)).replace(day=1).timestamp()))
        prompt = "Read marker and report its contents." if provider_wait else PROMPT
        first = client.api("prompts", {"request_id": request_id, "expected_revision": snap["revision"],
                           **target, "prompt": prompt}, status=202)
        if owner_loss or provider_wait:
            until(lambda: provider.calls == 1, "original model request in flight")
        else:
            until(lambda: (root / "tool-started").exists(), "first foreground Process")
        active = client.api("session")
        first_turn = active["pending"]["steer"]["turn_id"]
        if provider_wait or web_restart:
            selected = active["pending"]["identity"]
        if web_restart:
            saved = active["saved"]
            assert selected["account_id"] == "llama" and selected["model"] == "fixture"
            assert selected["account_owner"] == selected["payer"] == {"kind": "user", "id": selected["actor"]}
            assert selected["credential_custody"] == {"kind": "user_device", "id": "local"}
            assert selected["grant_revision"] > snap["identity"]["grant_revision"] > 0
        status = action(client, path, inspect)
        assert status["queue"] is None and status["add"] is None and status["send"] is None
        send = {**inspect, "action": "send", "expected_instance": snap["instance"], "turn_id": first_turn,
                "run_id": first["run_id"], "inputs_revision": status["inputs_revision"], "text": FOLLOWUP}
        action(client, path, {**send, "turn_id": first_turn + 1}, status=409)
        assert action(client, path, inspect)["add"] is None
        action(client, path, send, drop_reply=True)
        status = action(client, path, inspect)
        pending = status["queue"]
        origin = status["send"]["agent_ref"]
        assert pending["state"] == "pending" and pending["turn_id"] is None, pending
        assert (status["session_id"], status["branch_id"]) == (saved["session_id"], saved["branch_id"])
        assert action(client, "prompts/steer", inspect)["send"] is None
        assert action(client, path, send)["queue"] == pending
        action(client, path, {**send, "text": "replace the queued instruction"}, status=409)
        another = {**send, "key": review["key"], "text": "Draft a review." if web_queue else REVIEW,
                   "inputs_revision": status["inputs_revision"]}
        review_sent = action(client, path, another)
        review_pending = review_sent["queue"]
        assert review_pending["state"] == "pending" and review_pending["request_id"] != pending["request_id"]
        if web_queue:
            spare = action(client, path, {**send, "key": str(uuid4()), "text": "Discard this follow-up.",
                                          "inputs_revision": review_sent["inputs_revision"]})
            assert spare["send"]["agent_ref"] == review_sent["send"]["agent_ref"] == origin
            discard = spare["queue"]
            assert discard["state"] == "pending"
        assert provider.calls == 1 and not (root / "followup-started").exists()
        if owner_loss:
            lookup = {"request_id": request_id}
            live = client.api("prompts/receipt", lookup)["receipt"]
            assert live["state"] == "accepted" and live["run_id"] == first["run_id"]
            assert live["input_id"] and live["turn_id"] == first_turn and queue(client) == pending
            assert client.api("session")["pending"]["run_id"] == first["run_id"]
            owner, = owners
            owner.kill()
            code = owner.wait(timeout=5)
            assert code == -signal.SIGKILL
            provider.release.set()
        elif provider_wait:
            provider.release.set()
            failed, = until(lambda: ready_snapshot(client, 1), "post-Read 429")["turns"]
            assert failed["id"] == first_turn and failed["outcome"] == "failed" and not failed["answer"]
            read, = failed["tool_records"]
            assert read["call"]["name"] == "read" and read["status"] == "succeeded"
            assert provider.calls == 2 and any(m["role"] == "tool" and first_marker in str(m["content"])
                                               for m in provider.transcript[1])
            opening, unknown = failed["invocations"]
            assert opening["outcome"] == "response_received"
            assert unknown["outcome"] == "failed_or_cancelled" and unknown["meta"] is None
            report = control(client, "status")
            notice = report["recovery"]
            reason = "Insufficient provider credit" if provider_wait == "credit" else "Provider rate limit reached"
            floor = time.strftime("%Y-%m-%d %H:%M:%S UTC", time.gmtime(provider.retry_at))
            assert reason in notice and f"Do not retry before {floor}" in notice, notice
            assert "No verified continuation after the Tool step" in notice and "not dispatched" not in notice
            assert report == attempt_status(2, 2, WINDOW, reset, block=monthly, recovery=notice), report
            head, tail = ordered(client, pending, review_pending)
        elif restart:
            client.api("cancel", {"expected_instance": snap["instance"], "run_id": first["run_id"]})
            until(lambda: not client.api("session")["busy"], "cancelled original Turn")
            assert queue(client) == pending and provider.calls == 1
        else:
            # All browser connections are closed. The owner must drive the second Input itself.
            (root / "release-tool").touch()
            verify(client)
    if provider_wait:
        # Miss two Session renewals offline. The provider floor is guidance, not
        # permission to replay an unknown call or evidence of replenishment.
        assert time.time() < reset
        time.sleep(reset + WINDOW - time.time())
        with BrowserOwner(root, aw, provider, env, session_id=saved["session_id"], tools_allow=grants) as blocked:
            snap = ready_snapshot(blocked, 1)
            assert snap and snap["identity"] == selected and snap["turns"] == [failed]
            assert ordered(blocked, pending, review_pending) == [head, tail]
            report = control(blocked, "status")
            assert report == attempt_status(2, 0, WINDOW, reset + 2 * WINDOW,
                                            block=monthly, recovery=notice), report
            assert time.time() < provider.retry_at and provider.calls == 2
            observed = observe(first_turn)
            assert observed["status"] == "failed" and observed["provider_dispatch_unknown"]
            # Respect the notice before explicitly requesting a different Input.
            time.sleep(max(0, provider.retry_at - time.time()))
            control(blocked, "run", tail, status=409)
            control(blocked, "run", head)  # The driver waits before claim under the monthly cap.
            assert blocked.api("session")["busy"] and queue(blocked) == pending
            assert action(blocked, path, review)["queue"] == review_pending and provider.calls == 2

        # Only the fixture owner changes the ceiling, retaining both original starts.
        set_monthly(5)
        with BrowserOwner(root, aw, provider, env, session_id=saved["session_id"], tools_allow=grants) as reopened:
            renewed = fresh_window()
            assert ordered(reopened, pending, review_pending) == [head, tail]
            report = control(reopened, "status")
            assert report == attempt_status(2, 0, WINDOW, renewed, recovery=notice), report
            assert provider.calls == 2 and not (root / "followup-started").exists()
            control(reopened, "run", head)
            verify(reopened)
            report = control(reopened, "status")
            assert report == attempt_status(2, 1, WINDOW, renewed + WINDOW, block=monthly), report
        print(f"PASS: post-Read {provider_wait} notice, dispatch unknown, two missed renewals, "
              "monthly block and two explicit ordered follow-ups without replay.")
        return
    if owner_loss:
        with BrowserOwner(root, aw, provider, env, session_id=saved["session_id"],
                          socket_path=root / "recovered.sock") as reopened:
            snap = ready_snapshot(reopened, 1)
            assert snap and not snap["needs_reconciliation"] and snap["turns"][0]["id"] == first_turn
            assert reopened.api("prompts/receipt", lookup)["receipt"] == {**live, "state": "interrupted"}
            assert queue(reopened) == pending and provider.calls == 1
            report = control(reopened, "status")
            assert report == attempt_status(1, 1, 86400, reset, block=("Session", reset)), report
            for field in ("session_id", "branch_id"):
                refused = control(reopened, "status", status=409, **{field: str(uuid4())})
                assert refused.keys() == {"error"}
            action(reopened, path, {**inspect, "action": "resume", "expected_instance": snap["instance"],
                                    "expected_revision": snap["revision"]}, status=409)
            head, edited = arrange(reopened)
            assert control(reopened, "inspect", head) == {"queue": pending}
            assert control(reopened, "preview", head) == {"text": FOLLOWUP}
            control(reopened, "run", head, status=409)
            control(reopened, "drop", head)
            assert ordered(reopened, review_pending) == [edited]
            control(reopened, "run", edited, status=409)
            control(reopened, "drop", edited)
            ordered(reopened)
            assert ready_snapshot(reopened, 1) and queue(reopened)["state"] == "deleted"
        assert provider.calls == 1, provider.calls
        assert not (root / "tool-started").exists() and not (root / "followup-started").exists()
        print("PASS: interrupted browser Queue remained editable but not runnable; one model request, no tools.")
        return
    if restart:
        with BrowserOwner(root, aw, provider, env) as other:
            view = other.api("session")
            assert view["saved"]["session_id"] != saved["session_id"]
            assert queue(other) == pending
            control(other, "list", status=409)
            action(other, path, {**inspect, "action": "resume", "expected_instance": view["instance"],
                             "expected_revision": view["revision"]}, status=409)
            assert provider.calls == 1
        with BrowserOwner(root, aw, provider, env, session_id=saved["session_id"]) as reopened:
            snap = reopened.api("session")
            if web_restart:
                # BrowserOwner starts the socket owner with llama first, overriding the saved default.
                assert snap["identity"] == {**selected, "grant_revision": 1}
            assert queue(reopened) == pending and provider.calls == 1
            assert action(reopened, path, review)["queue"] == review_pending
            assert snap["needs_reconciliation"], "a stopped Process must retain its inspection gate"
            if native:
                ordered(reopened)  # A native Send grants no browser editor access.
                item = {"id": pending["request_id"], "revision": pending["revision"]}
                control(reopened, "preview", item, status=409)
                control(reopened, "inspect", item, status=409)
            else:
                original, *_ = ordered(reopened, pending, review_pending, discard)
                control(reopened, "run", original, status=409)
            blocked = {**inspect, "action": "resume", "expected_instance": snap["instance"],
                       "expected_revision": snap["revision"]}
            action(reopened, path, blocked, status=409)
            assert observe(first_turn)["status"] == "cancelled"
            assert (root / "tool-started").read_text() == "run"
            assert not (root / "release-tool").exists() and not (root / "followup-started").exists()
            assert queue(reopened) == pending and provider.calls == 1
            # The fixture worker can only append its start marker and read after release.
            # Inspect those effects before explicitly acknowledging the stopped Turn.
            ack = {"expected_revision": snap["revision"], "expected_instance": snap["instance"],
                   "session_id": saved["session_id"], "branch_id": saved["branch_id"],
                   "confirmed_inspected": True}
            reopened.api("acknowledge", {**ack, "expected_instance": send["expected_instance"]}, status=409)
            assert reopened.api("session")["needs_reconciliation"]
            snap = reopened.api("acknowledge", ack)
            assert not snap["needs_reconciliation"]
            if native:
                # A pristine Pending item was never in a lost owner's custody.
                target = {**ack, "expected_revision": snap["revision"]}
                del target["confirmed_inspected"]
                for step in ("copy", "retire_after_copy", "reconcile"):
                    change = {**inspect, "action": "delivery", "step": step, "revision": pending["revision"]}
                    native_command(root, aw, env, snap["instance"],
                                   {"op": "queue_control", "target": target, "change": change}, status=409)
                assert queue(reopened) == pending and provider.calls == 1
            resume = {**inspect, "action": "resume", "expected_instance": snap["instance"],
                      "expected_revision": snap["revision"]}
            action(reopened, path, {**resume, "expected_instance": send["expected_instance"]}, status=409)
            action(reopened, path, {**resume, "expected_revision": snap["revision"] + 1}, status=409)
            assert queue(reopened) == pending and provider.calls == 1
            action(reopened, path, {**resume, "key": review["key"]}, status=409)
            assert action(reopened, path, review)["queue"] == review_pending
            if web_queue:
                head, edited = arrange(reopened)
                control(reopened, "run", head)
                review_turn = verify(reopened, edited)
            else:
                action(reopened, path, resume, drop_reply=True)
                verify(reopened)
        if web_queue:
            # Recover the lost Run reply after another cold open, without replaying it.
            with BrowserOwner(root, aw, provider, env, session_id=saved["session_id"]) as recovered:
                publication = action(recovered, path, review)["queue"]
                assert publication["turn_id"] is None and publication["state"] == "settled"
                assert control(recovered, "inspect", edited) == {"queue": {**publication, "turn_id": review_turn}}
                control(recovered, "inspect", {**edited, "revision": edited["revision"] - 1}, status=409)
                assert provider.calls == 4
    mode = "browser queue restart" if web_queue else "cold resume" if restart else "browser disconnect"
    print(f"PASS ({mode}): three separate Turns, "
          f"two ordered Inputs, one follow-up Process, {provider.calls} provider requests, matching MCP result.")


def exercise_retry_wait(root, aw, provider):
    env = owner_env(root)
    config = Path(env["XDG_CONFIG_HOME"]) / "abird/aw/config.toml"
    config.parent.mkdir(mode=0o700, parents=True)
    config.write_text("[model_policy.organization.scheduled_retry]\nautonomous = true\n"
                      "max_attempts = 3\ninitial_ms = 30000\nmax_elapsed_ms = 120000\n")
    config.chmod(0o600)
    with BrowserOwner(root, aw, provider, env) as client:
        before = client.api("session")
        target = {key: before["saved"][key] for key in ("session_id", "branch_id")}
        start_ms = time.time_ns() // 1_000_000
        client.api("prompts", {**target, "request_id": str(uuid4()), "expected_revision": before["revision"],
                               "prompt": "Reply once."}, status=202)
        until(lambda: not client.api("session")["busy"], "refused opening Turn to settle")
        snap = client.api("session")
        turn, = snap["turns"]
        invocation, = turn["invocations"]
        assert turn["outcome"] == "failed" and not turn["tool_records"]
        assert invocation["outcome"] == "not_dispatched" and invocation["meta"] is None

        path = "prompts/queue"
        status = {**target, "expected_instance": snap["instance"], "expected_revision": snap["revision"],
                  "action": "status"}
        report = client.api(path, status)
        retry, = report["retries"]
        assert report == {"budget": None, "retries": [{
            "turn": turn["id"], "next_attempt": 2, "max_attempts": 3, "at_head": True, "claimed": False,
            "due_at": retry["due_at"], "deadline_at": retry["deadline_at"],
            "policy_blocked": False, "unknown_attempts": 0,
        }]}, report
        assert start_ms < retry["due_at"] < retry["deadline_at"] <= time.time_ns() // 1_000_000 + 120_000, report

        stop = {**status, "action": "stop_retry", "turn": retry["turn"]}
        for wrong in ({"expected_instance": "old-owner"}, {"expected_revision": before["revision"]},
                      {"session_id": str(uuid4())}, {"branch_id": str(uuid4())}, {"turn": turn["id"] + 1}):
            assert client.api(path, {**stop, **wrong}, status=409).keys() == {"error"}
        assert client.api(path, status) == report
        assert client.api(path, stop) == {}
        after = client.api("session")
        assert not after["busy"] and after["turns"] == [turn]
        status["expected_revision"] = after["revision"]
        assert client.api(path, status) == {"budget": None, "retries": []}
    print("PASS: one refused opening Turn, retry wait inspected and explicitly stopped.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", required=True, type=Path)
    parser.add_argument("--restart", action="store_true", help="Restart and explicitly run pending follow-ups.")
    parser.add_argument("--owner-loss", action="store_true", help="Kill the fixture web owner mid-request.")
    parser.add_argument("--retry-wait", action="store_true", help="Inspect and stop a refused opening Turn's retry.")
    parser.add_argument("--provider-wait", choices=("credit", "throttle"),
                        help="Inspect a post-Read 429 and resume separate follow-ups under recurring limits.")
    parser.add_argument("--native", action="store_true", help="Exercise the stock native composer command")
    parser.add_argument("--vscode", type=Path, help="Optional real desktop workflow")
    parser.add_argument("--vscode-arg", action="append", default=[])
    args = parser.parse_args()
    if args.provider_wait and (args.retry_wait or args.restart or args.owner_loss
                               or args.native or args.vscode or args.vscode_arg):
        parser.error("--provider-wait is a separate browser-only scenario")
    if args.retry_wait and (args.restart or args.owner_loss or args.native or args.vscode or args.vscode_arg):
        parser.error("--retry-wait is a separate browser-only scenario")
    if args.owner_loss and (args.restart or args.native or args.vscode):
        parser.error("--owner-loss is a separate browser-only scenario")
    if args.vscode and args.restart:
        parser.error("Use the native restart fixture separately from the desktop workflow")
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(
            ("127.0.0.1", 0), FollowupProvider, bind_and_activate=not args.retry_wait) as provider:
        if args.retry_wait:
            provider.server_bind()  # Reserve the loopback port without listening: positive connection refusal.
            return exercise_retry_wait(Path(tmp), args.aw.resolve(), provider)
        provider.calls, provider.transcript = 0, []
        provider.release = threading.Event()
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(tmp), args.aw.resolve(), provider, args.restart, args.native or bool(args.vscode),
                     args.vscode.resolve() if args.vscode else None, args.vscode_arg,
                     owner_loss=args.owner_loss, provider_wait=args.provider_wait)
        finally:
            provider.release.set()
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
