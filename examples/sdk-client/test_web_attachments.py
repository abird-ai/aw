"""Submit private media, lose the HTTP reply, and recover the originals from a fresh AW owner."""
import argparse
import base64
import hashlib
import json
from http.server import HTTPServer
from pathlib import Path
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import Provider, owner_env
from test_responses_input import JPEG, ollama_images, png, wav
from test_web_steer import BrowserClient, BrowserOwner, until


CAPTION = "Describe this screenshot and voice note."


def digest(data):
    return hashlib.sha256(data).hexdigest()


class MediaProvider(Provider):
    def respond(self, request, number):
        if self.server.profile == "ollama":
            assert self.path == "/api/chat"
            ollama_images(request, self.server.caption, self.server.originals)
            answer = " ".join(map(digest, self.server.originals))
            body = (json.dumps({"message": {"role": "assistant", "content": answer},
                                "done": True, "done_reason": "stop"}) + "\n").encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/x-ndjson")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        user, = [message for message in request["messages"] if message["role"] == "user"]
        text, image, audio = user["content"]
        assert text == {"type": "text", "text": CAPTION}
        prefix, encoded = image["image_url"]["url"].split(",", 1)
        assert image["type"] == "image_url" and prefix == "data:image/png;base64"
        assert audio["type"] == "input_audio" and audio["input_audio"]["format"] == "wav"
        received = [base64.b64decode(part, validate=True) for part in (encoded, audio["input_audio"]["data"])]
        assert received == self.server.originals
        self.completion(answer=" ".join(digest(part) for part in received))


def exercise(root, aw, provider, profile):
    env = owner_env(root)
    native = profile == "ollama"
    provider.calls, provider.profile = 0, profile
    caption = provider.caption = "Compare these screenshots." if native else CAPTION
    provider.originals = [png(), JPEG if native else wav(180 * 1024)]
    mimes = ["image/png", "image/jpeg" if native else "audio/wav"]
    encoded = [base64.b64encode(part).decode("ascii") for part in provider.originals]
    lookup = {"request_id": str(uuid4())}
    expected_parts = [{"type": "text", "bytes": len(caption), "sha256": digest(caption.encode())}]
    for mime, data in zip(mimes, provider.originals, strict=True):
        expected_parts.append({"type": "media", "mime_type": mime, "bytes": len(data), "sha256": digest(data)})

    with BrowserOwner(root, aw, provider, env, single_user=True) as client:
        base = f"http://127.0.0.1:{provider.server_port}" + ("" if native else "/v1")
        client.api("settings/profile", {"name": profile, "kind": "ollama" if native else "openai",
                   "base_url": base,
                   "default_model": "fixture", "models": ["fixture"], "make_default": True})
        snapshot = client.api("session")
        assert snapshot["saved"] is None and snapshot["prompt_attachments"]
        original = {**lookup, "expected_revision": snapshot["revision"], "account_id": profile,
                    "model": "fixture", "prompt": caption, "attachments": encoded}
        rejected = base64.b64encode(wav()).decode() if native else "aGVsbG8="
        client.api("prompts", {**original, "attachments": [rejected]}, status=422)
        assert client.api("prompts/receipt", lookup)["receipt"] is None and provider.calls == 0

        client.api("prompts", original, drop_reply=True)
        tab = BrowserClient(client.origin)
        tab.cookie = client.cookie

        def settled():
            receipt = tab.api("prompts/receipt", lookup)["receipt"]
            return receipt if receipt and receipt["state"] == "settled" else None

        receipt = until(settled, "the original media Turn to settle")
        assert receipt["input_id"] and receipt["parts"] == expected_parts, receipt
        view = tab.api("session")
        assert view["saved"]["title"] == caption
        turn, = view["turns"]
        assert turn["id"] == receipt["turn_id"] and turn["answer"] == " ".join(map(digest, provider.originals))
        assert turn["prompt"] == caption + "".join(f"\n[attachment {mime}]" for mime in mimes)
        acknowledged = tab.api("prompts", original, status=202)
        assert acknowledged["run_id"] == receipt["run_id"] and acknowledged["parts"] == expected_parts
        tab.api("prompts", {**original, "attachments": encoded[::-1]}, status=409)
        assert provider.calls == 1

    with BrowserOwner(root, aw, provider, env, profile=profile, session_id=receipt["session_id"]) as restored:
        assert restored.api("prompts/receipt", lookup)["receipt"] == receipt
        for index, expected in enumerate(provider.originals, start=1):
            assert restored.api("prompts/attachment", {**lookup, "part_index": index}) == expected
        assert restored.api("prompts", original, status=202)["run_id"] == receipt["run_id"]
        assert provider.calls == 1
    print(f"PASS: {profile} {', '.join(mimes)} in order, one Actor Input, one Turn, one provider call; "
          "lost reply, changed-body conflict, cold receipt and byte-for-byte downloads.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    aw = parser.parse_args().aw.resolve()
    with HTTPServer(("127.0.0.1", 0), MediaProvider) as provider:
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            for profile in ("llama", "ollama"):
                with tempfile.TemporaryDirectory() as tmp:
                    exercise(Path(tmp), aw, provider, profile)
        finally:
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
