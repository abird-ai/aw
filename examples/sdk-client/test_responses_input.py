"""Verify native ordered media delivery and strict answers through the stock CLI."""
import argparse
import base64
from http.server import BaseHTTPRequestHandler, HTTPServer
import io
import json
import os
from pathlib import Path
import secrets
import struct
import subprocess
import sys
import tempfile
import threading
import wave
import zlib

from test_owner_copy import owner_env


SCHEMA = {"type": "object", "properties": {"marker": {"type": "string"}},
          "required": ["marker"], "additionalProperties": False}
PROMPT = "Inspect the attached image and read the marker file."


def png():
    def chunk(kind, payload):
        return (struct.pack(">I", len(payload)) + kind + payload
                + struct.pack(">I", zlib.crc32(kind + payload)))

    header = struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(b"\0" + secrets.token_bytes(3))) + chunk(b"IEND", b""))


# One lossless red WebP pixel. PNG and WAV samples vary on each run.
WEBP = base64.b64decode("UklGRhwAAABXRUJQVlA4TA8AAAAvAAAAAAcQ/Y/+ByKi/wEA")


# One grayscale JPEG pixel.
JPEG = base64.b64decode(
    "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAMCAgICAgMCAgIDAwMDBAYEBAQEBAgGBgUGCQgKCgkICQkK"
    "DA8MCgsOCwkJDRENDg8QEBEQCgwSExIQEw8QEBD/wAALCAABAAEBAREA/8QAFAABAAAAAAAAAAAAAAAA"
    "AAAACf/EABQQAQAAAAAAAAAAAAAAAAAAAAD/2gAIAQEAAD8AVN//2Q==")


def ollama_images(request, caption, originals):
    user, = [m for m in request["messages"] if m["role"] == "user"]
    assert user["content"] == caption and "images" not in request
    assert [base64.b64decode(data, validate=True) for data in user["images"]] == originals
    assert all("images" not in m for m in request["messages"] if m is not user)


def wav(size=320):
    data = io.BytesIO()
    with wave.open(data, "wb") as output:
        output.setparams((1, 2, 16000, 0, "NONE", ""))
        output.writeframes(secrets.token_bytes(size))
    return data.getvalue()


