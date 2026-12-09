"""Submit private media, lose the HTTP reply, and recover the originals from a fresh AW owner."""
import argparse
import base64
import hashlib
from http.server import HTTPServer
from pathlib import Path
import tempfile
import threading
from uuid import uuid4

from test_owner_copy import Provider, owner_env
from test_responses_input import png, wav
from test_web_steer import BrowserClient, BrowserOwner, until


CAPTION = "Describe this screenshot and voice note."


def digest(data):
    return hashlib.sha256(data).hexdigest()


class MediaProvider(Provider):
    def respond(self, request, number):
        user, = [message for message in request["messages"] if message["role"] == "user"]
        text, image, audio = user["content"]
        assert text == {"type": "text", "text": CAPTION}
        prefix, encoded = image["image_url"]["url"].split(",", 1)
        assert image["type"] == "image_url" and prefix == "data:image/png;base64"
        assert audio["type"] == "input_audio" and audio["input_audio"]["format"] == "wav"
        received = [base64.b64decode(part, validate=True) for part in (encoded, audio["input_audio"]["data"])]
        assert received == self.server.originals
        self.completion(answer=" ".join(digest(part) for part in received))


def exercise(root, aw, provider):
    env = owner_env(root)
    provider.originals = [png(), wav(180 * 1024)]
    encoded = [base64.b64encode(part).decode("ascii") for part in provider.originals]
    lookup = {"request_id": str(uuid4())}
    expected_parts = [{"type": "text", "bytes": len(CAPTION), "sha256": digest(CAPTION.encode())}]
    for mime, data in zip(("image/png", "audio/wav"), provider.originals, strict=True):
        expected_parts.append({"type": "media", "mime_type": mime, "bytes": len(data), "sha256": digest(data)})

    with BrowserOwner(root, aw, provider, env, single_user=True) as client:
        client.api("settings/profile", {"name": "llama", "kind": "openai",
                   "base_url": f"http://127.0.0.1:{provider.server_port}/v1",
                   "default_model": "fixture", "models": ["fixture"], "make_default": True})
        snapshot = client.api("session")
        assert snapshot["saved"] is None and snapshot["prompt_attachments"]
        original = {**lookup, "expected_revision": snapshot["revision"], "account_id": "llama",
                    "model": "fixture", "prompt": CAPTION, "attachments": encoded}
        client.api("prompts", {**original, "attachments": ["aGVsbG8="]}, status=422)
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
        assert view["saved"]["title"] == CAPTION
        turn, = view["turns"]
        assert turn["id"] == receipt["turn_id"] and turn["answer"] == " ".join(map(digest, provider.originals))
        assert turn["prompt"] == CAPTION + "\n[attachment image/png]\n[attachment audio/wav]"
        acknowledged = tab.api("prompts", original, status=202)
        assert acknowledged["run_id"] == receipt["run_id"] and acknowledged["parts"] == expected_parts
        tab.api("prompts", {**original, "attachments": encoded[::-1]}, status=409)
        assert provider.calls == 1

    with BrowserOwner(root, aw, provider, env, session_id=receipt["session_id"]) as restored:
        assert restored.api("prompts/receipt", lookup)["receipt"] == receipt
        for index, expected in enumerate(provider.originals, start=1):
            assert restored.api("prompts/attachment", {**lookup, "part_index": index}) == expected
        assert restored.api("prompts", original, status=202)["run_id"] == receipt["run_id"]
        assert provider.calls == 1
    print("PASS: exact PNG and WAV in order, one Actor Input, one Turn, one provider call; "
          "lost reply, changed-body conflict, cold receipt and byte-for-byte downloads.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    aw = parser.parse_args().aw.resolve()
    with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), MediaProvider) as provider:
        provider.calls = 0
        thread = threading.Thread(target=provider.serve_forever, daemon=True)
        thread.start()
        try:
            exercise(Path(tmp), aw, provider)
        finally:
            provider.shutdown()
            thread.join()


if __name__ == "__main__":
    main()
