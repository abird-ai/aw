"""Optional stock two-AwNode protected Workspace qualification.

Use real pairing, writer handoff, continuity, device proof and issued
remote-view grants; no database fixtures or public network services.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
from http.server import HTTPServer
import json
import os
from pathlib import Path
import secrets
import select
import shutil
import signal
import subprocess
import tempfile
import threading
import time

from test_owner_copy import Provider, owner_env, stop_owner
from test_web_steer import BrowserClient, BrowserOwner, until


@contextmanager
def pause_peer(check):
    peer = check(True)
    peer.send_signal(signal.SIGSTOP)
    try:
        yield
    finally:
        peer.send_signal(signal.SIGCONT)
        check(True)


class Nodes:
    def __init__(self, root, aw, env):
        self.root, self.aw, self.env = root, aw, env

    def args(self, node, args):
        options = [*args, "--output-json"]
        if node is not None:
            options += ["--state-dir", self.root / node / "state"]
        return [self.aw, *options]

    def run(self, node, *args):
        p = subprocess.run(self.args(node, args), env=self.env, cwd=self.root,
                           capture_output=True, timeout=40)
        if p.returncode:
            raise RuntimeError(f"{node} {args[:2]}: {p.stderr.decode(errors='replace')[-1200:]}")
        return json.loads(p.stdout)

    @contextmanager
    def serve(self, node, *args):
        # Private temporary stdout contains only fixture authority.
        with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
            with subprocess.Popen(self.args(node, args), env=self.env, cwd=self.root,
                                  stdin=subprocess.DEVNULL, stdout=out, stderr=err) as p:
                def result():
                    out.seek(0)
                    return out.read().decode()
                def first():
                    raw = result().lstrip()
                    try:
                        return json.JSONDecoder().raw_decode(raw)[0]
                    except ValueError:
                        if p.poll() is not None:
                            check()
                        return None
                def check(require_running=False):
                    if p.poll() is not None and (p.returncode or require_running):
                        err.seek(0)
                        raise RuntimeError(f"{node} {args[:2]}: exit {p.returncode}: {err.read().decode(errors='replace')[-1200:]}")
                    return p
                def finish():
                    p.wait(timeout=40)
                    check()
                try:
                    yield first, finish, check
                finally:
                    stop_owner(p)

    def exchange(self, src, dst, command, receive, *route):
        with self.serve(src, *command, *route) as (_, finish, check):
            self.run(dst, *receive, *route)
            finish()


@contextmanager
def rendered_browser(root, env, chrome, origin, target, marker):
    driver = Path(__file__).with_name("remote_workspace_browser.mjs")
    browser_env = {**env, **{key: os.environ[key] for key in ("FONTCONFIG_FILE", "FONTCONFIG_PATH") if key in os.environ}}
    with ExitStack() as display_stack:
        display = display_stack.enter_context(subprocess.Popen(
            ["Xvfb", "-displayfd", "1", "-screen", "0", "1440x1000x24", "-nolisten", "tcp"],
            env=browser_env, stdout=subprocess.PIPE))
        display_stack.callback(stop_owner, display)
        assert select.select([display.stdout], [], [], 8)[0], "Xvfb did not start"
        number = display.stdout.readline().decode().strip()
        assert number.isdigit(), number
        browser_env["DISPLAY"] = ":" + number
        profile = display_stack.enter_context(tempfile.TemporaryDirectory(prefix="browser-", dir=root))
        process = display_stack.enter_context(subprocess.Popen(
            ["node", driver, chrome, profile, origin, target, marker],
            env=browser_env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE))
        def phase(name, scope=None):
            process.stdin.write(json.dumps({"phase": name, "scope": scope}) + "\n")
            process.stdin.flush()
            if not select.select([process.stdout], [], [], 100)[0]:
                raise TimeoutError(f"renderer phase {name}")
            line = process.stdout.readline()
            if not line:
                raise RuntimeError(f"renderer exited during {name}")
            result = json.loads(line)
            assert result["ok"], result
            print(f"Rendered browser {name} passed.", flush=True)
            return result.get("value")
        try:
            yield phase
        finally:
            process.stdin.close()
            try:
                process.wait(timeout=8)
            except subprocess.TimeoutExpired:
                process.terminate()
                process.wait(timeout=8)


class SeedProvider(Provider):
    def respond(self, request, number):
        assert number == 1
        self.completion(answer="Original local Session.")


class AgentSeedProvider(Provider):
    def respond(self, request, number):
        assert "different local source" not in json.dumps(request)
        assert number in (1, 2, 3, 4)
        self.completion(answer={1: "Committed remote answer.", 2: "Private serving-owner answer."}.get(number, "Original local Session."))


def exercise(root, aw, chrome=None, provider=None, native=False, agents=False,
             agent_chrome=None, agent_native=False, native_expiry=False, agent_expiry=False,
             member_store=None):
    env = owner_env(root)
    env["AW_GIT"] = shutil.which("git")
    for n in ("a", "b"):
        (root / n).mkdir(mode=0o700)
    nodes = Nodes(root, aw, env)
    with nodes.serve("a", "net", "pair", "--net-listen", "127.0.0.1:0",
                     "--net-timeout", "30") as (first, finish, _):
        offer = until(first, "pairing offer")
        a = offer["node_id"]
        nodes.run("b", "net", "pair", offer["code"])
        finish()
    b = nodes.run("b", "net", "status")["node_id"]
    # The existing one-shot v1 rendezvous has no confirmation extension.
    with nodes.serve(None, "net", "rendezvous", "--net-listen", "127.0.0.1:0",
                     "--net-timeout", "12") as (first, finish, _):
        address = until(first, "one-shot rendezvous address")["address"]
        nodes.exchange("a", "b", ["net", "punch", b], ["net", "punch", a],
                       "--net-room", nodes.run(None, "net", "room")["room"],
                       "--net-rendezvous", address, "--net-listen", "127.0.0.1:0",
                       "--net-timeout", "12")
        finish()
    print("Legacy one-shot rendezvous and real QUIC route passed.", flush=True)
    # The SDK author and the CLI user share the fixture's local Domain,
    # not their stable identities. Replica import never creates Domain roles.
    if member_store:
        local_domain, = nodes.run("a", "domain", "list")
        domain = local_domain["id"]
    else:
        domain = nodes.run("a", "domain", "create", "Fixture")["id"]
    device = root / "a" / "device.json"
    nodes.run("a", "identity", "device-create", device)
    nodes.run("a", "machine", "register", b, "--domain-id", domain)
    workspace = nodes.run("a", "workspace", "create", "Fixture", "--domain-id", domain)["id"]
    def member_owner(**request):
        # Always between CLI owners, never concurrently with a target service.
        return subprocess.run([member_store, "--exact", "remote_workspace_member", "--ignored", "--nocapture"],
                              env={**env, "AW_TEST_REMOTE_MEMBER": json.dumps(request)}, cwd=root,
                              text=True, stdout=subprocess.PIPE, timeout=30, check=True).stdout

    if agents:
        # Only ordinary public CLI/journal writes. Seed the original author
        # before handoff; a separate target-owner Session must stay private.
        def seed(node, prompt, title, *scope):
            args = [aw, "--state-dir", root / node / "state", "-C", root / node,
                    "--provider-profile", "llama", "--provider-base-url",
                    f"http://127.0.0.1:{provider.server_port}/v1", "--model-id", "fixture",
                    "--tools-mode", "off", "--output-print", "--session-title", title,
                    "--agent-system", "PRIVATE_SYSTEM_SENTINEL", *scope, prompt]
            result = subprocess.run(args, env=env, capture_output=True, text=True, timeout=40)
            assert result.returncode == 0, result.stderr[-2000:]
            sessions = nodes.run(node, "session", "list")
            selected, = [row for row in sessions if row["title"] == title]
            return nodes.run(node, "session", "show", selected["id"])
        remote_seed = seed("a", "Committed remote prompt.", "Fixture remote Agent",
                           "--workspace-id", workspace, "--domain-id", domain)
        private_seed = seed("b", "Private serving-owner prompt.", "Fixture private Agent")
        assert provider.calls == 2
        if member_store:
            result = member_owner(seed=workspace)
            member, = [json.loads(line.removeprefix("Member fixture: ")) for line in result.splitlines()
                       if line.startswith("Member fixture: ")]
    writer = nodes.run("a", "workspace", "writer-show", workspace, "--domain-id", domain)
    nodes.run("a", "workspace", "writer-failover", workspace, b, "--domain-id", domain,
              "--workspace-expected-epoch", str(writer["writer_epoch"]))
    exported = root / "b" / "repo"
    exported.mkdir(mode=0o700)
    marker = "remote-" + secrets.token_hex(12)
    (exported / "remote.txt").write_text(marker + "\n")
    def git(*args):
        subprocess.run([env["AW_GIT"], *args], env=env, cwd=exported, check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    git("init", "-q")
    git("add", "remote.txt")
    git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
        "commit", "--no-gpg-sign", "-qm", "base")
    (exported / "remote.txt").write_text(marker + "\nmodified\n")
    # A valid Workspace data response can exceed the 16 KiB control limit.
    large = "".join(f"{marker} {i:04d}\n" for i in range(768))
    assert len(large.encode()) > 16 * 1024
    (exported / "large.txt").write_text(large)
    local = root / "a" / "remote.txt"
    local.write_text("different local source\n")

    with nodes.serve(None, "net", "serve", "--net-role", "rendezvous",
                     "--net-listen", "127.0.0.1:0", "--net-lifetime", "240") as (first, _, check):
        address = until(first, "rendezvous address")["address"]
        def route(room=None, timeout=12):
            return ["--net-room", room or nodes.run(None, "net", "room")["room"],
                    "--net-rendezvous", address, "--net-listen", "127.0.0.1:0",
                    "--net-timeout", str(timeout)]
        nodes.exchange("a", "b",
                       ["net", "workspace-handoff-serve", b, workspace, "--domain-id", domain],
                       ["net", "workspace-handoff-sync", a, workspace, "--domain-id", domain],
                       *route())
        nodes.run("b", "machine", "register", a, "--domain-id", domain)
        continuity = nodes.run("b", "identity", "continuity-accept", a, "--domain-id", domain)["id"]
        nodes.exchange("a", "b",
                       ["net", "identity-continuity-serve", b, domain],
                       ["net", "identity-continuity-sync", a, domain], *route())
        print("Real pair, writer handoff and portable identity continuity passed.", flush=True)
        args = route()
        room = args[1]
        config = root / "a" / "remote.json"
        browser_args = ("--web-allow-terminals", "--provider-profile", "llama",
                        "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1", "--model-id", "fixture") if chrome else ()
        config.touch(mode=0o600)
        config.write_text(json.dumps({
            "version": 1, "peer_node_id": b, "room": room,
            "rendezvous": address, "domain_id": domain, "workspace_id": workspace,
            "device_key": str(device), "permissions": ["files", "git"],
            "listen": "127.0.0.1:0", "timeout_secs": 4, "view_ttl_secs": 240,
        }))
        auth_service = ("net", "identity-auth-serve", a, domain,
                        "--net-remote-view-max-ttl", "240",
                        "--net-remote-view-grant", "files", "--net-remote-view-grant", "git",
                        *args)
        with nodes.serve("b", *auth_service) as (_, finish, _):
            with BrowserOwner(root / "a", aw, None, env, single_user=True,
                              extra_args=("--web-remote-target", config, "--web-workspace", *browser_args)) as web, ExitStack() as renderer:
                finish()
                grants = nodes.run("b", "identity", "remote-view-grants", workspace)
                assert len(grants) == 1, grants
                grant = grants[0]
                assert grant["state"] == "active" and grant["workspace_id"] == workspace
                assert grant["requester_machine_node_id"] == a and grant["target_machine_node_id"] == b
                assert set(grant["permissions"]) == {"files", "git"}
                grant_id = grant["grant_id"]
                assert nodes.run("b", "identity", "remote-view-show", grant_id) == grant
                assert nodes.run("b", "identity", "remote-view-grants", "Fixture") == []
                targets = web.api("workspace")["targets"]
                assert len(targets) == 1, targets
                target = targets[0]["id"]
                assert target.startswith("rwt_")
                for secret in (a, b, room, domain, workspace, str(device), grant_id, grant['device_public_key']):
                    assert secret not in json.dumps(targets)
                print("Server-issued grant, opaque browser target passed.", flush=True)
                service = ("net", "machine-service-serve", a,
                           "--net-remote-view-workspace", workspace,
                           "--net-root", exported, "--net-grant", "identity-authenticate",
                           "--net-grant", "file-read", "--net-grant", "git-read", *args)
                with nodes.serve("b", *service) as (_, _, check_service):
                    cap = web.api("workspace/target/capabilities", {"target_id": target})
                    assert cap["files"] and cap["git_read"] and not cap["git_write"] and not cap["terminals"], cap
                    scope = {"source_id": cap["source_id"], "scope_id": cap["view_root"]["id"]}
                    def view(client, *, selected=scope, status=200, **request):
                        result = client.api("workspace/target/action", {
                            "target_id": target, "command": {"op": "view", **selected, "request": request}},
                            status=status)
                        if status != 200:
                            return result
                        assert result["source_id"] == selected["source_id"] and result["scope_id"] == selected["scope_id"]
                        return result["result"]

                    before = web.api("session")
                    if agents:
                        denied = view(web, op="agents", status=403)
                        assert "Fixture remote Agent" not in json.dumps(denied)
                    if chrome:
                        assert before["saved"] is None
                        web.api("prompts", {"request_id": "fixture-original", "expected_revision": before["revision"],
                                            "account_id": "llama", "model": "fixture", "prompt": "Create the original local Session."}, status=202)
                        def settled():
                            snapshot = web.api("session")
                            return snapshot if not snapshot["busy"] and snapshot["saved"] and snapshot["turns"] else None
                        before = until(settled, "seed local Session")
                        assert provider.calls == 1
                    browser = renderer.enter_context(rendered_browser(root, env, chrome, web.origin, target, marker)) if chrome else None
                    if browser:
                        assert before["saved"], before
                        browser("initial", scope)
                    # Distinct navigator reads share the same rendezvous room.
                    with ThreadPoolExecutor(max_workers=2) as pool:
                        listing_task = pool.submit(view, web, op="files", path="")
                        inventory_task = pool.submit(view, web, op="git_list", mode="changes")
                        listing, inventory = listing_task.result(), inventory_task.result()
                    assert "remote.txt" in json.dumps(listing) and "large.txt" in json.dumps(listing)
                    assert any(entry.get("path") == "remote.txt" for entry in inventory["items"])
                    print("Concurrent protected Files/Git reads passed.", flush=True)
                    found = view(web, op="file_search", query="remote.txt", limit=8)
                    assert "remote.txt" in json.dumps(found)
                    original = view(web, op="file", path="remote.txt")
                    assert original["read_only"] and original["text"] == marker + "\nmodified\n"
                    big = view(web, op="file", path="large.txt")
                    assert big["read_only"] and big["text"] == large, (len(big["text"]),len(large))
                    inventory = view(web, op="git_list", mode="changes")
                    item, = [entry for entry in inventory["items"] if entry.get("path") == "remote.txt"
                             and entry.get("group") == "Unstaged"]
                    review = view(web, op="git_open", inventory_id=inventory["inventory_id"], item_id=item["id"])
                    assert review["read_only"] and review["kind"] == "review"
                    assert any(line["kind"] == "added" and "modified" in line["text"] for line in review["lines"]), review

                    # New browser transport, same live owner and original
                    # retained Git Review; the working file may change.
                    (exported / "remote.txt").write_text(marker + "\nnewer\n")
                    reconnected = BrowserClient(web.origin)
                    reconnected.cookie = web.cookie
                    current = reconnected.api("workspace/target/capabilities", {"target_id": target})
                    assert current["source_id"] == scope["source_id"] and current["view_root"]["id"] == scope["scope_id"]
                    assert view(reconnected, op="review", review_id=review["id"]) == review
                    assert view(reconnected, op="file", path="remote.txt")["text"] == marker + "\nnewer\n"
                    refused = view(reconnected, selected={**scope, "source_id": "surface_forged"},
                                   op="file", path="remote.txt", status=403)
                    assert refused.get("code") == "source_changed" or refused.get("error_code") == "source_changed", refused
                    # The transport failure/denial must never select Local.
                    assert local.read_text() == "different local source\n"
                    after = reconnected.api("session")
                    for field in ("saved", "identity", "turns", "busy"):
                        assert after[field] == before[field], field
                    print("Protected capabilities, Files/search, >16 KiB File, Git inventory/open, retained Review, reconnect and exact-source refusal passed.", flush=True)
                    if browser:
                        browser("retained")
                        # Interrupt only this disposable peer, not the owner,
                        # grant, rendezvous config or host networking.
                        with pause_peer(check_service):
                            browser("unavailable")
                        try:
                            browser("recovered")
                        finally:
                            check_service(True)
                    check_service(True)
                    # The owner CLI must not acquire a second Store handle.
                    try:
                        nodes.run("b", "identity", "remote-view-show", grant_id)
                    except RuntimeError as error:
                        assert "another aw owner holds this store" in str(error), error
                    else:
                        raise AssertionError("maintenance bypassed resident Store custody")
                    # Give the resident service a chance to enter its next
                    # unmatched registration. The state test covers the exact
                    # replacement ordering; the real fixture does not wait for
                    # the old registration's 12-second expiry.
                    time.sleep(.35)

                # Start the original request before the replacement service.
                # The fresh generation can confirm without a TTL wait.
                started = time.monotonic()
                with ThreadPoolExecutor(max_workers=1) as pool:
                    pending = pool.submit(reconnected.api, "workspace/target/capabilities", {"target_id": target})
                    time.sleep(.3)
                    with nodes.serve("b", *service) as (_, _, check_replacement):
                        current = pending.result(timeout=8)
                        assert time.monotonic() - started < 12
                        new_scope = {"source_id": current["source_id"], "scope_id": current["view_root"]["id"]}
                        assert new_scope["source_id"] != scope["source_id"], (scope, new_scope)
                        # A restarted host has a new source, not a resurrected
                        # retained inventory. Refresh explicitly, never rebind.
                        stale = view(reconnected, op="review", review_id=review["id"], status=403)
                        assert stale.get("code") == "source_changed" or stale.get("error_code") == "source_changed", stale
                        assert view(reconnected, selected=new_scope, op="file", path="remote.txt")["text"] == marker + "\nnewer\n"
                        if browser:
                            browser("replacement", new_scope)
                        check_replacement(True)
                        time.sleep(.35)
                print("Immediate serving-owner replacement passed; old source rejected, explicitly refreshed source readable.", flush=True)

                # Exclusive target maintenance, while the original requester
                # remains live. Revoke only its exact persisted grant, not the
                # device, peer, Domain or portable identity continuity.
                revoked = nodes.run("b", "identity", "remote-view-revoke", grant_id)
                assert revoked["state"] == "revoked" and revoked["revision"] == grant["revision"] + 1
                assert revoked["revoked_at"] is not None
                assert nodes.run("b", "identity", "remote-view-show", grant_id) == revoked
                assert nodes.run("b", "identity", "remote-view-grants", workspace) == [revoked]
                continuity_rows = nodes.run("b", "identity", "continuity-grants", "--domain-id", domain)
                assert any(row["id"] == continuity and row["status"] == "active" for row in continuity_rows)
                with ThreadPoolExecutor(max_workers=1) as pool:
                    pending = pool.submit(view, reconnected, selected=new_scope, op="file",
                                          path="remote.txt", status=403)
                    time.sleep(.3)
                    with nodes.serve("b", *service) as (first, _, check_revoked):
                        denied = pending.result(timeout=8)
                        assert denied.get("code") == "read_denied" or denied.get("error_code") == "read_denied", denied
                        assert marker not in json.dumps(denied)
                        # Revocation is scoped to the exact persisted grant.
                        # The resident can serve a second factual denial.
                        again = view(reconnected, selected=new_scope, op="file", path="remote.txt", status=403)
                        assert again == denied
                        served = until(first, "typed resident denial")
                        assert served["response"]["workspace"]["code"] == "denied", served
                        if browser:
                            browser("revoked")
                            after = web.api("session")
                            for field in ("saved", "identity", "turns", "busy"):
                                assert after[field] == before[field], field
                            assert provider.calls == 1
                        check_revoked(True)
                assert local.read_text() == "different local source\n"
                print("Direct persisted grant revoke via owner CLI: exact row, continuity unchanged, two typed denials after immediate rematch; no Local fallback.", flush=True)
        # A new explicit device proof is the only way to obtain another
        # grant; a revoked grant is not refreshed in place.
        if chrome:
            config.write_text(json.dumps({**json.loads(config.read_text()), "view_ttl_secs": 16}))
        with nodes.serve("b", *auth_service) as (_, finish, _):
            with BrowserOwner(root / "a", aw, None, env, single_user=True,
                              extra_args=("--web-remote-target", config, "--web-workspace")) as renewed:
                finish()
                current_grants = nodes.run("b", "identity", "remote-view-grants", workspace)
                fresh, = [row for row in current_grants if row["state"] == "active"]
                assert fresh["grant_id"] != grant_id
                assert nodes.run("b", "identity", "remote-view-show", grant_id) == revoked
                descriptor, = renewed.api("workspace")["targets"]
                assert descriptor["id"] != target
                assert fresh["grant_id"] not in json.dumps(descriptor)
                renewed.api("workspace/target/capabilities", {"target_id": target}, status=403)
                with nodes.serve("b", *service) as (_, _, check_fresh):
                    cap = renewed.api("workspace/target/capabilities", {"target_id": descriptor["id"]})
                    result = renewed.api("workspace/target/action", {
                        "target_id": descriptor["id"], "command": {
                            "op": "view", "source_id": cap["source_id"], "scope_id": cap["view_root"]["id"],
                            "request": {"op": "file", "path": "remote.txt"}}})
                    assert result["result"]["text"] == marker + "\nnewer\n"
                    if chrome:
                        with rendered_browser(root, env, chrome, renewed.origin, descriptor["id"], marker) as browser:
                            browser("expiry", {"expires_at": descriptor["expires_at"]})
                    check_fresh(True)
        print("Fresh explicit device authentication issued a new grant; revoked row and old target did not revive.", flush=True)
        if agents:
            # Independent Agent-only permission; no Files/Git root disclosure.
            agent_config = root / "a" / "agents.json"
            agent_config.touch(mode=0o600)
            # Leave a full 15 s freshness window after the PTY workflow,
            # before the explicit near-deadline refresh.
            agent_config.write_text(json.dumps({**json.loads(config.read_text()), "permissions": ["agents"],
                                                "view_ttl_secs": 80 if agent_expiry else 240}))
            agent_auth = ("net", "identity-auth-serve", a, domain,
                          "--net-remote-view-max-ttl", "240", "--net-remote-view-grant", "agents", *args)
            # Test the view deadline, not rollover of a 12 s idle peer registration.
            # The requesting client still times out in 4 s when the peer is paused.
            agent_service = ("net", "machine-service-serve", a,
                             "--net-remote-view-workspace", workspace, "--net-root", exported,
                             "--net-grant", "identity-authenticate", "--net-grant", "agent-view-read",
                             *route(room, 90 if agent_expiry else 12))
            agent_browser_args = ("--web-allow-terminals", "--provider-profile", "llama",
                                  "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1",
                                  "--model-id", "fixture") if agent_chrome else ()
            with nodes.serve("b", *agent_auth) as (_, finish, _):
                with BrowserOwner(root / "a", aw, None, env, single_user=True,
                                  extra_args=("--web-remote-target", agent_config, "--web-workspace", *agent_browser_args)) as owner, ExitStack() as renderer:
                    finish()
                    descriptor, = owner.api("workspace")["targets"]
                    assert descriptor["agents"] and not descriptor["files"] and not descriptor["git"]
                    agent_target = descriptor["id"]
                    issued = nodes.run("b", "identity", "remote-view-grants", workspace)
                    agent_grant, = [row for row in issued if row["state"] == "active" and row["permissions"] == ["agents"]]
                    before = owner.api("session")
                    if agent_chrome:
                        owner.api("prompts", {"request_id": "fixture-agent-local", "expected_revision": before["revision"],
                                              "account_id": "llama", "model": "fixture", "prompt": "Create the original local Agent."}, status=202)
                        def settled_local():
                            data = owner.api("session")
                            return data if not data["busy"] and data["saved"] and data["turns"] else None
                        before = until(settled_local, "seed local Agent")
                        assert provider.calls == 3
                    browser = renderer.enter_context(rendered_browser(root, env, agent_chrome, owner.origin,
                                                                       agent_target, "Committed remote answer.")) if agent_chrome else None
                    def agent_view(scope, status=200, **request):
                        response = owner.api("workspace/target/action", {"target_id": agent_target,
                            "command": {"op": "view", **scope, "request": request}}, status=status)
                        if status != 200:
                            return response
                        assert response["source_id"] == scope["source_id"] and response["scope_id"] == scope["scope_id"]
                        return response["result"]
                    with nodes.serve("b", *agent_service) as (_, _, check_agents):
                        cap = owner.api("workspace/target/capabilities", {"target_id": agent_target})
                        assert cap["agents"] and not cap["files"] and not cap["git_read"] and not cap["terminals"]
                        assert str(exported) not in json.dumps(cap)
                        scope = {"source_id": cap["source_id"], "scope_id": cap["view_root"]["id"]}
                        listed = agent_view(scope, op="agents")
                        row, = listed["targets"]
                        assert row["session_id"] == remote_seed["session"]["id"] and row["branch_id"] == remote_seed["branch"]["id"]
                        assert row["title"] == "Fixture remote Agent" and listed["read_only"]
                        exact = {"store_id": listed["store_id"], "session_id": row["session_id"], "branch_id": row["branch_id"]}
                        if member_store:
                            assert member["member"] == agent_grant["user_id"] != member["owner"]
                            member_exact = {key: member[key] for key in ("session_id", "branch_id")}
                            member_exact["store_id"] = listed["store_id"]
                            denied = agent_view(scope, status=403, op="agent", **member_exact)
                            assert denied["code"] == "read_denied", denied
                        snapshot = agent_view(scope, op="agent", **exact)
                        turn, = snapshot["turns"]
                        assert turn["prompt"] == "Committed remote prompt." and turn["answer"] == "Committed remote answer."
                        assert set(turn) == {"id", "prompt", "answer", "outcome"}
                        assert snapshot["read_only"] and snapshot["omitted_turns"] == 0
                        assert snapshot["head"] == remote_seed["branch"]["head"]
                        assert all(snapshot[key] == value for key, value in exact.items())
                        for private in ("PRIVATE_SYSTEM_SENTINEL", "Fixture private Agent", "Private serving-owner"):
                            assert private not in json.dumps([listed, snapshot])
                        agent_view(scope, status=403, op="agent", **{**exact, "store_id": "foreign"})
                        agent_view(scope, status=403, op="agent", **{**exact, "branch_id": "main"})
                        agent_view(scope, status=403, op="agent", **{**exact, "session_id": private_seed["session"]["id"], "branch_id": private_seed["branch"]["id"]})
                        agent_view(scope, status=403, op="file", path="remote.txt")
                        if browser:
                            browser("agent_initial", {**scope, **exact})
                            with pause_peer(check_agents):
                                browser("agent_unavailable")
                            browser("agent_recovered")
                        check_agents(True)
                    if member_store:
                        member_owner(action="grant", **member)
                    # Source-generation replacement rejects old retained Agent bindings.
                    with nodes.serve("b", *agent_service) as (_, _, check_replacement):
                        denied = agent_view(scope, status=403, op="agent", **exact)
                        assert denied.get("code") == "source_changed", denied
                        cap = owner.api("workspace/target/capabilities", {"target_id": agent_target})
                        new_scope = {"source_id": cap["source_id"], "scope_id": cap["view_root"]["id"]}
                        assert new_scope != scope
                        assert agent_view(new_scope, op="agent", **exact) == snapshot
                        if browser:
                            browser("agent_replacement", {**new_scope, **exact})
                            if agent_expiry:
                                browser("agent_expiry", agent_grant["expires_at"])
                        if member_store:
                            shared = agent_view(new_scope, op="agent", **member_exact)
                            assert shared["head"] == member["head"] and shared["read_only"]
                            turn, = shared["turns"]
                            assert (turn["prompt"], turn["answer"]) == ("Member-only prompt.", "fixture reply")
                            browser("member_granted", {**new_scope, **member_exact})
                        check_replacement(True)
                    if member_store:
                        member_owner(action="withdraw", **member)
                        assert nodes.run("b", "identity", "remote-view-show", agent_grant["grant_id"]) == agent_grant
                        with nodes.serve("b", *agent_service) as (_, _, check_member):
                            cap = owner.api("workspace/target/capabilities", {"target_id": agent_target})
                            new_scope = {"source_id": cap["source_id"], "scope_id": cap["view_root"]["id"]}
                            assert agent_view(new_scope, op="agents") == listed
                            denied = agent_view(new_scope, status=403, op="agent", **member_exact)
                            assert denied["code"] == "read_denied" and "Member-only" not in json.dumps(denied)
                            assert agent_view(new_scope, op="agent", **exact) == snapshot
                            browser("member_withdrawn", {**new_scope, **exact})
                            check_member(True)
                        print("Member View withdrawn; same device grant, Session membership, head and original-author read.", flush=True)
                    if not agent_expiry:
                        nodes.run("b", "identity", "remote-view-revoke", agent_grant["grant_id"])
                        with nodes.serve("b", *agent_service) as (_, _, check_revoked):
                            for request in ({"op": "agents"}, {"op": "agent", **exact}):
                                denied = agent_view(new_scope, status=403, **request)
                                assert denied.get("code") == "read_denied", denied
                                assert "Committed remote" not in json.dumps(denied)
                            if browser:
                                browser("agent_revoked")
                            check_revoked(True)
                    after = owner.api("session")
                    for field in ("saved", "identity", "turns", "busy"):
                        assert after[field] == before[field], field
                    assert provider.calls == (3 if agent_chrome else 2)
                    print("Real Agent-only grant, exact committed transcript after handoff, no private owner data, source replacement and terminal read refusal passed.", flush=True)
            if agent_native:
                from remote_workspace_native import native_workspace
                original_sessions = nodes.run("a", "session", "list")
                if member_store:
                    member_owner(action="grant", **member)
                old_grants = {row["grant_id"] for row in nodes.run("b", "identity", "remote-view-grants", workspace)}
                with nodes.serve("b", *agent_auth) as (_, finish, _):
                    with native_workspace(root / "a", aw, env, agent_config, provider, browse_first=True) as tui:
                        finish()
                        native_grant, = [row for row in nodes.run("b", "identity", "remote-view-grants", workspace)
                                         if row["grant_id"] not in old_grants and row["state"] == "active"]
                        with nodes.serve("b", *agent_service) as (_, _, check_native):
                            identities = tui.agent_initial(root / "a", exact)
                            with pause_peer(check_native):
                                tui.agent_unavailable(identities)
                            tui.agent_recovered()
                            member_pin = None
                            if member_store:
                                assert native_grant["user_id"] == member["member"]
                                member_pin = tui.open_remote_agent(member_exact, member=True)
                            check_native(True)
                        if member_store:
                            member_owner(action="withdraw", **member)
                            assert nodes.run("b", "identity", "remote-view-show", native_grant["grant_id"]) == native_grant
                        with nodes.serve("b", *agent_service) as (_, _, check_replacement):
                            fresh = tui.agent_replacement(identities, exact, member_pin)
                            if member_store:
                                print("Native: withdrawn member pin scrubbed; only original author rediscovered.", flush=True)
                            if agent_expiry:
                                tui.agent_before_expiry(fresh, native_grant["expires_at"])
                                tui.wait(lambda: time.time_ns() // 1000 >= native_grant["expires_at"], "real Agent grant expiry", 70)
                                tui.agent_unadmitted(root / "a", identities, fresh, "grant expired")
                            check_replacement(True)
                        if not agent_expiry:
                            row = nodes.run("b", "identity", "remote-view-revoke", native_grant["grant_id"])
                            assert row["state"] == "revoked"
                            with nodes.serve("b", *agent_service) as (_, _, check_native):
                                tui.agent_unadmitted(root / "a", identities, fresh, "denied")
                                check_native(True)
                sessions = nodes.run("a", "session", "list")
                original_ids = {row["id"] for row in original_sessions}
                session, = [row for row in sessions if row["id"] not in original_ids]
                stored = nodes.run("a", "session", "show", session["id"])
                assert len(stored["history"]["turns"]) == 1
                assert stored["history"]["turns"][0]["prompt"] == "Create the original native Session."
                assert provider.calls == (4 if agent_chrome else 3)
                print("Actual native Agent document, stale source replacement, terminal refusal, draft/caret and same local shell passed.", flush=True)
        if native:
            from remote_workspace_native import native_workspace
            # Disposable target-side checkout. No changes to the author's repo.
            side = root / "b" / "native-side"
            git("worktree", "add", "-q", "-b", "native-side", side)
            (side / "remote.txt").write_text(marker + "\nBRANCH_NATIVE\n")
            git("-C", side, "add", "remote.txt")
            git("-C", side, "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                "commit", "--no-gpg-sign", "-qm", "native-side")
            (side / "remote.txt").write_text(marker + "\nSIDE_NATIVE\n")
            def index_state():
                return subprocess.check_output([env["AW_GIT"], "ls-files", "--stage"], cwd=exported, env=env)
            original_index = index_state()
            original_sessions = nodes.run("a", "session", "list")
            old_grants = {row["grant_id"] for row in nodes.run("b", "identity", "remote-view-grants", workspace)}
            if native_expiry:
                config.write_text(json.dumps({**json.loads(config.read_text()), "view_ttl_secs": 130}))
            with nodes.serve("b", *auth_service) as (_, finish, _):
                with native_workspace(root / "a", aw, env, config, provider) as tui:
                    finish()
                    native_grant, = [row for row in nodes.run("b", "identity", "remote-view-grants", workspace)
                                     if row["grant_id"] not in old_grants and row["state"] == "active"]
                    with nodes.serve("b", *service) as (_, _, check_native):
                        identities = tui.initial(root / "a", marker)
                        tui.action(">maximize")
                        tui.contains("snapshot stale")
                        tui.action(">refresh")
                        tui.contains(marker)
                        with pause_peer(check_native):
                            tui.action(">refresh")
                            tui.contains("target unavailable")
                            tui.redraw()
                            assert marker not in tui.plain()
                        tui.action(">refresh")
                        try:
                            tui.contains(marker)
                        finally:
                            check_native(True)
                        tui.action(">maximize")
                        git_identities = tui.git_initial(root / "a", exported, marker, lambda: pause_peer(check_native))
                        check_native(True)
                        if native_expiry:
                            tui.focus(identities[0])
                            tui.action(">maximize")
                            tui.contains("stale")
                            tui.redraw()
                            assert marker not in tui.plain()
                            tui.action(">refresh")
                            tui.contains(marker)
                            tui.wait(lambda: time.time_ns() // 1000 >= native_grant["expires_at"], "grant deadline", 100)
                            tui.redraw()
                            tui.contains("grant expired")
                            assert marker not in tui.plain()
                            tui.action(">maximize")
                            tui.git_unavailable(git_identities, "grant expired")
                            tui.revoked(root / "a", identities)
                    if not native_expiry:
                        with nodes.serve("b", *service) as (_, _, check_replaced):
                            tui.git_unavailable(git_identities, "source changed")
                            _, _, group, fresh = tui.pin_remote_change("MAIN_NATIVE_NEW")
                            check_replaced(True)
                        row = nodes.run("b", "identity", "remote-view-revoke", native_grant["grant_id"])
                        assert row["state"] == "revoked"
                        with nodes.serve("b", *service) as (_, _, check_native):
                            tui.git_unavailable((group, fresh["id"]), "denied")
                            tui.revoked(root / "a", identities)
                            check_native(True)
            assert index_state() == original_index
            sessions = nodes.run("a", "session", "list")
            assert len(sessions) == len(original_sessions) + 1
            original_ids = {row["id"] for row in original_sessions}
            session, = [row for row in sessions if row["id"] not in original_ids]
            stored = nodes.run("a", "session", "show", session["id"])
            assert len(stored["history"]["turns"]) == 1 and provider.calls == 1
            assert stored["history"]["turns"][0]["prompt"] == "Create the original native Session."
            assert local.read_text() == "different local source\n"
            print("Real native same-peer Files/Git/Review recovery and independent Local Session/shell across " + ("expiry" if native_expiry else "revocation") + " passed.", flush=True)
        check()


def terminal_partition(root, aw, chrome, *, crash=False):
    # No remote grant, provider, Agent or second execution owner is needed.
    env = owner_env(root)
    env["AW_GIT"] = shutil.which("git")
    workspace = root / "work"
    workspace.mkdir(mode=0o700)
    marker = "partition-file-" + secrets.token_hex(8)
    (workspace / "remote.txt").write_text(marker)
    with BrowserOwner(root, aw, None, env, workspace=workspace, single_user=True,
                      extra_args=("--web-workspace", "--web-allow-terminals")) as owner:
        session = owner.api("session")
        if crash:
            with rendered_browser(root, env, chrome, owner.origin, "local", marker) as source:
                link = source("crash_offer")
                assert link.startswith(owner.origin + "/#aw-dock=")
                with rendered_browser(root, env, chrome, "about:blank", "local", marker) as receiver:
                    receiver("crash_receive", link)
                    source("crash_release_pending")
                    receiver("crash_renderer", "file")
                    source("crash_refused")
                    # Exercise input loss separately, without hiding the receiving File before its crash.
                    receiver("crash_renderer", "terminal")
                    terminal, = owner.api("workspace/action", {"op": "terminals"})
                    owner.api("workspace/action", {"op": "terminal_claim", "terminal_id": terminal["id"],
                                                    "client_id": "fixture_other_window"}, status=409)
                    shell_pid = receiver("crash_reload")
                    after, = owner.api("workspace/action", {"op": "terminals"})
                    assert after["id"] == terminal["id"]
        else:
            origin = owner.api("dock/register", {})
            document = "workspace-document-partition"
            identity = {k: origin[k] for k in ("window_id", "window_proof")}
            ticket = owner.api("dock/prepare", {**identity, **{k: origin[k] for k in ("source_id", "scope_id", "owner_epoch")},
                                                 "document_id": document, "path": "remote.txt"})["ticket"]
            source = {**identity, "ticket": ticket}
            with rendered_browser(root, env, chrome, owner.origin, "local", marker) as browser:
                browser("terminal_prepare", {"ticket": ticket, "source_id": origin["source_id"], "scope_id": origin["scope_id"]})
                assert owner.api("dock/confirm", source)["state"] == "confirming"
                browser("terminal_disconnect")
                # Recent ACK admits presentation release despite a real partition.
                # Lose the source's response too: inspect the same ticket, never resend release.
                owner.api("dock/release", source, drop_reply=True)
                assert owner.api("dock/status", source) == {"document_id": document, "state": "released"}
                terminal, = owner.api("workspace/action", {"op": "terminals"})
                claim = {"op": "terminal_claim", "terminal_id": terminal["id"], "client_id": "fixture_other_window"}
                owner.api("workspace/action", claim, status=409)
                shell_pid = browser("terminal_reconnect")
                after, = owner.api("workspace/action", {"op": "terminals"})
                assert after["id"] == terminal["id"]
        pid, = (workspace / "pty-once").read_text().splitlines()
        assert pid == shell_pid and pid.isdigit() and not (workspace / "pty-queued").exists()
        current = owner.api("session")
        assert all(current[key] == session[key] for key in ("saved", "turns", "identity"))
        outcome = "renderer crashed; stale File release refused" if crash else "network partition; original File ticket released"
        print(f"Post-ACK {outcome}; same PTY, explicit new input lease, no replay.", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--aw", required=True, type=Path)
    client = p.add_mutually_exclusive_group()
    client.add_argument("--chrome", type=Path, help="also exercise the shipping renderer with private Chrome/Xvfb")
    client.add_argument("--native", action="store_true", help="also exercise the native Workspace on a private PTY")
    client.add_argument("--agents", action="store_true", help="also exercise protected remote Agent API using a real handed-off transcript")
    p.add_argument("--agent-chrome", type=Path, help="with --agents, exercise the shipping remote Agent renderer")
    p.add_argument("--agent-native", action="store_true", help="with --agents, exercise native remote Agent documents")
    p.add_argument("--member-store", type=Path, help="Store integration test binary for distinct-member View withdrawal")
    p.add_argument("--native-expiry", action="store_true", help="with --native, exercise a real grant deadline instead of explicit revoke")
    p.add_argument("--agent-expiry", action="store_true", help="with an Agent renderer, qualify known grant expiry instead of revoke")
    fault = p.add_mutually_exclusive_group()
    fault.add_argument("--terminal-crash", action="store_true", help="with --chrome, crash the receiving renderer after its File ACK")
    fault.add_argument("--terminal-partition", action="store_true", help="with --chrome, run only the post-ACK browser/PTY partition fixture")
    args = p.parse_args()
    if (args.terminal_partition or args.terminal_crash) and not args.chrome:
        p.error("browser terminal fault fixtures require --chrome")
    if args.member_store and (not args.agent_chrome or args.agent_expiry):
        p.error("--member-store requires --agents --agent-chrome without --agent-expiry")
    if args.agent_expiry and not (args.agent_native or args.agent_chrome):
        p.error("--agent-expiry requires an Agent renderer")
    if args.native_expiry and not args.native:
        p.error("--native-expiry requires --native")
    if (args.agent_chrome or args.agent_native) and not args.agents:
        p.error("--agent-chrome and --agent-native require --agents")
    with tempfile.TemporaryDirectory(prefix="aw-remote-view-") as d:
        if args.terminal_partition or args.terminal_crash:
            terminal_partition(Path(d).resolve(), args.aw.resolve(), args.chrome.resolve(), crash=args.terminal_crash)
        elif args.chrome or args.native or args.agents:
            with HTTPServer(("127.0.0.1", 0), AgentSeedProvider if args.agents else SeedProvider) as provider:
                provider.calls = 0
                threading.Thread(target=provider.serve_forever, daemon=True).start()
                try:
                    exercise(Path(d).resolve(), args.aw.resolve(), args.chrome.resolve() if args.chrome else None,
                             provider, args.native, args.agents,
                             args.agent_chrome.resolve() if args.agent_chrome else None, args.agent_native, args.native_expiry, args.agent_expiry,
                             args.member_store.resolve() if args.member_store else None)
                finally:
                    provider.shutdown()
        else:
            exercise(Path(d).resolve(), args.aw.resolve())


if __name__ == "__main__":
    main()