class Responses(BaseHTTPRequestHandler):
    stream_events = False

    def do_GET(self):
        self.server.catalog_reads += 1
        if self.path == "/v1/models":
            page = {"data": self.server.models}
        else:
            assert self.headers.get("x-goog-api-key") == "loopback-only"
            page = self.server.pages[self.path]
        body = json.dumps(page).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def events(self, request):
        server = self.server
        terminal = getattr(server, "terminal", None)
        if terminal:
            assert not request.get("tools")
            answer = json.dumps({"marker": 1 if terminal == "invalid" else server.marker})
        else:
            answer = "Received."
        if server.mode == "audio":
            assert self.path == "/v1/chat/completions", self.path
            (user,) = [m for m in request["messages"] if m["role"] == "user"]
            (audio,) = user["content"]
            assert audio["type"] == "input_audio" and audio["input_audio"]["format"] == "wav", audio
            assert base64.b64decode(audio["input_audio"]["data"], validate=True) == server.wav
            if terminal:
                assert request["response_format"] == {"type": "json_schema", "json_schema": {
                    "name": "answer", "strict": True, "schema": SCHEMA}}
            reason = None if terminal == "missing" else "stop"
            yield {"choices": [{"delta": {"content": answer}, "finish_reason": reason}]}
            yield {"choices": [], "usage": {"prompt_tokens": 7, "completion_tokens": 2}}
            yield "[DONE]"
            return
        if server.mode == "video":
            model = "fixture" if terminal else server.video_model
            assert self.path == f"/v1beta/models/{model}:streamGenerateContent?alt=sse", self.path
            if not terminal:
                server.generation = request.get("generationConfig")
            (user,) = [m for m in request["contents"] if m["role"] == "user"]
            video, text = user["parts"]
            assert text == {"text": "What changed?"}
            assert video["inlineData"]["mimeType"] == "video/webm"
            assert base64.b64decode(video["inlineData"]["data"], validate=True) == server.video
            if terminal:
                generation = request["generationConfig"]
                assert generation["responseMimeType"] == "application/json"
                assert generation["responseJsonSchema"] == SCHEMA and generation["maxOutputTokens"] == 128
            yield {"candidates": [{"content": {"role": "model", "parts": [
                       {"thought": True, "text": "private fixture"}, {"text": answer}]},
                                   "finishReason": terminal or "STOP"}]}
            yield {"usageMetadata": {"promptTokenCount": 7, "candidatesTokenCount": 2}}
            return
        if server.mode == "messages":
            assert self.path == "/v1/messages" and request["max_tokens"] == 128
            assert request["output_config"]["format"] == {"type": "json_schema", "schema": SCHEMA}
            yield {"type": "message_start", "message": {"type": "message", "role": "assistant",
                   "model": "fixture", "usage": {"input_tokens": 7}}}
            yield {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": answer}}
            yield {"type": "content_block_stop", "index": 0}
            yield {"type": "message_delta", "delta": {"stop_reason": terminal}, "usage": {"output_tokens": 2}}
            yield {"type": "message_stop"}
            return
        if server.mode == "ollama":
            assert self.path == "/api/chat"
            if terminal:
                assert request["options"]["num_predict"] == 128 and request["format"] == SCHEMA
            else:
                assert "format" not in request
            if server.originals:
                ollama_images(request, server.caption, server.originals)
            else:
                assert all("images" not in m for m in request["messages"])
            yield {"message": {"role": "assistant", "content": answer, "thinking": "private fixture"}, "done": False}
            final = {"done": True, "prompt_eval_count": 7, "eval_count": 2}
            if terminal != "missing":
                final["done_reason"] = terminal or "stop"
            yield final
            return
        assert self.path == "/v1/responses", self.path
        assert request["model"] == "fixture" and request["store"] is False
        if server.mode == "image_only":
            assert request["max_output_tokens"] == 512
            assert "format" not in request.get("text", {})
        else:
            fmt = request["text"]["format"]
            assert fmt["type"] == "json_schema" and fmt["strict"] is True and fmt["schema"] == SCHEMA
        users = [item for item in request["input"] if item.get("role") == "user"]
        assert len(users) == 1
        if server.mode == "schema_only":
            assert users[0]["content"] == "Return a marker."
        elif server.mode == "router_read":
            clip, text, audio = users[0]["content"]
            assert clip == {"type": "input_video", "video_url":
                            "data:video/webm;base64," + base64.b64encode(server.video).decode()}
            assert text == {"type": "input_text", "text": "What changed?"}
            assert audio == {"type": "input_audio", "input_audio":
                             {"format": "wav", "data": base64.b64encode(server.wav).decode()}}
            private = {"type": "reasoning", "id": "rs1", "summary": [], "encrypted_content": "opaque-router"}
            assert [i for i in request["input"] if i.get("type") == "reasoning"] == (
                [] if server.calls == server.first_round else [private])
        else:
            text, image, *tail = users[0]["content"]
            assert text == {"type": "input_text", "text": PROMPT}, text

            def check_image(part, mime, expected):
                prefix, encoded = part["image_url"].split(",", 1)
                assert part["type"] == "input_image" and prefix == f"data:{mime};base64"
                assert base64.b64decode(encoded, validate=True) == expected

            check_image(image, "image/png", server.png)
            if server.mode == "read":
                assert request["max_output_tokens"] == 256
                assert request["text"]["verbosity"] == "low"
                between, second, end = tail
                assert between == {"type": "input_text", "text": "Compare it with this image."}
                check_image(second, "image/webp", WEBP)
                assert end == {"type": "input_text", "text": "Then read the marker."}
            else:
                assert not tail
            assert sum(isinstance(i.get("content"), list) for i in request["input"]) == 1
        assert [tool["name"] for tool in request["tools"]] == ["read"]
        results = [i for i in request["input"] if i.get("type") == "function_call_output"]
        if server.mode == "image_only":
            assert not results
            yield {"type": "response.output_text.delta", "delta": "Image received."}
        elif server.mode == "large":
            answer = json.dumps({"marker": "x" * (360 * 1024)})
            for start in range(0, len(answer), 8192):
                yield {"type": "response.output_text.delta", "delta": answer[start:start + 8192]}
        elif server.mode in ("read", "web_read", "router_read") and not results:
            if server.mode == "router_read":
                assert server.calls == server.first_round
                yield {"type": "response.output_item.done", "output_index": 0, "item": private}
            else:
                assert server.calls == 1
            yield {"type": "response.output_text.delta", "delta": "Reading the file."}
            yield {"type": "response.output_item.added", "output_index": int(server.mode == "router_read"),
                   "item": {"type": "function_call", "call_id": "read-marker", "name": "read",
                            "arguments": json.dumps({"path": "marker.txt"})}}
        else:
            if server.mode in ("read", "web_read", "router_read"):
                assert len(results) == 1 and results[0]["call_id"] == "read-marker"
                assert server.marker in results[0]["output"]
                answer = {"marker": server.marker}
            else:
                assert server.mode in ("invalid", "schema_only") and not results
                answer = {"marker": 14}
            yield {"type": "response.output_text.delta", "delta": json.dumps(answer)}
        yield {"type": "response.completed",
               "response": {"status": "completed", "usage": {"input_tokens": 7, "output_tokens": 2}}}

    def do_POST(self):
        self.server.calls += 1
        started = False
        try:
            request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            lines = (event if isinstance(event, str) else json.dumps(event) for event in self.events(request))
            ndjson = self.path == "/api/chat"
            chunks = ((f"{line}\n" if ndjson else f"data: {line}\n\n").encode() for line in lines)
            if self.stream_events:
                # HTTP/1.0 close-delimited SSE; flush before the next event.
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                started = True
                for chunk in chunks:
                    self.wfile.write(chunk)
                    self.wfile.flush()
                return
            body = b"".join(chunks)
        except Exception as error:
            self.server.failure = error
            if not started:
                self.send_error(400)
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/x-ndjson" if ndjson else "text/event-stream")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def exercise(aw, root, server):
    env = owner_env(root)
    server.calls, server.mode, server.failure = 0, "read", None
    server.marker, server.png = secrets.token_hex(12), png()
    (root / "marker.txt").write_text(server.marker)
    schema = root / "schema.json"
    schema.write_text(json.dumps(SCHEMA))
    image = root / "pixel.png"
    image.write_bytes(server.png)

    second_image = root / "pixel.webp"
    second_image.write_bytes(WEBP)

    def run(image_path=None, profile="openai-responses", with_schema=True, parts=(), prompt=PROMPT,
            stdin=subprocess.DEVNULL, tools=True, model="fixture"):
        base = f"http://127.0.0.1:{server.server_port}" + {"gemini": "/v1beta", "ollama": ""}.get(profile, "/v1")
        tool_args = ["--tools-mode", "read-only", "--tools-allow", "read"] if tools else ["--tools-mode", "off"]
        model_args = ["--model-id", model] if model is not None else []
        args = [aw, "--state-memory-only", "--output-print", "--output-format", "jsonl",
                "--provider-profile", profile, "--provider-base-url", base,
                *model_args, *tool_args, "--tools-root", root, *parts]
        if image_path is not None:
            args.extend(["--agent-input-image", image_path])
        if profile in ("gemini", "anthropic"):
            args.extend(["--auth-api-key-env", "AW_FIXTURE_KEY"])
        if with_schema:
            args.extend(["--output-schema", schema])
        if prompt is not None:
            args.append(prompt)
        proc = subprocess.run(args, cwd=root, env={**env, "AW_FIXTURE_KEY": "loopback-only"}, stdin=stdin,
                              capture_output=True, timeout=20)
        if server.failure is not None:
            raise server.failure
        return proc

    def rejected(proc):
        assert proc.returncode == 2, proc
        frames = [json.loads(line) for line in proc.stdout.splitlines()]
        assert [frame["type"] for frame in frames] == ["rejected", "error"], proc
        assert frames[0]["data"]["code"] == "admission_denied", frames

    def settled(proc, expected_code):
        assert proc.returncode == expected_code, (proc.returncode, proc.stderr.decode(), proc.stdout.decode())
        frames = [json.loads(line) for line in proc.stdout.splitlines()]
        frame = frames[-1]
        assert frame["type"] == "settled", frame
        result = frame["data"]["result"]
        attempts = [event["data"] for event in frames if event["type"] == "attempt_finished"]
        assert len(attempts) == len(result["attempts"])
        for attempt in attempts:
            assert attempt["usage"] == {"input_tokens": 7, "output_tokens": 2}, attempt
            assert attempt["outcome"] == "response_received" and attempt["usage_verified"] is False
        return result

    ordered = ["--agent-input-media", image, "--agent-input-text", "Compare it with this image.",
               "--agent-input-media", second_image, "--agent-input-text=Then read the marker."]
    # Only explicit refreshes may read the catalog. A configured ID alone
    # cannot satisfy admission. Both tool rounds must use the tighter limit.
    server.catalog_reads = 0
    model = {"id": "fixture", "max_output_tokens": 256,
             "top_provider": {"max_completion_tokens": 1024}, "supported_parameters": ["tools"]}
    config = root / "profile.toml"
    profile_base = ('[profiles.work]\nkind = "openai-responses"\n'
                    f'base_url = "http://127.0.0.1:{server.server_port}/v1"\n')
    work_profile = profile_base + 'model = "fixture"\n'
    # An implicit Responses schema still writes Options, before any snapshot lookup.
    config.write_text(work_profile + '[profiles.work.policy.models.fixture]\noverrides.options = []\n')
    for extra in (["--model-require-snapshot"], []):
        proc = run(profile="work", parts=["--config-file", config, "--model-max-tokens", "256", *extra, *ordered])
        assert proc.returncode == 2 and server.calls == server.catalog_reads == 0, proc
        frame = json.loads(proc.stdout)
        assert frame["type"] == "error" and frame["data"] == {
            "code": "invalid_configuration", "needs_inspection": False}, frame

    def selection_error(code, profile="work", flags=(), model="fixture"):
        proc = run(profile=profile, model=model, parts=["--config-file", config, *flags], tools=False, with_schema=False)
        assert proc.returncode == 2 and server.calls == server.catalog_reads == 0, proc
        assert not proc.stderr and proc.stdout, proc
        frame = json.loads(proc.stdout)
        assert frame["v"] == 1 and frame["type"] == "error", frame
        assert frame["data"] == {"code": code, "needs_inspection": False}, frame

    for saved in (work_profile + 'max_tokens = 0\n',
                  work_profile + '[model_policy.organization.all.defaults]\nmax_tokens = 0\n',
                  profile_base + 'models = ["candidate"]\n'):
        config.write_text(saved)
        selection_error("invalid_configuration", model=None)

    config.write_text(work_profile + '[profiles.work.model_capabilities.fixture]\ncontext_tokens = 512\n')
    # Refuse invalid Session settings regardless of a per-Turn override.
    policy = "--model-policy"
    request = ["--model-request", '{"max_tokens":128}']
    for code, profile, flags in [
        ("invalid_configuration", "work", [policy, "not-a-policy"]),
        ("invalid_configuration", "work", [policy, '{"max_tokens":0}', *request]),
        ("denied", "work", [policy, '{"exclude":["fixture"]}', *request]),
        ("denied", "work", ["--account-id", "unbound", *request]),
        ("denied", "work", ["--agent-ref", "/d:local/i:test/p:repo/a:root"]),
        ("denied", "work", ["--agent-ref", "/d:local/i:test/p:repo/a:root", policy, "{}"]),
        ("invalid_configuration", "missing", request),
        ("invalid_configuration", "work", ["--auth-api-key-env", "bad env name"]),
    ]:
        selection_error(code, profile, flags)

    snapshot = ["--config-file", config, "--model-require-snapshot"]
    proc = run(profile="work", parts=[*snapshot, *ordered])
    assert proc.returncode == 2 and server.calls == server.catalog_reads == 0, proc
    refusal = {"code": "unavailable", "needs_inspection": False}
    assert json.loads(proc.stdout)["data"] == refusal, proc

    def model_command(*args):
        return subprocess.run([aw, "model", *args], cwd=root, env={**env, "AW_FIXTURE_KEY": "loopback-only"},
                              capture_output=True, timeout=20)

    def refresh(*models, profile="work"):
        server.models = models
        return model_command("refresh", "--config-file", config, "--provider-profile", profile)

    refresh(model, model, {**model, "id": "no-tools", "supported_parameters": []}).check_returncode()
    # A malformed parent must not turn the saved tool refusal into an allowance.
    bad_supports = refresh(model, {**model, "id": "no-tools",
                                   "capabilities": {"supports": [{"tool_calls": False}]}})
    assert bad_supports.returncode != 0, bad_supports
    # The saved empty parameter list excludes even a cap within the model's limit.
    proc = run(profile="work", model="no-tools", tools=False, with_schema=False,
               parts=[*snapshot, "--model-request", '{"max_tokens":128}'])
    assert proc.returncode == 2 and json.loads(proc.stdout)["data"] == refusal, proc
    # Visible tools contradict this row. Refuse before starting a Turn, not
    # as a failed HTTP attempt. The Agent reports admission rejection.
    proc = run(profile="work", model="no-tools", parts=snapshot, with_schema=False)
    rejected(proc)
    assert server.calls == 0 and server.catalog_reads == 2, proc
    # Conflicting duplicates, malformed bounds and non-object top_provider cannot replace good evidence.
    conflict = refresh(model, {**model, "max_output_tokens": 32})
    malformed = refresh({**model, "max_output_tokens": "unknown"})
    assert conflict.returncode != 0 and malformed.returncode != 0, (conflict, malformed)
    invalid_provider = refresh({**model, "max_output_tokens": 128,
                                "top_provider": [{"max_completion_tokens": 32}]})
    assert invalid_provider.returncode != 0, invalid_provider

    def read_with_limit(limit):
        request = {"max_tokens": limit, "options": {"type": "responses", "verbosity": "low"}}
        return run(profile="work", parts=[*snapshot, "--model-request", json.dumps(request), *ordered])

    proc = read_with_limit(257)
    assert proc.returncode == 2 and server.calls == 0 and server.catalog_reads == 5, proc
    assert json.loads(proc.stdout)["data"] == refusal, proc
    result = settled(read_with_limit(256), 0)
    assert server.catalog_reads == 5 and server.calls == 2 and result["outcome"] == "completed", result
    assert "answer" not in result
    assert result["structured_answer"] == {"status": "validated", "value": {"marker": server.marker}}
    assert len(result["attempts"]) == 2

    server.mode = "invalid"
    result = settled(run(image), 1)
    assert server.calls == 3 and result["outcome"] == "failed", result
    assert result["structured_answer"] == {"status": "invalid"}, result
    assert len(result["attempts"]) == 1, result

    # These inputs must not reach a provider, even when a valid PNG signature is present.
    for damaged in (server.png[:24], server.png + b"extra"):
        image.write_bytes(damaged)
        proc = run(image)
        assert proc.returncode == 2 and server.calls == 3
        error = json.loads(proc.stdout)
        assert error["v"] == 1 and error["type"] == "error"
        assert error["data"] == {"code": "invalid_configuration", "needs_inspection": False}
    image.write_bytes(server.png)
    proc = run(image, profile="llama")
    assert proc.returncode == 2 and server.calls == 3
    frame = json.loads(proc.stdout.splitlines()[-1])
    assert frame["type"] == "error" and frame["data"]["code"] == "unavailable", frame

    # Without snapshot selection, enforce the exact local limit, not the cached 256.
    server.mode = "image_only"
    def local_request(limit):
        return run(image, profile="work", with_schema=False, parts=[
            "--config-file", config, "--model-request", json.dumps({"max_tokens": limit})])

    proc = local_request(513)
    assert proc.returncode == 2 and server.calls == 3, (proc.returncode, server.calls)
    assert json.loads(proc.stdout)["data"] == refusal, proc
    result = settled(local_request(512), 0)
    assert server.catalog_reads == 5 and server.calls == 4 and result["answer"] == "Image received."
    assert "structured_answer" not in result

    server.mode = "large"
    result = settled(run(image), 0)
    assert server.calls == 5 and "answer" not in result
    assert result["structured_answer"] == {"status": "validated", "value": {"marker": "x" * (360 * 1024)}}

    recording = root / "sample.wav"
    server.wav = wav()
    recording.write_bytes(server.wav)
    audio = ["--agent-input-media", recording]
    proc = run(with_schema=False, parts=audio, prompt=None)
    assert proc.returncode == 2 and server.calls == 5
    assert json.loads(proc.stdout.splitlines()[-1])["data"]["code"] == "unavailable"
    server.mode = "audio"
    # An inherited but open stdin must not hold up a complete, media-only prompt.
    reader, writer = os.pipe()
    try:
        result = settled(run(profile="llama", with_schema=False, parts=audio, prompt=None, stdin=reader), 0)
    finally:
        os.close(reader)
        os.close(writer)
    assert server.calls == 6 and result["answer"] == "Received."

    server.mode = "video"
    clip = Path(__file__).resolve().parent / "fixtures" / "pixel.webm"
    server.video = clip.read_bytes()
    video = ["--agent-input-media", clip, "--agent-input-text", "What changed?"]
    # A malformed second page must not replace the previously admitted 128-token model.
    flash = server.video_model = "gemini-2.5-flash"
    config.write_text(f'[profiles.gemini]\nkind = "gemini"\nmodel = "{flash}"\napi_key_env = "AW_FIXTURE_KEY"\n'
                      f'base_url = "http://127.0.0.1:{server.server_port}/v1beta"\ntemperature = 0.4\n'
                      f'[profiles.gemini.policy.models."{flash}"]\nreasoning_effort = "instant"\n')
    model = {"name": f"models/{flash}", "outputTokenLimit": 128, "thinking": False,
             "supportedGenerationMethods": ["generateContent"]}
    first, second = "/v1beta/models", "/v1beta/models?pageToken=second"
    embedding = {"name": "models/embed-only", "supportedGenerationMethods": ["embedContent"]}
    other = {"name": "models/other"}
    server.pages = {first: {"models": [other, embedding], "nextPageToken": "second"},
                    second: {"models": [model, other]}}
    before = server.catalog_reads
    good = refresh(profile="gemini")
    good.check_returncode()
    assert b"other" in good.stdout and b"embed-only" not in good.stdout, good
    narrower = {**model, "outputTokenLimit": 8}
    server.pages[second] = {"models": [narrower], "nextPageToken": 42}
    cursor = refresh(profile="gemini")
    server.pages[second] = {"models": [{**narrower, "supportedGenerationMethods": "embedContent"}]}
    methods = refresh(profile="gemini")
    assert cursor.returncode != 0 and methods.returncode != 0, (cursor.returncode, methods.returncode)
    assert b"catalog saved" not in cursor.stderr
    # Filtering out embedding models must not hide a conflicting row on either page.
    denied = {**narrower, "supportedGenerationMethods": ["embedContent"]}
    for a, b in [(narrower, denied), (denied, narrower)]:
        server.pages[first]["models"] = [other, a]
        server.pages[second] = {"models": [b]}
        conflict = refresh(profile="gemini")
        assert conflict.returncode != 0, conflict
    # A conflict hidden by the local filter must not publish the lower Flash limit.
    server.pages[first]["models"] = [narrower, other]
    server.pages[second] = {"models": [{**other, "thinking": False}]}
    conflict = model_command("refresh", "--config-file", config, "--provider-profile", "gemini",
                             "--model-policy", json.dumps({"include": [flash]}))
    assert conflict.returncode == 2 and b"conflicting observations for one model ID" in conflict.stderr, conflict

    # Removing the exact-model off switch restores dynamic thinking, not "off".
    def flash_request(**controls):
        request = json.dumps({"max_tokens": 128, **controls})
        return run(profile="gemini", model=flash, with_schema=False, prompt=None, parts=[
            *snapshot, "--model-request", request, *video])

    proc = flash_request(reset=["reasoning"])
    assert proc.returncode == 2 and server.calls == 6, (proc.returncode, server.calls)
    assert json.loads(proc.stdout)["data"] == refusal, proc
    result = settled(flash_request(temperature=0), 0)
    assert server.generation == {"maxOutputTokens": 128, "temperature": 0, "thinkingConfig": {"thinkingBudget": 0}}
    assert server.catalog_reads == before + 12 and server.calls == 7 and result["answer"] == "Received."

    def native(profile, protocol, *inputs, tools=False, with_schema=True):
        request = json.dumps({"schema_protocol": protocol, "max_tokens": 128})
        return run(profile=profile, parts=["--model-request", request, *inputs], tools=tools,
                   prompt=None if inputs else "Return a marker.", with_schema=with_schema)

    for proc in [native("llama", "messages"), native("llama", "chat", with_schema=False)]:
        assert proc.returncode == 2 and server.calls == 7, proc
        assert json.loads(proc.stdout)["data"] == refusal, proc
    for profile in ("ollama", "gemini"):
        rejected(native(profile, profile, tools=True))
        assert server.calls == 7

    lite = server.video_model = "gemini-2.5-flash-lite"
    before = server.catalog_reads

    # A price for unlisted Flash-Lite doesn't require Pro's budget to work on it.
    pro = "gemini-2.5-pro"
    config.write_text(f'[profiles.pro]\nkind = "gemini"\nmodel = "{pro}"\n'
                      f'base_url = "http://127.0.0.1:{server.server_port}/v1beta"\n'
                      'options = { type = "gemini", thinking_budget = 128 }\n')
    pro_args = ["--provider-profile", "pro", "--config-file", config, "--output-json"]
    price_args = [lite, *pro_args]

    saved = model_command("price", "set", *price_args, "--model-input-usd-per-mtok", "0.5",
                          "--model-output-usd-per-mtok", "3")
    saved.check_returncode()
    shown = model_command("price", "show", *price_args)
    shown.check_returncode()
    selection = json.loads(shown.stdout)["selection"]
    assert selection["pricing"] == json.loads(saved.stdout)["rate"]
    assert selection["info"]["origin"] == "unlisted" and selection["local"] is None
    assert model_command("show", *price_args).returncode == 2
    excluded = json.dumps({"exclude": [lite]})
    assert model_command("price", "show", *price_args, "--model-policy", excluded).returncode == 2
    assert server.calls == 7 and server.catalog_reads == before

    def manual_request(model, **controls):
        return run(profile="gemini", model=model, with_schema=False, prompt=None,
                   parts=["--model-request", json.dumps(controls), *video])

    # A legal request budget cannot make an invalid Session budget valid.
    invalid_session = run(profile="gemini", model=lite, with_schema=False, tools=False, parts=[
        "--model-policy", '{"options":{"type":"gemini","thinking_budget":128}}',
        "--model-request", '{"options":{"type":"gemini","thinking_budget":512}}'])
    for proc in (invalid_session, manual_request(lite, options={"type": "gemini", "thinking_budget": 511}),
                 manual_request("models/models/writer", max_tokens=128),
                 run(profile="gemini", model="bad/path", with_schema=False, tools=False)):
        assert proc.returncode == 2 and server.calls == 7 and server.catalog_reads == before, proc
        frame = json.loads(proc.stdout)
        assert frame["type"] == "error" and frame["data"] == {"code": "invalid_configuration", "needs_inspection": False}, frame
    result = settled(manual_request(lite, options={"type": "gemini", "thinking_budget": 512}), 0)
    assert server.catalog_reads == before and server.calls == 8 and result["answer"] == "Received."
    assert server.generation["thinkingConfig"] == {"thinkingBudget": 512}, server.generation

    # Discovery succeeds before the local budget prevents listing Flash-Lite.
    with config.open("a") as connection:
        connection.write('api_key_env = "AW_FIXTURE_KEY"\n')
    server.pages = {first: {"models": [
        {"name": f"models/{pro}", "outputTokenLimit": 512}, {"name": f"models/{lite}"}
    ]}}
    updated = refresh(profile="pro")
    assert updated.returncode == 2 and b"unsupported thinking budget" in updated.stderr, updated
    assert b"catalog saved" in updated.stderr, updated
    offline = model_command("list", *pro_args)
    assert offline.returncode == 2 and b"catalog saved" not in offline.stderr, offline
    selected = json.loads(model_command("show", pro, *pro_args).stdout)["selection"]
    assert selected["fresh"] and selected["info"]["output_tokens"] == 512
    assert server.calls == 8 and server.catalog_reads == before + 1

    def check(profile, protocol, terminal, expected, *inputs):
        server.terminal = terminal
        before = server.calls
        proc = native(profile, protocol, *inputs)
        assert b"private fixture" not in proc.stdout + proc.stderr
        result = settled(proc, 0 if expected == "validated" else 1)
        assert server.calls == before + 1 and len(result["attempts"]) == 1
        answer = {"status": expected}
        if expected == "validated":
            answer["value"] = {"marker": server.marker}
        assert result["structured_answer"] == answer, result

    server.mode = "audio"
    check("llama", "chat", "stop", "validated", *audio)
    check("llama", "chat", "missing", "incomplete", *audio)
    check("llama", "chat", "invalid", "invalid", *audio)
    server.mode = "video"
    check("gemini", "gemini", "STOP", "validated", *video)
    check("gemini", "gemini", "SAFETY", "refused", *video)
    server.mode = "messages"
    check("anthropic", "messages", "end_turn", "validated")
    check("anthropic", "messages", "max_tokens", "incomplete")
    server.mode, server.originals = "ollama", []
    check("ollama", "ollama", "stop", "validated")
    check("ollama", "ollama", "missing", "incomplete")

    jpeg = root / "pixel.jpg"
    jpeg.write_bytes(JPEG)
    pair = ["--agent-input-media", image, "--agent-input-media", jpeg]
    server.caption, server.originals = "Compare.", [server.png, JPEG]
    check("ollama", "ollama", "stop", "validated", "--agent-input-text", server.caption, *pair)
    server.caption = ""
    check("ollama", "ollama", "stop", "validated", *pair)
    server.terminal, server.caption, server.originals = None, PROMPT, [server.png]
    result = settled(run(image, "ollama", with_schema=False, tools=False), 0)
    assert result["answer"] == "Received."

    # Only one caption may precede the images. Expand an approved template
    # once, before checking that order or starting an external peer.
    prompts = root / ".agents" / "prompts"
    prompts.mkdir(parents=True)
    (prompts / "describe.md").write_text("Describe {{input}}.")
    subprocess.run([aw, "--resources-trust-project", root], cwd=root, env=env,
                   stdin=subprocess.DEVNULL, capture_output=True, check=True, timeout=20)
    server.caption = "Describe this."
    template = ["--resources-project", root, "--resources-template", "describe", "--agent-input-media", image]
    settled(run(profile="ollama", with_schema=False, tools=False, parts=template, prompt="this"), 0)

    before = server.calls
    peer = ["--mcp-http", f"box=http://127.0.0.1:{server.server_port}/mcp"]
    resource = ["--mcp-resource-allow", "box:test://docs/report"]
    strict = ["--model-request", json.dumps({"schema_protocol": "ollama"}), *resource]
    for options, schema_requested in [(strict, True), (["--agent-input-text", "second", *pair], False)]:
        proc = run(profile="ollama", with_schema=schema_requested, parts=[*peer, *options],
                   prompt="first", tools=False)
        assert proc.returncode == 2 and server.calls == before, proc
        assert json.loads(proc.stdout)["data"]["code"] == "unavailable", proc

    denied = ["--model-policy", '{"models":{"fixture":{"limits":{"image_input":false}}}}', *pair]
    for parts in (ordered, audio, video, ["--agent-input-media", second_image], denied):
        proc = native("ollama", "ollama", *parts)
        assert proc.returncode == 2 and server.calls == before, proc
        frame = json.loads(proc.stdout.splitlines()[-1])
        assert frame["type"] == "error" and frame["data"]["code"] == "unavailable", frame

    server.mode, server.first_round = "router_read", server.calls + 1
    proc = run(profile="openrouter-responses", parts=[*video, *audio], prompt=None)
    result = settled(proc, 0)
    assert server.calls == server.first_round + 1 and len(result["attempts"]) == 2
    assert result["structured_answer"] == {"status": "validated", "value": {"marker": server.marker}}
    for secret in (b"opaque-router", base64.b64encode(server.wav), base64.b64encode(server.video)):
        assert secret not in proc.stdout + proc.stderr

    if sys.platform != "linux":  # device run is Linux-only.
        return

    # The exact-model reset clears the raw 64, so the ordinary request sends the managed 512.
    reset_profile = (work_profile + 'max_tokens = 64\n'
                     '[profiles.work.policy.models.fixture]\nreset = ["max_tokens"]\n')
    config.write_text(reset_profile + 'constraints.max_tokens = 512\n')
    server.mode = "image_only"
    before, reads = server.calls, server.catalog_reads
    result = settled(run(image, profile="work", with_schema=False, parts=["--config-file", config]), 0)
    assert server.calls == before + 1 and result["answer"] == "Image received."

    def device(*args):
        return subprocess.run([aw, "device", *args], cwd=root, env=env, stdin=subprocess.DEVNULL,
                              capture_output=True, timeout=20)

    grant, receipts = root / "grant.json", root / "receipts.json"
    proc = device("grant", "--device-out", grant, "--identity-actor", "tester", "--account-id", "test-account",
                  "--device-executor", "test-device", "--model-id", "fixture", "--device-grant-id", "test-grant",
                  "--session-id", "test-session", "--session-branch", "test-branch", "--model-max-output-tokens", "128")
    assert proc.returncode == 0, proc

    # Only the within-grant control should reach this deliberately empty key.
    key = root / "empty.key"
    key.touch(mode=0o600)

    def start_device():
        proc = device("run", "--config-file", config, "--provider-profile", "work", "--device-grant", grant,
                      "--auth-key-file", key, "--server-socket", root / "unused.sock", "--device-receipts", receipts)
        assert proc.returncode == 2 and not receipts.exists(), proc
        assert server.calls == before + 1 and server.catalog_reads == reads
        return proc.stderr

    above = start_device()
    config.write_text(reset_profile)  # No output cap at all.
    missing = start_device()
    config.write_text(reset_profile + 'constraints.max_tokens = 96\n')
    lower = start_device()
    assert b"pairing capability must be exactly" in lower, lower
    assert b"local profile token cap exceeds device grant" in above and b"token cap" in missing, (above, missing)

    # An advisory OAuth preference cannot satisfy a device's required wire cap.
    config.write_text('[profiles.work]\nkind="openai-responses"\nbase_url="https://plan.invalid/v1"\n'
                      'oauth_connector="fixture"\noauth_host_id="urn:uuid:00000000-0000-4000-8000-000000000001"\n'
                      'max_tokens=64\n')
    assert b"must retain an output token cap" in start_device()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-responses-") as directory, HTTPServer(("127.0.0.1", 0), Responses) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            exercise(args.aw.resolve(), Path(directory), server)
        finally:
            server.shutdown()
    print("Verified refresh conflict recovery, snapshot admission, ordered PNG, text and WebP across a workspace read, "
          "Chat WAV, Gemini WebM, OpenRouter Responses WebM/WAV with private tool replay, native Ollama PNG/JPEG, "
          "legacy PNG, five schema codecs, usage and pre-dispatch refusals.")
