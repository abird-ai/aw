"""Linux PTY smoke: run with AW_TEST_BINARY pointing to a full aw build.

No live providers, user profiles, credentials or terminal emulator required.
"""

from contextlib import closing
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import re
import select
import shutil
import signal
import sqlite3
import subprocess
import tempfile
import termios
from threading import Event, Thread
import time
import tomllib
import tty
import unittest


AW = Path(os.environ.get("AW_TEST_BINARY", "target/debug/aw")).resolve()
ENTER = b"\x1b[?1049h"
LEAVE = b"\x1b[?1049l"


class NativeTerminal(unittest.TestCase):
    def launch(self, *args, unconfigured=False, env=None, cwd=None, config=None, buffered=b""):
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        self.home = Path(home.name)
        self.config = self.home / ".config/abird/aw/config.toml"
        if config is not None:
            self.config.parent.mkdir(mode=0o700, parents=True)
            self.config.write_text(config)
            self.config.chmod(0o600)
        defaults = [] if unconfigured else ["--state-memory-only", "--model-id", "fixture"]
        if unconfigured:
            (self.home / "example.txt").write_text("PreviewOnly")
        self.master, self.slave = os.openpty()
        self.addCleanup(os.close, self.master)
        self.addCleanup(os.close, self.slave)
        termios.tcsetwinsize(self.slave, (32, 105))
        if buffered:
            # Make the partial line readable without echo before the child can poll.
            tty.setcbreak(self.slave)
            os.write(self.master, buffered)
            self.assertTrue(select.select([self.slave], [], [], 6)[0])
        self.original = termios.tcgetattr(self.slave)
        self.output = bytearray()
        self.child = subprocess.Popen(
            [AW, *defaults, *args],
            stdin=self.slave, stdout=self.slave, stderr=self.slave,
            cwd=cwd or home.name, env={"HOME": home.name, "TERM": "xterm-256color", **(env or {})},
            start_new_session=True,
        )
        self.addCleanup(self.stop)

    def stop(self):
        if self.child.poll() is None:
            self.child.kill()
            self.child.wait()

    def expect(self, marker, keys=b"", *, timeout=6):
        start = len(self.output)
        if keys:
            os.write(self.master, keys)
        deadline = time.monotonic() + timeout
        while self.output.find(marker, start) < 0:
            if not select.select([self.master], [], [], max(0, deadline - time.monotonic()))[0]:
                self.fail(f"missing {marker!r}: {self.output[-300:]!r}")
            self.output.extend(os.read(self.master, 65536))

    def start_here(self):
        # The focused composer shows its cursor when it can submit. A long
        # working directory can clip “Nothing sent” from the footer.
        self.expect(b"\x1b[?25h", b"s")

    def finished(self, expected):
        self.assertEqual(self.child.wait(timeout=5), expected)
        while select.select([self.master], [], [], 0)[0]:
            self.output.extend(os.read(self.master, 65536))
        self.assertEqual(termios.tcgetattr(self.slave), self.original)
        self.assertNotIn(b"\x1b[3J", self.output)

    def serve_fixture(self, handler, before_listen=None, while_refused=None, *, initial_requests=1):
        server = HTTPServer(("127.0.0.1", 0), handler, bind_and_activate=False)
        self.addCleanup(server.server_close)
        server.server_bind()
        url = f"http://127.0.0.1:{server.server_port}".encode()
        if before_listen:
            before_listen(url)
        if while_refused:
            # Close the listener before replying to the last Tool request. Bind its
            # replacement immediately but do not listen until the owner exits.
            first = server
            def one_request(request, address):
                first.server_close()
                replacement.server_bind()
                handler(request, address, first)
            replacement = HTTPServer(first.server_address, handler, bind_and_activate=False)
            self.addCleanup(replacement.server_close)
            def initial():
                for _ in range(initial_requests - 1):
                    first.handle_request()
                first.finish_request = one_request
                first.handle_request()
            first.server_activate()
            once = Thread(target=initial, daemon=True)
            once.start()
            while_refused(url)
            once.join(5)
            self.assertFalse(once.is_alive())
            server = replacement
        server.server_activate()
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(thread.join)
        self.addCleanup(server.shutdown)
        return url

    def test_one_screen_across_workspace_resize_and_empty_exit(self):
        self.check_screen_resize({}, "↑↓".encode())

    def test_monochrome_screen_keeps_keyboard_hints_and_focus(self):
        self.check_screen_resize({"NO_COLOR": "1"}, b"Up/Down")
        self.assertNotRegex(bytes(self.output), rb"\x1b\[(?:\d+;)*(?:3[0-8]|4[0-8]|9[0-7]|10[0-7])(?:;\d+)*m")

    def check_screen_resize(self, env, arrows):
        self.launch(env=env)
        self.expect(b"Ask")
        self.expect(b"TUI:", b"/tui\r")
        self.expect(b"Sessions", b"/workspace\r")
        self.expect(b"Back", b"\x1bea")  # Alt+E, then a in Sessions
        self.expect(b"Recent", b"\x1b")
        self.expect(b"commands", b"\x1bw")
        termios.tcsetwinsize(self.slave, (24, 80))
        self.child.send_signal(signal.SIGWINCH)
        self.expect(b"Sidebar")
        # Wait for the resized composer to paint before sending Enter.
        self.expect(arrows, b"/")
        self.expect(b"Ask", b"minimal\r")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)
        self.assertEqual(self.output.count(ENTER), 1)
        self.assertEqual(self.output.count(LEAVE), 1)
        self.assertTrue(self.output.endswith(LEAVE))

    def test_sessions_and_command_center_before_setup(self):
        self.launch(unconfigured=True)
        self.expect(b"skip")
        self.expect(b"Ask", b"\x1b")
        self.expect(b"saved", b"/resume\r")
        self.assertFalse(list(self.home.rglob("sessions.sqlite3*")))
        self.expect(b"draft", b"/sessions\r")
        self.expect(b"Watch", b"\x0bc")  # Ctrl+K C
        self.expect(b"Rules", b"\t")
        self.expect(b"#automation", b"\x1b[C")  # History
        self.expect(b"draft", b"\x1b")
        self.expect(b"commands", b"\x1bw")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)
        self.assertFalse(list(self.home.rglob("sessions.sqlite3*")))

    def test_machines_open_local_files_from_a_narrow_window(self):
        self.launch()
        self.expect(b"Ask")
        (self.home / "place.txt").write_text("LocalPreview")
        self.expect(b"This machine", b"/machines\r")
        termios.tcsetwinsize(self.slave, (16, 54))
        self.child.send_signal(signal.SIGWINCH)
        self.expect(b"Machine")
        # Resize invalidates hit targets. Wait for the selected Files hint
        # before pressing Enter rather than racing the first narrow paint.
        self.expect(b"unchanged", b"\x1b[C")  # Sessions → Files
        self.expect(b"place.txt", b"\r")
        self.expect(b"LocalPreview", b"\r")
        self.expect(b"Ask", b"\x1b1")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)

    def test_reveal_in_files_selects_the_document_in_its_parent(self):
        self.launch()
        self.expect(b"Ask")
        folder = self.home / "src"
        folder.mkdir()
        (folder / "aa.txt").write_text("FirstSiblingBody")
        (folder / "needle.txt").write_text("PickedMiddleFile")
        (folder / "zz.txt").write_text("NextSiblingBody")
        self.expect(b"Sessions", b"/workspace\r")
        self.expect(b"PickedMiddleFile", b"\x1bOP>file src/needle.txt\r")
        self.expect(b"zz.txt", b"\x1bOP>reveal\r")
        # Down and Enter must open the sibling after needle.txt, not the first row.
        self.expect(b"NextSiblingBody", b"\x1b[B\r")
        self.expect(LEAVE, b"\x1bOP/quit\r")
        self.finished(0)

    def schedule_fixture(self, steps):
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        env = {"HOME": home.name}

        def cli(*args):
            return json.loads(subprocess.check_output(
                [AW, *args, "--output-json"], cwd=home.name, env=env,
            ))

        path = Path(home.name) / "pipeline.json"
        path.write_text(json.dumps(dict(name="demo", steps=steps)))
        pipeline = cli("pipeline", "define", path)
        binding = cli("pipeline", "bind", pipeline["pipeline_id"],
                      "--pipeline-scope", "user", "--pipeline-scope-id", "self")
        rule = cli("schedule", "define", "DailyHealth", "--schedule-binding", binding["id"],
                   "--schedule-every-seconds", "3600", "--schedule-overlap", "skip", "PrivateFixture")
        return env, cli, rule

    def test_schedule_sweep_runs_distinct_ready_rules_once(self):
        env, cli, first = self.schedule_fixture([dict(kind="emit", id="out")])
        second = cli("schedule", "define", "Second", "--schedule-binding", first["binding_id"],
                     "--schedule-every-seconds", "3600", "--schedule-overlap", "skip", "Other")
        cmd = [AW, "schedule", "run-due", "--tools-mode", "off", "--schedule-limit", "2"]
        subprocess.run(cmd, cwd=env["HOME"], env=env, check=True, capture_output=True, timeout=15)
        for rule in [first, second]:
            item, = cli("schedule", "occurrences", rule["id"])
            self.assertEqual((item["state"], item["occurrence_no"]), ("completed", 1))
        self.assertEqual(json.loads(subprocess.check_output(cmd, cwd=env["HOME"], env=env)), {"due": False})

    def test_rules_review_pause_and_resume_without_starting_a_run(self):
        env, cli, rule = self.schedule_fixture([dict(kind="emit", id="out")])
        self.launch("--model-id", "fixture", unconfigured=True, env=env)
        self.expect(b"Ask")
        self.expect(b"draft", b"/workspace\r")
        self.expect(b"UnsentText", b"UnsentText")
        self.expect(b"Watch", b"\x0bc")
        self.expect(b"DailyHealth", b"\t")
        self.expect(b"Cancel", b"\r")
        self.assertIn(rule["id"].encode(), self.output)
        self.expect(b"Upcoming", b"\x1b")
        self.expect(b"Cancel", b"\r")
        termios.tcsetwinsize(self.slave, (9, 36))
        self.child.send_signal(signal.SIGWINCH)
        self.expect(b"Enlarge")
        self.expect(b"DailyHealth", b"y\x1b")  # unseen changes cannot be confirmed
        termios.tcsetwinsize(self.slave, (20, 64))
        self.child.send_signal(signal.SIGWINCH)
        self.expect(b"Binding")
        self.expect(b"Cancel", b"\r")
        # Wait for the owner's footer, not the earlier group repaint. Diff
        # painting over “Saving schedule…” can split “Paused” or the name
        # on resume, so match the contiguous part of each completion.
        self.expect("· DailyHealth".encode(), b"y")
        self.expect(b"Cancel", b"\r")
        self.expect("Resumed ·".encode(), b"y")
        self.expect(b"UnsentText", b"\x1b")
        self.expect(LEAVE, b"\x15/quit\r")
        self.finished(0)
        self.assertNotIn(b"PrivateFixture", self.output)
        saved = cli("schedule", "show", rule["id"])
        self.assertEqual((saved["state"], saved["generation"]), ("active", 3))
        self.assertGreater(saved["next_due_at"], rule["next_due_at"])
        self.assertEqual(cli("schedule", "occurrences", rule["id"]), [])

    def test_schedule_run_due_resumes_once_after_chat_budget_is_restored(self):
        env, cli, rule = self.schedule_fixture([
            dict(kind="transform", id="prefix", transform=dict(builtin="prefix", text="Scheduled: ")),
            dict(kind="agent", id="ask", role="main"),
        ])
        requests = []
        url = self.serve_ollama(requests)
        config = Path(env["HOME"]) / ".config/abird/aw/config.toml"
        config.parent.mkdir(mode=0o700, parents=True, exist_ok=True)

        def budget(attempts):
            config.write_text(
                'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
                f'base_url="{url.decode()}"\nmodel="fixture"\n'
                f'[[chat_budget]]\nscope="task"\nattempts={attempts}\n'
            )
            config.chmod(0o600)

        def run_due(expected=0):
            result = subprocess.run([AW, "schedule", "run-due", "--tools-mode", "off"],
                                    cwd=env["HOME"], env=env, capture_output=True, text=True, timeout=15)
            self.assertEqual(result.returncode, expected, result.stderr or result.stdout)
            return result.stderr if expected else json.loads(result.stdout)

        budget(0)
        self.assertIn("Task chat attempt budget exhausted", run_due(expected=2))
        parked, = cli("schedule", "occurrences", rule["id"])
        self.assertEqual((parked["state"], parked["reason"]), ("admitted", "limit before first Agent intent"))
        self.assertEqual((parked["occurrence_no"], parked["request_id"]), (1, f"sched:{rule['id']}:1"))

        budget(2)  # Leave room for a duplicate so the cap cannot mask a replay.
        prefix, = cli("pipeline", "status", parked["pipeline_run_id"])["steps"]
        self.assertEqual((prefix["kind"], prefix["state"]), ("transform", "completed"))
        self.assertEqual(requests, [])

        done = run_due()
        run = done["run"]
        self.assertEqual((run["id"], run["request_id"]), (parked["pipeline_run_id"], parked["request_id"]))
        self.assertEqual((run["state"], run["output"]), ("completed", "OfflineAnswer"))
        self.assertEqual(done["steps"][0], prefix)
        self.assertEqual(run_due(), {"due": False})
        self.assertEqual(cli("schedule", "occurrences", rule["id"]), [dict(parked, state="completed", reason=None)])
        self.assertEqual([path for path, _ in requests], ["/api/chat"])
        self.assertEqual([m["content"] for m in requests[0][1]["messages"] if m["role"] == "user"],
                         ["Scheduled: PrivateFixture"])

    def test_watch_remembers_a_fork_without_resuming_it(self):
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        env = {"HOME": home.name}
        config = Path(home.name) / ".config/abird/aw/config.toml"

        def session(*args):
            return json.loads(subprocess.check_output(
                [AW, "session", *args, "--output-json"], cwd=home.name, env=env,
            ))

        # Seed real history without submitting a prompt or opening a provider.
        fixture = Path(home.name) / "fixture.jsonl"
        fixture.write_text(
            '{"type":"session","version":3,"id":"s","cwd":"/tmp"}\n'
            '{"type":"message","id":"00000001","parentId":null,'
            '"message":{"role":"user","content":"WatchFixture","timestamp":0}}\n'
            '{"type":"message","id":"00000002","parentId":"00000001",'
            '"message":{"role":"assistant","content":[{"type":"text","text":"ok"}],'
            '"model":"fixture","stopReason":"stop","timestamp":0}}\n'
        )
        saved = session("import", fixture)
        sid = saved["session"]["id"]
        fork = session("fork", sid, "ReviewFork")

        def enter():
            self.launch("--model-id", "fixture", unconfigured=True, env=env)
            self.expect(b"Ask")
            self.expect(b"ReviewFork", b"/sessions\r")

        def leave():
            self.expect(b"ReviewFork", b"\x1b")
            self.expect(b"commands", b"\x1bw")
            self.expect(LEAVE, b"/quit\r")
            self.finished(0)
            return tomllib.loads(config.read_text()).get("workspace_watch", [])

        enter()
        self.expect("★".encode(), b"jjw")  # title → Main → fork
        self.expect(b"Watch", b"\x0bc")
        self.expect(b"ReviewFork", b"/reviewfork\r")  # search reveals non-primary branches
        self.expect(b"Watch", b"\x1b")  # clear the filter before changing views
        self.expect(b"ReviewFork", b"\x1b[D")
        entry, = leave()
        self.assertEqual(set(entry), {"store", "actor", "session", "branch"})
        self.assertEqual((entry["session"], entry["branch"]), (sid, fork["branch"]["id"]))

        enter()
        self.expect(b"Watch", b"\x0bc")
        self.expect(b"ReviewFork", b"\x1b[D")
        self.expect(b"Nothing", b" ")  # differential paint skips unchanged spaces
        self.assertEqual(leave(), [])

    def test_browse_before_setup_and_cancel_first_send(self):
        self.launch("w", unconfigured=True)
        self.expect(b"example.txt")
        self.assertNotIn(b"Connections", self.output)
        termios.tcsetwinsize(self.slave, (24, 80))
        self.child.send_signal(signal.SIGWINCH)
        self.expect(b"Main")
        self.expect(b"PreviewOnly", b"\r")
        self.expect(b"Start here", b"\x1b")
        self.start_here()
        # Wait for the empty manager's body, not a Connections shortcut or title.
        self.expect(b"endpoint.", b"UnsentDraft\r")
        self.assertIn(b"Connections", self.output)
        self.expect(b"UnsentDraft", b"\x1b")
        self.expect(b"Ask", b"\x15")  # clear the draft, not the owner refresh
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)
        self.assertFalse(list(self.home.rglob("sessions.sqlite3*")))
        self.assertFalse(self.config.exists())

    def test_browse_does_not_require_the_configured_key(self):
        self.launch("w", unconfigured=True, config=(
            'default_profile="unavailable"\n[profiles.unavailable]\nkind="openai"\n'
            'base_url="https://example.invalid/v1"\nmodel="fixture"\n'
            'api_key_id="12345678901234567890123456789012"\n'
        ))
        self.expect(b"example.txt")
        self.expect(b"PreviewOnly", b"\x1b[B\r")  # skip .config/
        self.expect(LEAVE, b"\x1bOP/quit\r")
        self.finished(0)
        self.assertFalse(list(self.home.rglob("sessions.sqlite3*")))
        self.assertFalse((self.home / ".local/state/abird/aw/connections").exists())

    def serve_ollama(self, requests, *calls, copies=1, before_reply=None, before_listen=None, while_refused=None, progress=""):
        replies = iter(calls)

        class Ollama(BaseHTTPRequestHandler):
            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                requests.append((self.path, body))
                call = next(replies, None)
                if before_reply and before_reply(len(requests)):
                    return  # the fixture client has disconnected
                stream = body.get("stream", True)
                self.send_response(200)
                self.send_header("Content-Type", "application/x-ndjson" if stream else "application/json")
                self.end_headers()
                reply = dict(model="fixture", created_at="2025-01-01T00:00:00Z",
                             message=dict(role="assistant", content="OfflineAnswer"), done=False)
                if call:
                    reply["message"].update(content=progress, tool_calls=[{"function": call}] * copies)
                if stream:
                    self.wfile.write(json.dumps(reply).encode() + b"\n")
                    reply["message"] = dict(role="assistant", content="")
                reply.update(done=True, done_reason="stop", prompt_eval_count=2, eval_count=1)
                self.wfile.write(json.dumps(reply).encode() + b"\n")

            def log_message(self, *args):
                pass

        return self.serve_fixture(Ollama, before_listen, while_refused, initial_requests=len(calls) or 1)

    def test_touched_files_open_only_observed_paths_and_keep_the_draft(self):
        requests = []
        url = self.serve_ollama(requests, dict(name="read", arguments=dict(path="note.txt")))
        with tempfile.TemporaryDirectory() as project:
            folder = Path(project)
            (folder / "note.txt").write_text("ObservedPage")
            (folder / "other.txt").write_text("UnrelatedPage")
            self.launch("--ui-mode", "workspace", "--tools-mode", "read-only",
                        "--tools-allow", "read", cwd=folder, config=(
                            'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
                            f'base_url="{url.decode()}"\nmodel="fixture"\n'
                        ))
            self.expect(b"other.txt")
            self.start_here()
            # Finished status; the outcome can be a differential repaint.
            self.expect(b"Turn 1:", b"inspect\r")
            self.assertEqual(len(requests), 2)
            self.assertIn("ObservedPage", json.dumps(requests[1][1]))
            self.assertNotIn("UnrelatedPage", json.dumps(requests))
            self.expect(b"KeepDraft", b"KeepDraft")
            self.expect(b"Local prompts", b"\x1bef")
            self.expect(b"No matches", b"/other\r")
            self.expect(b"note.txt", b"/\x15note\r")
            self.expect(b"ObservedPage", b"\r")
            self.expect(b"succeeded", b"\x1bwa")
            self.expect(b"Esc Back", b"\x1b[A\r")
            self.expect(b"succeeded", b"\x1b")
            self.expect(b"ObservedPage", b"\x1b")
            self.expect(b"All files", b"\x1bef")
            # Memory-only history has no SQLite publication owner.
            self.expect(b"published", b"\x1bOP!Activity\r")
            self.expect(b"unavailable", b"b")
            self.expect(b"KeepDraft", b"\x1bOP!Conversation\r")
            self.expect(b"quit-discard", b"\x1bOP/quit\r")
            self.expect(LEAVE, b"\x1bOP/quit-discard\r")
            self.finished(0)
            self.assertEqual(len(requests), 2)

    def test_activity_rechecks_the_original_running_process_without_reading_output(self):
        self.check_running_job(graph=False)

    def test_activity_shows_the_pending_graph_dependency_without_reading_output(self):
        self.check_running_job(graph=True)

    def check_running_job(self, *, graph):
        bash = self.system_bash()
        requests = []
        command = 'read -r line < note.txt && echo "$line" && read -r -t 15 < gate'
        if graph:
            call = dict(name="batch", arguments=dict(background=True, ops=[
                ["bash", dict(command=command)], ["read", {"path": "note.txt"}, "1.ok"],
            ]))
        else:
            call = dict(name="bash", arguments=dict(command=command, background=True))
        url = self.serve_ollama(requests, call)
        with tempfile.TemporaryDirectory() as project:
            folder = Path(project)
            (folder / "note.txt").write_text("PrivateProcessBytes\n")
            os.mkfifo(folder / "gate")
            # Neither end waits for a peer to open. The shell read has its own deadline.
            fd = os.open(folder / "gate", os.O_RDWR | os.O_NONBLOCK)
            with os.fdopen(fd, "wb", buffering=0) as gate:
                self.launch("--ui-mode", "workspace", "--tools-mode", "full",
                            "--tools-allow", "bash,batch,read" if graph else "bash", "--tools-bash", bash,
                            cwd=folder, unconfigured=True, config=(
                                'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
                                f'base_url="{url.decode()}"\nmodel="fixture"\n'
                            ))
                self.expect(b"note.txt")
                self.start_here()
                self.expect(b"\x1b[32;1HTurn 1:", b"launch\r")  # idle, not just history publication
                self.expect(b"published", b"\x1bOP!Activity\r")
                receipt = next(m["content"] for m in requests[1][1]["messages"] if m["role"] == "tool")
                job = receipt.split()[0].rsplit("/", 1)[-1]
                self.assertTrue(job.startswith("j:"), receipt)
                suffix = f"/t:1/{job}".encode()
                start = len(self.output)
                self.expect(suffix, b"b")
                self.assertIn(b"Graph" if graph else b"Process", self.output[start:])
                self.assertIn(b"0/2" if graph else b"0/1", self.output[start:])
                if graph:
                    gap = rb"(?: +|\x1b\[\d+;\d+H)"
                    self.assertRegex(self.output[start:], gap.join(b"depends on 1: ok".split()))
                    self.assertRegex(self.output[start:], gap.join(b"awaiting results from 1".split()))
                gate.write(b"finish\n")
                self.expect(b"launch", b"\r")
                self.expect(b"/t:1/j:", b"\x1b")
                self.expect(b"ok", b"b")
                self.expect(b"launch", b"\r")
                self.expect(b"/t:1/j:", b"\x1b")
                # The transcript includes the Job ID. Esc need not repaint
                # every matching digit. Resize to verify the whole reference.
                start = len(self.output)
                termios.tcsetwinsize(self.slave, (30, 105))
                self.child.send_signal(signal.SIGWINCH)
                self.expect(suffix)
                self.assertIn(b"settled", self.output[start:])
                self.assertNotIn(b"unsettled", self.output[start:])
                self.assertIn(b"2/2" if graph else b"1/1", self.output[start:])
                self.assertNotIn(b"awaiting", self.output[start:])
                self.expect(LEAVE, b"\x1bOP/quit\r")
                self.finished(0)
        self.assertEqual(len(requests), 2)
        self.assertNotIn("PrivateProcessBytes", json.dumps(requests))
        self.assertNotIn(b"PrivateProcessBytes", self.output)

    def start_read_graphs(self, folder, copies=1, *, before_reply=None):
        requests = []
        url = self.serve_ollama(requests, dict(name="batch", arguments=dict(
            background=True, ops=[["read", {"path": "note.txt"}]],
        )), copies=copies, before_reply=before_reply)
        (folder / "note.txt").write_text("NotStatusMetadata")
        self.launch("--ui-mode", "workspace", "--tools-mode", "read-only",
                    "--tools-allow", "read,batch", cwd=folder, unconfigured=True,
                    env={"NO_COLOR": "1"}, config=(
                        'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
                        f'base_url="{url.decode()}"\nmodel="fixture"\n'
                    ))
        self.expect(b"note.txt")
        self.start_here()
        # History and Touched may publish while the owner is still busy.
        # Only the idle footer loses the “Now” prefix and starts at column 1.
        start = len(self.output)
        self.expect(b"\x1b[32;1HTurn 1:", b"inspect\r")
        self.assertIn(b"f Touched", self.output[start:])
        return requests

    def test_activity_keeps_job_checks_idle_only(self):
        held, release = Event(), Event()

        def before_reply(request):
            if request == 3:
                held.set()
                release.wait(20)

        with tempfile.TemporaryDirectory() as project:
            requests = self.start_read_graphs(Path(project), before_reply=before_reply)
            receipt = next(m["content"] for m in requests[1][1]["messages"] if m["role"] == "tool")
            suffix = f"/t:1/{receipt.split()[0].rsplit('/', 1)[-1]}".encode()
            os.write(self.master, b"continue\r")
            try:
                self.assertTrue(held.wait(6))
                # Paste as one edit; the busy spinner can split typed-key paints.
                self.expect(b"KeepDraft", b"\x1b[200~KeepDraft\x1b[201~")
                start = len(self.output)
                self.expect(b"idle", b"\x1bOP!Activity\r")
                self.assertIn(b"busy", self.output[start:])
                # Switching filters confirms b was processed before release.
                self.expect(b"Problems", b"bf")
                self.expect(b"batch", b"f")
                self.assertNotIn(b"b Jobs", self.output[start:])
            finally:
                release.set()
            self.expect(b"b Jobs for Turn 2")
            self.assertNotIn(b"conflict", self.output[start:])
            self.assertNotIn(suffix, self.output[start:])
            self.expect(b"Graph", b"\x1b[A\x1b[Ab")
            # Repaint the full reference; unchanged cells can split the random Job ID.
            termios.tcsetwinsize(self.slave, (32, 252))
            self.child.send_signal(signal.SIGWINCH)
            self.expect(suffix)
            self.expect(b"KeepDraft", b"\r")
            self.expect(LEAVE, b"\x1bOP/quit-discard\r")
            self.finished(0)
        self.assertEqual(len(requests), 3)
        self.assertNotIn("NotStatusMetadata", json.dumps(requests))
        self.assertNotIn(b"NotStatusMetadata", self.output)

    def test_activity_pages_published_jobs_without_reading_their_output(self):
        with tempfile.TemporaryDirectory() as project:
            requests = self.start_read_graphs(Path(project), copies=9)
            receipts = [m["content"] for m in requests[1][1]["messages"] if m["role"] == "tool"]
            suffixes = {f"/t:1/{r.split()[0].rsplit('/', 1)[-1]}".encode() for r in receipts}
            self.assertEqual(len(suffixes), 9)
            self.expect(b"KeepDraft", b"KeepDraft")
            # Fit the complete references and both ends of the page in one paint.
            termios.tcsetwinsize(self.slave, (54, 252))
            self.child.send_signal(signal.SIGWINCH)
            self.expect(b"KeepDraft")
            self.expect(b"published", b"\x1bOP!Activity\r")
            start = len(self.output)
            self.expect(b"More", b"b")
            first = {s for s in suffixes if s in self.output[start:]}
            self.assertEqual(len(first), 8)
            last, = suffixes - first
            self.expect(b"First", b"n")  # The b action changed to First page.
            # The first Job shares a prefix with the old row. Reopen from
            # Conversation to see the full reference, not a partial repaint.
            self.expect(b"KeepDraft", b"\r")
            start = len(self.output)
            self.expect(last, b"\x1b")
            self.assertFalse(any(s in self.output[start:] for s in first))
            self.assertNotIn(b"Next", self.output[start:])
            self.expect(b"More", b"b")  # restart at the first page
            # A resize repaints all identifiers, including any unchanged prefix.
            start = len(self.output)
            termios.tcsetwinsize(self.slave, (52, 252))
            self.child.send_signal(signal.SIGWINCH)
            self.expect(b"More")
            self.assertEqual({s for s in suffixes if s in self.output[start:]}, first)
            # Down scrolls the list, not its sole Turn link.
            start = len(self.output)
            termios.tcsetwinsize(self.slave, (18, 252))
            self.child.send_signal(signal.SIGWINCH)
            self.expect(b"Graph")
            self.assertNotIn(b"More", self.output[start:])
            self.expect(b"More", b"\x1b[B" * 18)
            self.expect(LEAVE, b"\x1bOP/quit-discard\r")
            self.finished(0)
        self.assertEqual(len(requests), 2)
        self.assertNotIn("NotStatusMetadata", json.dumps(requests))
        self.assertNotIn(b"NotStatusMetadata", self.output)

    def test_activity_checks_only_jobs_published_by_the_selected_turn(self):
        with tempfile.TemporaryDirectory() as project:
            requests = self.start_read_graphs(Path(project))
            self.expect(b"Turn 2:", b"continue\r")
            self.expect(b"KeepDraft", b"KeepDraft")
            termios.tcsetwinsize(self.slave, (24, 80))
            self.child.send_signal(signal.SIGWINCH)
            self.expect(b"KeepDraft")  # Wait for the resized composer before F1.
            self.expect(b"published", b"\x1bOP!Activity\r")
            start = len(self.output)
            self.expect(b"page", b"b")  # Turn 2 has no published Jobs.
            self.assertNotIn(b"/t:1/j:", self.output[start:])
            self.expect(b"batch", b"\x1b")
            # The preceding tool belongs to Turn 1, not the latest Turn.
            start = len(self.output)
            self.expect(b"/t:1/j:", b"\x1b[Ab")
            self.assertIn(b"Graph", self.output[start:])
            self.assertIn(b"1/1", self.output[start:])
            self.expect(b"KeepDraft", b"\r")
            self.expect(b"/t:1/j:", b"\x1b")
            self.expect(b"batch", b"\x1b")
            # Back restores the tool row. Down must reach Turn 2, not the
            # tool we just left (which would show the Graph again).
            start = len(self.output)
            self.expect(b"page", b"\x1b[Bb")
            self.assertNotIn(b"/t:1/j:", self.output[start:])
            self.assertNotIn(b"NotStatusMetadata", self.output)
            self.expect(LEAVE, b"\x1bOP/quit-discard\r")
            self.finished(0)
        self.assertEqual(len(requests), 3)
        self.assertNotIn("NotStatusMetadata", json.dumps(requests))

    def start_edit_batch(self, folder, url, env=None, *, saved=False):
        self.launch("--ui-mode", "workspace", "--tools-mode", "rw",
                    "--tools-allow", "edit,batch", unconfigured=saved, cwd=folder, env=env, config=(
                        'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
                        f'base_url="{url.decode()}"\nmodel="fixture"\n'
                    ))
        self.expect(b"note.txt")
        self.start_here()
        self.expect(b"\x1b[32;1HTurn 1:" if saved else b"Turn 1:", b"revise\r")

    def test_changed_recheck_reaches_the_selected_edit_past_the_read_limit(self):
        requests = []
        names = ["note.txt", *(f"p{i:02}.txt" for i in range(32))]
        url = self.serve_ollama(requests, dict(name="batch", arguments=dict(ops=[
            ["edit", {"path": name, "edits": [["initial", "updated"]]}] for name in names
        ])))
        with tempfile.TemporaryDirectory() as project:
            folder = Path(project)
            for name in names:
                (folder / name).write_text("initial")
            self.start_edit_batch(folder, url)
            self.assertTrue(all((folder / name).read_text() == "updated" for name in names))
            start = len(self.output)
            self.expect(b"Changed  note.txt", b"\x1bec")
            self.assertIn(b"partial", self.output[start:])
            self.expect(b"unavailable", b"/p31\r")
            last = folder / "p31.txt"
            last.write_text("EXTERNAL_ZZ")
            self.expect(b"Other", b"c")
            self.expect(b"EXTERNAL_ZZ", b"\r")
            # The selected file uses one of the 32 reads, not a 33rd read.
            self.expect(b"Edited", b"/\x15p30\r")
            self.expect(b"Other", b"/\x15p31\r")
            last.write_text("initial")
            self.expect(b"No matches", b"c")
            self.expect(LEAVE, b"\x1bOP/quit\r")
            self.finished(0)
        self.assertEqual(len(requests), 2)
        self.assertNotIn("EXTERNAL_ZZ", json.dumps(requests))

    def test_changed_recheck_follows_the_file_not_its_row(self):
        requests = []
        names = ["first.txt", "note.txt", "third.txt"]
        url = self.serve_ollama(requests, dict(name="batch", arguments=dict(ops=[
            ["edit", {"path": name, "edits": [["initial", "updated"]]}] for name in names
        ])))
        with tempfile.TemporaryDirectory() as project:
            folder = Path(project)
            for name in names:
                (folder / name).write_text("initial")
            self.start_edit_batch(folder, url)
            self.expect(b"third.txt", b"\x1bec")
            self.expect(b"note.txt", b"j")
            # Restore the row before the selection. A numeric index would
            # now open third.txt, not the independently edited note.
            (folder / "first.txt").write_text("initial")
            (folder / "note.txt").write_text("SelectedChange")
            self.expect(b"Mixed", b"c")
            self.expect(b"Regular", b"\x1b1")  # Sessions
            self.expect(b"Recheck", b"\x1b2")  # Files
            self.expect(b"SelectedChange", b"\r")
            # Touched keeps its own cursor. Reinserting the first row
            # there must not shift the Changed selection on return.
            self.expect(b"initial", b"f\r")
            (folder / "first.txt").write_text("updated")
            self.expect(b"Mixed", b"c")
            self.expect(b"SelectedChange", b"\r")
            self.expect(LEAVE, b"\x1bOP/quit\r")
            self.finished(0)
        self.assertEqual(len(requests), 2)
        self.assertNotIn("SelectedChange", json.dumps(requests))

    def test_git_reviews_do_not_retarget_the_observed_launch_file(self):
        requests = []
        url = self.serve_ollama(requests, dict(name="batch", arguments=dict(ops=[
            ["edit", {"path": "note.txt", "edits": [["initial", "LaunchEdit"]]}],
        ])))
        with tempfile.TemporaryDirectory() as project:
            root = Path(project)
            launch, linked, other = root / "launch", root / "side", root / "other"
            for repo in (launch, other):
                repo.mkdir()
                (repo / "note.txt").write_text("initial\n")
                env = self.git_fixture(repo, "note.txt")
            subprocess.run([env["AW_GIT"], "worktree", "add", "-qb", "linkedB", linked],
                           env={**env, "HOME": project}, cwd=launch, check=True)
            (linked / "note.txt").write_text("SIDE_BETA\n")
            (other / "note.txt").write_text("THIRD_DOC\n")
            plain = root / "plain"
            plain.mkdir()
            (plain / "note.txt").write_text("TemporaryCopy\n")
            indexes = (launch / ".git/index", launch / ".git/worktrees/side/index",
                       other / ".git/index")
            before = [path.read_bytes() for path in indexes]

            self.start_edit_batch(launch, url, env)
            self.expect(b"KeepDraft", b"KeepDraft")
            self.expect(b"linkedB", b"\x1bOP>git worktrees\r")
            self.expect(b"* linkedB", b"j\r")
            self.expect(b"Unstaged", b"\x1bOP>git changes\r")
            self.expect(b"SIDE_BETA", b"j\r")
            self.expect(b"Unstaged (1)", b"\x1bOP>git-open " + os.fsencode(other) + b"\r")
            self.expect(b"THIRD_DOC", b"j\r")
            self.expect(b"Touched", b"\x1b[101;6u")  # Ctrl+Shift+E: Files
            start = len(self.output)
            self.expect(b"note.txt", b"c")
            self.assertRegex(self.output[start:], rb"Changed(?: +|\x1b\[\d+;\d+H)note\.txt")
            self.expect(b"LaunchEdit", b"\r")
            self.expect(b"note.txt", b"\x1bOP>files-open " + os.fsencode(plain) + b"\r")
            self.expect(b"TemporaryCopy", b"\r")
            self.expect(b"KeepDraft", b"\x1bOP!Conversation\r")
            self.assertEqual(len(requests), 2)
            self.expect(b"Turn 2:", b"\r")
            self.expect(LEAVE, b"\x1bOP/quit\r")
            self.finished(0)
            self.assertEqual([path.read_bytes() for path in indexes], before)
            self.assertEqual([(repo / "note.txt").read_text() for repo in (launch, linked, other)],
                             ["LaunchEdit\n", "SIDE_BETA\n", "THIRD_DOC\n"])
            self.assertEqual((plain / "note.txt").read_text(), "TemporaryCopy\n")
        self.assertEqual(len(requests), 3)
        self.assertEqual(requests[2][1]["messages"][-1]["content"], "KeepDraft")
        sent = json.dumps(requests)
        for private in ("SIDE_BETA", "THIRD_DOC", "TemporaryCopy", str(linked), str(other), str(plain)):
            self.assertNotIn(private, sent)

    def test_changed_tracks_only_the_successful_edit_in_a_mixed_batch(self):
        requests = []
        url = self.serve_ollama(requests, dict(name="batch", arguments=dict(ops=[
            ["edit", {"path": "miss.txt", "edits": [["absent", "wrong"]]}],
            ["edit", {"path": "note.txt", "edits": [["initial", "revised"]]}, "1.fail"],
        ])))
        project = tempfile.TemporaryDirectory()
        self.addCleanup(project.cleanup)
        folder = Path(project.name)
        note = folder / "note.txt"
        note.write_text("HeadVersion")
        miss = folder / "miss.txt"
        miss.write_text("untouched")
        env = self.git_fixture(folder, note.name, miss.name)
        note.write_text("INDEX_V1")
        subprocess.run([env["AW_GIT"], "add", note.name], env={**env, "HOME": str(folder)},
                       cwd=folder, check=True)
        index = folder / ".git/index"
        original = index.read_bytes()
        note.write_text("initial")  # Already dirty before the observed edit.
        self.start_edit_batch(folder, url, env, saved=True)
        self.assertEqual(miss.read_text(), "untouched")
        self.assertEqual(note.read_text(), "revised")
        self.assertIn("mixed ok=1 fail=1", json.dumps(requests[1][1]))
        self.expect(b"Changed  note.txt", b"\x1bec")
        note.write_text("concurrent")
        self.expect(b"Mixed", b"c")
        moved = folder / "moved.txt"
        note.rename(moved)
        self.expect(b"Edited", b"c")
        note.write_text("initial")
        self.expect(b"outstanding", b"c")
        self.expect(b"edit  note.txt", b"f")  # still in Touched after restoration
        self.expect(b"No matches", b"/m\r")  # neither miss.txt nor moved.txt
        self.expect(b"note.txt", b"/\x15note\r")
        self.expect(b"initial", b"\r")
        # File Activity compares the held preview, not the current path.
        note.write_text("revised")
        start = len(self.output)
        self.expect(b"before", b"\x1bwa")
        # Differential repaint can move the cursor instead of printing the space.
        gap = rb"(?: +|\x1b\[\d+;\d+H)"
        comparison = rb"Preview" + gap + rb"matches" + gap
        self.assertRegex(self.output[start:], comparison + b"before")
        self.assertIn(b'"initial"', self.output[start:])
        self.assertIn(b'"revised"', self.output[start:])
        self.assertNotIn(b"wrong", self.output[start:])
        self.assertIn(b"failed", self.output[start:])
        self.assertRegex(self.output[start:], rb"node" + gap + rb"2\b")

        # A node observation does not imply the synchronous Graph was published.
        self.expect(b"b Jobs", b"\x1b[A")
        start = len(self.output)
        self.expect(b"page", b"b")
        self.assertNotIn(b"/t:1/j:", self.output[start:])
        self.expect(b"failed", b"\x1b")
        self.expect(b"mixed", b"\r")  # the same Batch is still selected
        self.expect(b"failed", b"\x1b")
        self.expect(b"initial", b"\x1b")

        # Refresh replaces both the displayed source and its comparison.
        self.expect(b"revised", b"\x12")  # Ctrl+R
        start = len(self.output)
        self.expect(b"after", b"a")
        self.assertRegex(self.output[start:], comparison + b"after")
        self.expect(b"revised", b"\x1b")
        note.write_text("initial")

        # A restored edit still has two independent Git diffs.
        self.expect(b"moved.txt", b"\x1bOP>git changes\r")
        start = len(self.output)
        self.expect(b"INDEX_V1", b"\x1b[B\r")  # HEAD → index
        self.assertIn(b"HeadVersion", self.output[start:])
        start = len(self.output)
        self.expect(b"initial", b"\x1b[B\x1b[B\r")  # index → working tree
        self.assertIn(b"INDEX_V1", self.output[start:])
        start = len(self.output)
        self.expect(b"edit  note.txt", b"\x1b2")  # return to the filtered Touched pane
        self.assertIn(b": note", self.output[start:])
        self.expect(b"node", b"\r\x1bwa")  # open the same file and its Activity
        self.expect(LEAVE, b"\x1bOP/quit\r")
        self.finished(0)
        self.assertEqual(index.read_bytes(), original)
        self.assertEqual(note.read_text(), "initial")
        self.assertEqual(moved.read_text(), "concurrent")
        self.assertEqual(len(requests), 2)
        sent = json.dumps(requests)
        for private in ("HeadVersion", "INDEX_V1", "concurrent", "moved.txt"):
            self.assertNotIn(private, sent)

    def test_browse_before_setup_and_send_first_draft_with_pinned_file(self):
        requests = []
        url = self.serve_ollama(requests)
        project = tempfile.TemporaryDirectory()
        self.addCleanup(project.cleanup)
        folder = Path(project.name)
        (folder / "alpha.txt").write_text("PinnedOnly")
        # Avoid repaint holes where the folded explorer had matching cells.
        (folder / "beta.txt").write_text("BETA_PAGE")
        self.launch("w", unconfigured=True, cwd=folder, config=(
            '[model_policy.workspaces."another".all.defaults]\nmax_tokens=1200\n'
            '[ui]\nstatus_lines=[{region="fullscreen-status",items=["state"]}]\n'
        ))
        self.expect(b"beta.txt")
        termios.tcsetwinsize(self.slave, (24, 80))
        self.child.send_signal(signal.SIGWINCH)
        self.expect(b"Main")
        self.expect(b"PinnedOnly", b"\r")
        self.expect(b"Start here", b"\x1bOP>pin\r\x1be")
        self.start_here()
        self.expect(b"endpoint.", b"FirstDraft\r")
        self.expect(b"FirstDraft", b"\x1b")
        self.assertFalse(list(self.home.rglob("sessions.sqlite3*")))
        self.expect(b"endpoint.", b"\r")
        self.expect(b"choices", b"a")
        self.expect(b"Paste or type", b"ollama local\r\x15desk\r\x15" + url + b"\r")
        self.expect(b"Saved", b"\rfixture\r\r")
        self.expect(b"confirm", b"u")
        # The draft can paint before the owner refresh settles. The custom
        # footer shows “ready” even if both arrive in the same PTY read.
        start = len(self.output)
        self.expect(b"ready", b"y")
        self.assertIn(b"FirstDraft", self.output[start:])
        self.assertEqual(requests, [])
        # Completion and saved title can both precede idle. Only the idle
        # footer drops “Now” and starts at column 1, as in start_read_graphs.
        self.expect(b"\x1b[24;1HTurn 1: Completed", b"Reviewed\r")
        self.assertIn(b"OfflineAnswer", self.output)

        # A new preview would replace alpha if setup or first send lost its pin.
        self.expect(b"beta.txt", b"\x1be")
        self.expect(b"BETA_PAGE", b"\x1b[B\r")
        self.expect(b"PinnedOnly", b"\x1bOP!alpha.txt\r")
        self.expect(LEAVE, b"\x1bOP/quit\r")
        self.finished(0)
        self.assertEqual([path for path, _ in requests], ["/api/chat"])
        body = requests[0][1]
        self.assertEqual(body["model"], "fixture")
        self.assertEqual([m["content"] for m in body["messages"] if m["role"] == "user"],
                         ["FirstDraftReviewed"])
        self.assertNotIn("PinnedOnly", json.dumps(body))
        database, = self.home.rglob("sessions.sqlite3")
        with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as db:
            (value,), = db.execute("SELECT binding_json FROM sessions")
            binding = json.loads(value)
            self.assertEqual(Path(binding["working_directory"]), folder.resolve())
            self.assertEqual(Path(binding["tool_root"]), folder.resolve())
            self.assertEqual(db.execute("SELECT count(*) FROM nodes WHERE kind='turn'").fetchone(), (1,))

    def git_fixture(self, root, *paths):
        env = {"AW_GIT": shutil.which("git"), "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null"}
        for args in (("init", "-qb", "ui/preview"), ("add", *paths),
                     ("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "base")):
            subprocess.run([env["AW_GIT"], *args], env={**env, "HOME": str(root)}, cwd=root, check=True)
        return env

    def test_committed_source_stays_in_the_git_navigator(self):
        with tempfile.TemporaryDirectory() as project:
            root = Path(project)
            path = root / "pinned.txt"
            path.write_text("FromCommit\n" + "line\n" * 45 + "EndOfBlob\n")
            env = self.git_fixture(root, path.name)
            path.write_text("LiveOnly\n")
            index = root / ".git/index"
            original = index.read_bytes()

            self.launch("w", unconfigured=True, cwd=root, env=env)
            self.expect(b"pinned.txt")
            self.expect(b"* ui/preview", b"\x1bOP>git branches\r")
            self.expect(b"pinned.txt", b"v")
            self.expect(b"FromCommit", b"\r")
            self.expect(b"EndOfBlob", b"\x1b[F")
            self.expect(b"Open", b"\x1b")
            self.expect(b"Compare", b"\x1b")
            self.expect(b"pinned.txt", b"H")
            self.expect(b"FromCommit", b"\r")
            self.expect(LEAVE, b"\x1bOP/quit\r")
            self.finished(0)
            self.assertNotIn(b"LiveOnly", self.output)
            self.assertFalse(list(self.home.rglob("sessions.sqlite3*")))
            self.assertEqual(index.read_bytes(), original)
            self.assertEqual(path.read_text(), "LiveOnly\n")

    def test_cold_subdirectory_keeps_files_local_while_reviewing_git(self):
        project = tempfile.TemporaryDirectory()
        self.addCleanup(project.cleanup)
        repo = Path(project.name)
        folder = repo / "src"
        folder.mkdir()
        path = folder / "one.txt"
        path.write_text("IndexOnly\n")
        (repo / "sibling.txt").write_text("OutsideFilesRoot\n")
        env = self.git_fixture(repo, "src/one.txt", "sibling.txt")
        path.write_text("WorkingCopy\n")
        index = repo / ".git/index"
        original = index.read_bytes()

        self.launch("w", unconfigured=True, cwd=folder, env=env)
        self.expect(b"one.txt")
        self.expect(b"WorkingCopy", b"\r")
        self.assertNotIn(b"sibling.txt", self.output)
        self.expect(b"src/one.txt", b"\x1bOP>git changes\r")
        self.expect(b"IndexOnly", b"\x1b[B\r")
        self.expect(b"* ui/preview", b"\x1bOP>git worktrees\r")
        termios.tcsetwinsize(self.slave, (24, 80))
        self.child.send_signal(signal.SIGWINCH)
        self.expect(b"* ui/preview")
        self.expect(b"* ui/preview", b"\x1bOP>git branches\r")
        self.expect(LEAVE, b"\x1bOP/quit\r")
        self.finished(0)
        self.assertNotIn(b"OutsideFilesRoot", self.output)
        self.assertFalse(list(self.home.rglob("sessions.sqlite3*")))
        self.assertEqual(index.read_bytes(), original)
        self.assertEqual(path.read_text(), "WorkingCopy\n")

    def test_saved_shell_is_launched_only_for_new_workspace_terminals(self):
        self.launch()
        self.expect(b"Ask")
        shell = self.home / "test shell"
        shell.write_text("#!/bin/sh\nprintf 'SHELL_ARGS=%s\\n' \"$#\"\n")
        shell.chmod(0o700)
        self.expect(b"Connections", b"/settings\r")
        # The editor repaints its save hint; unchanged cells can split the help text.
        self.expect(b"save", b"shell\r")
        self.expect(b"shell", b"\x1b[200~" + os.fsencode(shell) + b"\x1b[201~")
        self.expect(b"Choose", b"\r")
        self.expect(b"Ask", b"\x1b")
        # The sidebar header paints before the owner's initial refresh settles.
        self.expect(b"draft", b"/workspace\r")
        self.assertNotIn(b"SHELL_ARGS=", self.output)
        self.expect(b"Exited(0)", b"\x1bOP>terminal-start\r")
        self.assertIn(b"SHELL_ARGS=0", self.output)
        self.expect(b"Ask", b"\x1b1")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)
        self.assertEqual(tomllib.loads(self.config.read_text())["ui"]["terminal_shell"], str(shell))

    def test_workspace_reports_rejected_bash_pin_and_restores_draft(self):
        self.launch("--tools-mode", "full", "--tools-allow", "bash",
                    "--tools-bash", "/missing/aw-test/bash")
        self.expect(b"Ask")
        self.expect(b"draft", b"/workspace\r")
        self.expect(b"AW_BASH", b"UnsentQuestion\r")
        self.assertIn(b"Request rejected", self.output)
        self.expect(b"Ask", b"\x15")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)

    def system_bash(self):
        for path in ("/bin/bash", "/usr/bin/bash", "/run/current-system/sw/bin/bash"):
            if os.access(path, os.X_OK):
                return path
        self.skipTest("no system Bash")

    def test_user_and_clean_terminals_are_independent_of_agent_bash(self):
        bash = self.system_bash()
        self.launch("--tools-bash", "/missing/agent/bash",
                    env={"SHELL": bash, "AW_TEST_SECRET": "must-not-inherit"})
        (self.home / ".bashrc").write_text('echo "USER_RC:$AW_TEST_SECRET:ready"\n')
        self.expect(b"Ask")
        self.expect(b"draft", b"/workspace\r")
        self.expect(b"USER_RC::ready", b"\x1bOP>terminal-start\r")
        self.expect(b"Exited(0)", b"exit\r")
        start = len(self.output)
        self.expect(b"Running", b"\x1bOP>terminal-start-clean\r")
        self.expect(b"Exited(0)", b"exit\r")
        self.assertNotIn(b"USER_RC", self.output[start:])
        self.expect(b"Ask", b"\x1b1")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)

    def test_ssh_terminal_needs_visible_consent_and_current_private_profile(self):
        with tempfile.TemporaryDirectory() as tmp:
            profile = Path(tmp).resolve() / "ssh.json"
            endpoint = "https://example.invalid/worker"
            policy = dict(execution_site="builder=worker", endpoint=endpoint,
                          host="127.0.0.1", user="test", port=2222,
                          session=dict(kind="sandbox", subsystem="test-pty",
                                       shell="bash", directory="/workspace"))
            profile.write_text(json.dumps(policy))
            profile.chmod(0o600)
            self.launch("--mcp-http", f"worker={endpoint}", "--mcp-auth-env", "worker=TEST_TOKEN",
                        "--mcp-execution-site", "builder=worker", "--workspace-ssh-terminal", profile)
            self.expect(b"Ask")
            self.expect(b"draft", b"/workspace\r")
            self.expect(b"independent", b"\x1bOP>terminal-start-host\r")
            self.expect(b"test-pty", b"\x1bOP>terminal-start\r")
            self.assertIn(b"test@127.0.0.1:2222", self.output)
            self.expect(b"cancelled", b"\x1b")
            self.expect(b"test-pty", b"\x1bOP>terminal-start\r")
            # Withdrawal between paint and approval must never reach OpenSSH.
            profile.unlink()
            self.expect(b"unavailable", b"y")
            self.assertNotIn(b"Running", self.output)
            self.expect(LEAVE, b"/quit\r")
            self.finished(0)

    def test_subscription_handoff_is_private_and_cancellable_without_a_browser(self):
        # Never start a desktop browser. No OAuth callback or token exchange.
        self.launch(unconfigured=True, env={"PATH": "/nonexistent"})
        self.expect(b"skip")
        start = len(self.output)
        self.expect(b"unavailable", b"chatgpt\r")
        self.assertIn(b"Open", self.output[start:])
        self.assertNotIn(b"code_challenge", self.output)
        self.assertNotIn(b"auth.openai.com", self.output)
        self.expect(b"Ask", b"\x1b")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)
        self.assertEqual(self.output.count(ENTER), 1)
        self.assertEqual(self.output.count(LEAVE), 1)
        self.assertFalse(tomllib.loads(self.config.read_text()).get("profiles"))

    def test_cloud_key_source_is_explicit_and_offline_in_connections(self):
        self.launch(env={"OLLAMA_API_KEY": "fixture-environment-value"})
        self.expect(b"Ask")
        self.expect(b"saved", b"/connections\r")
        self.expect(b"choices", b"a")
        self.expect(b"offline.", b"ollama cloud\r\r")
        self.expect(b"Paste", b"\t")
        secret = b"fixture-private-cloud-key"
        self.expect(b"Saved", b"\x1b[200~" + secret + b"\x1b[201~\rfixture\r\r")
        saved = tomllib.loads(self.config.read_text())["profiles"]["ollama-cloud"]
        self.assertIn("api_key_id", saved)
        self.assertNotIn("api_key_env", saved)
        self.assertNotIn(secret, self.config.read_bytes())
        self.expect(b"Stored", b"e\r")
        self.expect(b"Variable", b"\t")
        self.expect(b"Saved", b"OLLAMA_API_KEY\r\r\r")
        saved = tomllib.loads(self.config.read_text())["profiles"]["ollama-cloud"]
        self.assertEqual(saved.get("api_key_env"), "OLLAMA_API_KEY")
        self.assertNotIn("api_key_id", saved)
        self.assertNotIn(b"fixture-environment-value", self.config.read_bytes())
        self.assertNotIn(b"fixture-environment-value", self.output)
        self.assertNotIn(secret, self.output)
        self.expect(b"Ask", b"\x1b")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)

    def test_connections_keep_startup_default_and_current_context_separate(self):
        requests = []
        credentials = []

        class Catalog(BaseHTTPRequestHandler):
            def do_GET(self):
                requests.append(self.path)
                credentials.append(self.headers.get("Authorization"))
                self.send_response(200)
                self.end_headers()
                self.wfile.write(b'{"models":[{"name":"first"},{"name":"second"}]}')

            def log_message(self, *args):
                pass

        url = self.serve_fixture(Catalog)

        self.launch()
        self.expect(b"Ask")
        self.expect(b"saved", b"/connections\r")
        self.expect(b"choices", b"a")
        self.expect(b"Paste or type", b"ollama local\r\x15desk\r\x15" + url + b"\r")
        key = b"fixture-api-key-only"
        self.expect(b"Saved", b"\x1b[200~" + key + b"\x1b[201~\rfirst\r\r")
        self.assertNotIn(key, self.output)
        self.assertNotIn(key, self.config.read_bytes())
        config = tomllib.loads(self.config.read_text())
        self.assertEqual(config["profiles"]["desk"]["model"], "first")
        self.assertNotIn("default_profile", config)
        generation = config["profiles"]["desk"]["api_key_id"]
        items = self.home / ".local/state/abird/aw/connections/secrets/items"
        item, = items.iterdir()
        self.assertNotIn(key, item.read_bytes())
        self.expect(b"startup", b"d")
        self.assertEqual(tomllib.loads(self.config.read_text())["default_profile"], "desk")
        self.expect(b"fixture", b"\x1b")

        self.expect(b"saved", b"/connections\r")
        self.expect(b"Saved", b"e\r\r\x15changed\r\r")
        self.assertEqual(tomllib.loads(self.config.read_text())["profiles"]["desk"]["model"], "changed")
        self.assertEqual(tomllib.loads(self.config.read_text())["profiles"]["desk"]["api_key_id"], generation)
        self.expect(b"confirm", b"t")
        self.assertEqual(requests, [])
        self.expect(b"reached", b"y")
        self.expect(b"Saved", b"e\rfixture-replacement\r\r\r")
        self.assertFalse(item.exists())
        self.expect(b"confirm", b"m")
        self.expect(b"Choose", b"y")
        self.expect(b"Saved", b"second\r")
        self.assertEqual(requests, ["/api/tags", "/api/tags"])
        self.assertEqual(tomllib.loads(self.config.read_text())["profiles"]["desk"]["model"], "second")
        self.assertEqual(credentials, ["Bearer fixture-api-key-only", "Bearer fixture-replacement"])
        self.expect(b"fixture", b"\x1b")

        self.expect(b"Connections", b"/settings\r")
        self.expect(b"saved", b"\r")
        self.expect(b"confirm", b"u")
        self.expect(b"second", b"y")
        # Completion can show the other cached ID without another /api/tags.
        self.expect(b"first", b"/model ")
        self.assertEqual(requests, ["/api/tags", "/api/tags"])
        self.expect(b"draft", b"\x15/workspace\r")
        # The endpoint can appear before the Connections controls are ready.
        start = len(self.output)
        self.expect(b"manage", b"/connections\r")
        self.assertIn(url, self.output[start:])
        self.expect(b"confirm", b"r")
        self.expect(b"Removed", b"y")
        config = tomllib.loads(self.config.read_text())
        self.assertFalse(list(items.iterdir()))
        self.assertNotIn("desk", config.get("profiles", {}))
        self.assertNotIn("default_profile", config)
        self.expect(b"Sessions", b"\x1b")
        self.expect(b"Ask", b"/minimal\r")
        self.expect(LEAVE, b"/quit\r")
        self.finished(0)
        self.assertEqual(requests, ["/api/tags", "/api/tags"])
        self.assertEqual(self.output.count(ENTER), 1)
        self.assertEqual(self.output.count(LEAVE), 1)

    def test_saved_agent_filters_prompts_and_stops_at_the_daily_allowance(self):
        requests = []
        url = self.serve_ollama(requests)
        self.launch("--tui-mode", "compat", "--tools-mode", "off", unconfigured=True, config=(
            'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
            f'base_url="{url.decode()}"\nmodel="fixture"\n'
            '[model_policy.organization]\npre_dispatch_retries=2\nmax_pre_dispatch_retries=1\n'
            '[[chat_budget]]\nscope="session"\nattempts=1\nperiod="daily"\n'
        ))
        prompt = "› ".encode()
        self.expect(prompt)
        for line, marker in [
            (b"FindMyPrompt", b"OfflineAnswer"),
            (b"/prompts human FindMy", "Human · FindMyPrompt".encode()),
            (b"/prompts plugin:ralph", b"No matching inputs"),
            (b"/status", b"Session chat attempt budget exhausted"),
            (b"/pending", b"No outstanding queued inputs"),
            (b"DoNotDispatch", b"Session chat attempt budget exhausted"),
        ]:
            start = len(self.output)
            self.expect(prompt, line + b"\r")
            self.assertIn(marker, self.output[start:])
        self.assertIn("Pre-dispatch retries · 1 (Organization) · ceiling 1 (Organization)".encode(), self.output)
        os.write(self.master, b"/quit\r")
        self.finished(0)
        self.assertEqual(len(requests), 1)
        self.assertNotIn("plugin:ralph", json.dumps(requests))

    def test_running_agent_separates_steer_and_queued_followup(self):
        for action in ("steer", "interrupt"):
            with self.subTest(action=action):
                self.check_live_input(action)

    def test_stale_control_recovers_only_a_literal_unsent_draft(self):
        for action in ("steer", "interrupt"):
            with self.subTest(action=action):
                self.check_live_input(action, stale=True)

    def check_live_input(self, action, *, stale=False):
        requests = []
        started, release = Event(), Event()

        def stall_first(index):
            if index == 1:
                started.set()
                release.wait(25)

        first_call = None if stale else dict(name="read", arguments=dict(path="example.txt"))
        url = self.serve_ollama(requests, first_call, before_reply=stall_first)
        self.launch("--tui-mode", "compat", "--tools-mode", "read-only", "--tools-allow", "read",
                    unconfigured=True, config=(
                        'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
                        f'base_url="{url.decode()}"\nmodel="fixture"\n'
                    ))
        prompt = "› ".encode()
        self.expect(prompt)
        os.write(self.master, b"StartWork\r")
        try:
            self.assertTrue(started.wait(6))
            self.expect(b"/pending show later", b"/queue later ReviewLater\r")
            update = "/pending hold" if stale else "ChangeFocus"
            self.expect(b"Accepted", f"/{action} focus {update}\r".encode())
            self.assertEqual(len(requests), 1)
        finally:
            release.set()
        self.expect(prompt)
        recover = f"/pending recover {action} 1 focus".encode()
        if stale:
            # The opening reply finished without a second boundary. Reading
            # the separate control doesn't retire it or drive the follow-up.
            for _ in range(2):
                start = len(self.output)
                self.expect(prompt, f"/pending {action} 1 focus\r".encode())
                self.assertIn(b"Accepted", self.output[start:])
                self.assertIn(recover, self.output[start:])
                self.expect(prompt + b"//pending hold", recover + b"\r")
                self.expect(prompt, b"\x15")
            start = len(self.output)
            self.expect(prompt, b"/pending show later\r")
            self.assertIn(b"/pending run later ", self.output[start:])
            os.write(self.master, b"/quit\r")
            self.finished(0)
            self.assertEqual(len(requests), 1)
            self.assertNotIn(update, json.dumps(requests))
            return
        self.assertEqual(len(requests), 2)
        self.assertIn("ChangeFocus", json.dumps(requests[1][1]))
        self.assertNotIn("ReviewLater", json.dumps(requests))
        self.assertNotIn("PreviewOnly", json.dumps(requests))
        for line, marker in [(b"/prompts human ChangeFocus", "Human · ChangeFocus".encode()),
                             (f"/pending {action} 1 focus".encode(), b"Applied"),
                             (b"/pending show later", b"/pending run later ")]:
            start = len(self.output)
            self.expect(prompt, line + b"\r")
            self.assertIn(marker, self.output[start:])
            if marker == b"Applied":
                self.assertIn(b"model: admitted 1, started 1, responses 1", self.output[start:])
        for line, marker in [(recover, b"inspect, do not resend"),
                             (f"/{action} stale NoFallback".encode(), b"require a live saved Turn"),
                             (b"/pending show stale", b"no confirmed Input publication")]:
            start = len(self.output)
            self.expect(prompt, line + b"\r")
            self.assertIn(marker, self.output[start:])
            self.expect(prompt, b"\x15")
        os.write(self.master, b"/quit\r")
        self.finished(0)
        self.assertEqual(len(requests), 2)

    def test_owner_loss_after_edit_keeps_followups_without_repeating_work(self):
        requests = []
        editing_done, disconnected = Event(), Event()

        def stall_after_edit(index):
            if index == 2:
                editing_done.set()
                return disconnected.wait(25)

        url = self.serve_ollama(requests, dict(name="edit", arguments=dict(
            path="example.txt", edits=[["PreviewOnly", "OnlyOnce"]],
        )), before_reply=stall_after_edit)
        args = ("--tui-mode", "compat", "--tools-mode", "rw", "--tools-allow", "edit")
        self.launch(*args, unconfigured=True, config=(
            'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
            f'base_url="{url.decode()}"\nmodel="fixture"\n'
        ))
        home = self.home
        edited = home / "example.txt"
        prompt = "› ".encode()
        self.expect(prompt)
        os.write(self.master, b"ReviseOnce\r")
        try:
            self.assertTrue(editing_done.wait(6))
            self.assertEqual(edited.read_text(), "OnlyOnce")
            self.expect(b"/pending show checks", b"/queue checks RunTests\r")
            self.expect(b"/pending show review", b"/queue review ReviewDiff\r")
            self.child.kill()
            self.assertEqual(self.child.wait(timeout=5), -signal.SIGKILL)
        finally:
            disconnected.set()

        def command(line):
            start = len(self.output)
            self.expect(prompt, line + b"\r")
            return bytes(self.output[start:])

        ids = []
        for reopening in range(2):
            self.launch(*args, "--session-resume", unconfigured=True, cwd=home, env={"HOME": str(home)})
            self.expect(prompt)
            pending = command(b"/pending")
            self.assertIn(b"Interrupted", pending)
            self.assertIn(b"provider usage unknown", pending)
            self.assertIn(b"Inspection required before execution", pending)
            current = []
            for key in (b"checks", b"review"):
                receipt = command(b"/pending show " + key)
                prefix = b"/pending run " + key + b" "
                self.assertIn(prefix, receipt)
                current.append(receipt.split(prefix)[-1].split()[0])
            self.assertLess(pending.index(current[0]), pending.index(current[1]))
            if ids:
                self.assertEqual(current, ids)
            else:
                denied = command(b"/pending run checks " + current[0])
                self.assertIn(b"inspect", denied.lower())
            ids = current
            self.assertEqual(edited.read_text(), "OnlyOnce")
            os.write(self.master, b"/quit\r")
            self.finished(0)
            self.assertEqual(len(requests), 2 + reopening)
            if reopening == 0:
                # Same Store and actor, independent execution root.
                with tempfile.TemporaryDirectory() as other:
                    self.launch(*args, unconfigured=True, cwd=other, env={"HOME": str(home)})
                    self.expect(prompt)
                    self.assertIn(b"OfflineAnswer", command(b"Independent"))
                    os.write(self.master, b"/quit\r")
                    self.finished(0)
        self.assertEqual(requests[-1][1]["messages"][-1]["content"], "Independent")

    def test_workspace_queue_and_live_control_use_the_original_actor(self):
        requests = []
        started, release = Event(), Event()

        def stall(index):
            if index == 1:
                started.set()
                release.wait(25)

        url = self.serve_ollama(requests, dict(name="read", arguments=dict(path="example.txt")),
                                before_reply=stall)
        self.launch("--ui-mode", "workspace", "--tools-mode", "read-only", "--tools-allow", "read",
                    unconfigured=True, env={"NO_COLOR": "1"}, config=(
                        'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
                        f'base_url="{url.decode()}"\nmodel="fixture"\n'
                    ))
        self.expect(b"example.txt")
        # Fit the full Queue ID and revision in each live receipt.
        termios.tcsetwinsize(self.slave, (32, 160))
        self.child.send_signal(signal.SIGWINCH)
        self.expect(b"example.txt")
        self.start_here()
        os.write(self.master, b"StartWork\r")

        def submit(line):
            return b"\x1b[200~" + line + b"\x1b[201~\r"

        def queue(key, text):
            start = len(self.output)
            self.expect(b"rev", submit(b"/queue " + key + b" " + text))
            request_id, = re.findall(rb"hi_\w+", self.output[start:])
            return request_id

        try:
            self.assertTrue(started.wait(6))
            later = queue(b"later", b"ReviewLater")
            self.expect(b"Accepted", submit(b"/steer focus ChangeFocus"))
            manual = queue(b"draft", b"OriginalDraft")
            self.assertEqual(len(requests), 1)
        finally:
            release.set()
        # A streamed answer can paint before settlement. Recall is idle-only.
        self.expect(b"recall")
        self.assertEqual(len(requests), 2)
        self.assertIn("ChangeFocus", json.dumps(requests[1][1]))
        self.assertNotIn("ReviewLater", json.dumps(requests))
        self.assertNotIn("PreviewOnly", json.dumps(requests))
        self.expect(b"see Conversation", submit(b"/pending edit " + manual + b" 1 LocalDraft"))
        self.expect(b"LocalDraft", submit(b"/pending pull " + manual + b" 2"))
        # A second pull from F1 must not overwrite the draft or consume the head.
        self.expect(b"empty composer", b"\x1bOP" + submit(b"/pending pull " + later + b" 1"))
        self.expect(b"recall", b"\x15")  # clear the still-unsent draft
        self.assertEqual(len(requests), 2)
        self.expect(b"\x1b[32;1HTurn 2:", submit(b"/pending run later " + later))
        self.assertEqual(len(requests), 3)
        self.assertEqual(requests[-1][1]["messages"][-1]["content"], "ReviewLater")
        self.assertNotIn("OriginalDraft", json.dumps(requests))
        self.assertNotIn("LocalDraft", json.dumps(requests))
        self.expect(LEAVE, b"\x1bOP/quit\r")
        self.finished(0)

    def start_saved_queue(self, requests):
        url = self.serve_ollama(requests)
        args = ("--tui-mode", "compat", "--tools-mode", "off")
        self.launch(*args, unconfigured=True, config=(
            'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
            f'base_url="{url.decode()}"\nmodel="fixture"\n'
        ))
        prompt = "› ".encode()
        self.expect(prompt)

        def command(line, marker=None):
            start = len(self.output)
            self.expect(prompt, line + b"\r")
            reply = bytes(self.output[start:])
            if marker is None:
                self.assertNotIn(b"aw: ", reply)
            else:
                self.assertIn(marker, reply)
            return reply

        def queue(key, text):
            run = b"/pending run " + key + b" "
            receipt = command(b"/queue " + key + b" " + text, run)
            return run + receipt.split(run)[-1].split()[0]

        home = self.home  # launch() allocates a new fixture directory on each reopen

        def reopen():
            os.write(self.master, b"/quit\r")
            self.finished(0)
            self.launch(*args, "--session-resume", unconfigured=True, cwd=home, env={"HOME": str(home)})
            self.expect(prompt)

        command(b"StartHere", b"OfflineAnswer")
        return command, queue, reopen

    def start_refused_opening(self, url, *args, retry_last=False, initial_ms=1, attempts=2):
        # Bound, not listening: an actual refusal at the same destination.
        self.launch(*args, unconfigured=True, config=(
            'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
            f'base_url="{url.decode()}"\nmodel="fixture"\n'
            '[model_policy.organization.scheduled_retry]\nautonomous=true\n'
            f'initial_ms={initial_ms}\nmax_attempts={attempts}\nmax_elapsed_ms=60000\n'
            + ('restart="retry-last"\n' if retry_last else '')
        ))
        prompt = "› ".encode()
        self.expect(prompt)
        self.expect(prompt, b"RetryMe\r")
        self.expect(prompt, b"/pending\r")
        self.assertIn(b"attempt 2 scheduled", self.output)

    def test_saved_read_retry_keeps_the_result_and_order_without_reopening_the_file(self):
        self.check_tool_restart()

    def test_read_edit_outage_restarts_at_final_request_before_two_followups(self):
        self.check_tool_restart("After", continue_queue=True)

    def test_serial_read_edit_restart_answers_once_after_two_edits(self):
        self.check_tool_restart("Middle", "After", reread=True)

    def test_restart_after_steer_preserves_the_denial_and_never_delivers_it_again(self):
        for action in ("steer", "interrupt"):
            with self.subTest(action=action):
                self.check_tool_restart("After", steer=action)

    def test_restart_uses_both_results_of_one_parallel_read_wave(self):
        self.check_tool_restart(copies=2)

    def check_tool_restart(self, *revisions, reread=False, continue_queue=False, steer=None, copies=1):
        requests = []
        mode, allow = ("rw", "read,edit") if revisions else ("read-only", "read")
        calls = [dict(name="read", arguments=dict(path="example.txt"))]
        if copies > 1:
            calls[0]["arguments"]["parallel"] = True
        current = "Before"
        for index, revision in enumerate(revisions):
            if index:
                calls.append(dict(name="read", arguments=dict(path="other.txt")))
            calls.append(dict(name="edit", arguments=dict(path="other.txt", edits=[[current, revision]])))
            current = revision
        if reread:
            allow += ",ls,bread"
            calls.append(calls[0])
        if steer:
            # Supersede a complete proposal after an already committed Edit.
            calls.append(dict(name="edit", arguments=dict(path="other.txt", edits=[[current, "Never"]])))
        progress = "Checking now." if reread else ""
        count = len(calls)
        started, release = Event(), Event()

        def stall(index):
            if index == (count if steer else 1):
                started.set()
                release.wait(20)
        prompt = "› ".encode()
        args = ("--tui-mode", "compat", "--tools-mode", mode, "--tools-allow", allow)

        def command(line):
            start = len(self.output)
            self.expect(prompt, line + b"\r")
            return bytes(self.output[start:])

        def refuse_after_tools(url):
            self.launch(*args, unconfigured=True, config=(
                'default_profile="desk"\n[profiles.desk]\nkind="ollama"\n'
                f'base_url="{url.decode()}"\nmodel="fixture"\n'
                f'[model_policy.user]\npre_dispatch_retries={int(reread)}\n'
                '[model_policy.organization.scheduled_retry]\nautonomous=true\n'
                'initial_ms=1\nmax_attempts=2\nmax_elapsed_ms=60000\nrestart="retry-last"\n'
            ))
            self.expect(prompt)
            (self.home / "other.txt").write_text("Before")
            os.write(self.master, b"ReadOnce\r")
            try:
                self.assertTrue(started.wait(6))
                if steer:
                    self.expect(b"Accepted", f"/{steer} focus StopEditing\r".encode())
                for key, text in [(b"checks", b"CheckFirst"), (b"review", b"ReviewSecond")]:
                    self.expect(b"/pending show " + key, b"/queue " + key + b" " + text + b"\r")
            finally:
                release.set()
            self.expect(prompt)
            # Bound but not listening: wait for the settled not_dispatched retry.
            self.assertIn(b"attempt 2 scheduled", command(b"/pending"))
            command(b"/status")
            for key in (b"checks", b"review"):
                prefix = b"/pending run " + key + b" "
                receipt = command(b"/pending show " + key)
                self.assertIn(prefix, receipt)
                deliveries.append(prefix + receipt.split(prefix)[-1].split()[0])
            # Kill only after both Queue receipts have committed.
            self.assertEqual(len(requests), count)
            self.child.kill()
            self.assertEqual(self.child.wait(timeout=5), -signal.SIGKILL)

        deliveries = []
        self.serve_ollama(requests, *calls, copies=copies, before_reply=stall,
                          while_refused=refuse_after_tools, progress=progress)
        changed = self.home / "other.txt"
        self.assertEqual(changed.read_text(), current)
        stamp = changed.stat().st_mtime_ns
        reference, = re.findall(rb"Agent (/d:\S+)", self.output)
        home = self.home
        (home / "example.txt").unlink()

        def recover(mode, *options):
            return subprocess.run([AW, "agent", "recover-due", "--tools-mode", mode, *options, reference],
                                  cwd=home, env={"HOME": str(home)}, capture_output=True, timeout=10)

        self.assertNotEqual(recover("off").returncode, 0)
        if revisions:
            self.assertNotEqual(recover("read-only").returncode, 0)
        grants = ["--tools-allow", allow] if reread else []
        if reread:
            self.assertNotEqual(recover(mode).returncode, 0)
            # Even with fresh rw consent, a different request must not consume the retry.
            original = self.config.read_text()
            self.config.write_text(original.replace('model="fixture"', 'model="fixture"\nmax_tokens=83'))
            self.assertNotEqual(recover(mode, *grants).returncode, 0)
            self.config.write_text(original)
        if continue_queue:
            # A held checkpoint is not a global provider or Store lock.
            with tempfile.TemporaryDirectory() as other:
                self.launch("--tui-mode", "compat", "--tools-mode", "off", unconfigured=True,
                            cwd=other, env={"HOME": str(home)})
                self.expect(prompt)
                self.assertIn(b"OfflineAnswer", command(b"Independent"))
                os.write(self.master, b"/quit\r")
                self.finished(0)
            self.assertEqual(requests.pop()[1]["messages"][-1]["content"], "Independent")
        self.assertEqual(len(requests), count)
        result = recover(mode, "--agent-continue-queue") if continue_queue else recover(mode, *grants)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(b"Completed", result.stderr)
        answered = count + (3 if continue_queue else 1)
        self.assertEqual(len(requests), answered, result.stderr)
        self.assertEqual(recover(mode, *grants).returncode, 0)
        self.assertEqual(len(requests), answered)

        # Each POST, including the cold answer, adds exactly one ordered proposal and result.
        path, before = requests[0]
        self.assertEqual(path, "/api/chat")
        self.assertCountEqual([t["function"]["name"] for t in before["tools"]], allow.split(","))
        self.assertEqual(before["messages"][-1]["content"], "ReadOnce")
        for call, (endpoint, after) in zip(calls, requests[1:count + 1]):
            proposal, *tail = after["messages"][len(before["messages"]):]
            receipts, extra = tail[:copies], tail[copies:]
            self.assertEqual(endpoint, path)
            self.assertEqual(after, dict(before, messages=before["messages"] + [proposal, *tail]))
            self.assertEqual(proposal["role"], "assistant")
            self.assertEqual([r["role"] for r in receipts], ["tool"] * copies)
            self.assertEqual(proposal.get("content", ""), progress)
            if steer and call is calls[-1]:
                self.assertIn("superseded", receipts[0]["content"])
                self.assertEqual(extra, [dict(role="user", content="StopEditing")])
            else:
                self.assertFalse(extra)
            functions = [t["function"] for t in proposal["tool_calls"]]
            self.assertEqual([dict(name=f["name"], arguments=f["arguments"]) for f in functions], [call] * copies)
            self.assertTrue(all(r["content"] for r in receipts))
            before = after
        results = [m["content"] for m in before["messages"] if m["role"] == "tool"]
        self.assertEqual(len(results), count * copies)
        self.assertIn("PreviewOnly", results[0])
        for index, revision in enumerate(revisions[:-1], 1):
            self.assertIn(revision, results[2 * index])  # Read between successive edits.
        if reread:
            self.assertEqual(results[-1], results[0])
        if continue_queue:
            self.assertTrue(all(not body.get("tools") for _, body in requests[count + 1:]))
        else:
            self.launch(*args, "--agent-ref", reference, unconfigured=True, cwd=home, env={"HOME": str(home)})
            self.expect(prompt)
            self.assertNotIn(b"OfflineAnswer", command(deliveries[1]))
            self.assertEqual(len(requests), count + 1)
            for run in deliveries:
                self.assertIn(b"OfflineAnswer", command(run))
            os.write(self.master, b"/quit\r")
            self.finished(0)
        self.assertEqual([body["messages"][-1]["content"] for _, body in requests[count + 1:]],
                         ["CheckFirst", "ReviewSecond"])
        self.assertEqual(changed.read_text(), current)
        self.assertEqual(changed.stat().st_mtime_ns, stamp)
        database = home / ".local/state/abird/aw/sessions.sqlite3"
        with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as db:
            effects = [row[0] for row in db.execute(
                "SELECT kind FROM run_events WHERE kind IN ('tool_started','tool_finished') ORDER BY seq")]
            wave = ["tool_started"] * copies + ["tool_finished"] * copies
            self.assertEqual(effects, wave * (count - int(steer is not None)))
            self.assertEqual(db.execute("SELECT max(n) FROM (SELECT count(DISTINCT branch_id) n FROM runs GROUP BY session_id)").fetchone(), (1,))

    def test_retry_refused_opening_after_restart_keeps_the_original_queue(self):
        requests = []
        args = ("--tui-mode", "compat", "--tools-mode", "off")
        prompt = "› ".encode()

        def refused(url):
            self.start_refused_opening(url, *args)
            self.expect(prompt, b"/queue later OnlyAfterReview\r")
            self.assertIn(b"/pending run later ", self.output)
            os.write(self.master, b"/quit\r")
            self.finished(0)

        self.serve_ollama(requests, before_listen=refused)
        home = self.home
        self.launch(*args, "--session-resume", unconfigured=True, cwd=home, env={"HOME": str(home)})
        self.expect(prompt)
        self.assertEqual(requests, [])
        self.expect(prompt, b"/pending retry 1\r")  # no prior /history or prompt
        self.assertIn(b"OfflineAnswer", self.output)
        self.expect(prompt, b"/prompts human RetryMe\r")
        self.assertIn("Human · RetryMe".encode(), self.output)
        self.expect(prompt, b"/switch main\r")
        self.expect(prompt, b"/pending show later\r")
        self.assertIn(b"/pending run later ", self.output)
        os.write(self.master, b"/quit\r")
        self.finished(0)
        self.assertEqual([body["messages"][-1]["content"] for _, body in requests], ["RetryMe"])

    def start_cold_retry(self, requests, *, initial_ms=1):
        args = ("--tui-mode", "compat", "--tools-mode", "off")
        prompt = "› ".encode()

        def refused(url):
            self.start_refused_opening(url, *args, retry_last=True, initial_ms=initial_ms)
            self.expect(prompt, b"/status\r")
            os.write(self.master, b"/quit\r")
            self.finished(0)

        self.serve_ollama(requests, before_listen=refused)
        home = self.home.resolve()
        reference, = re.findall(rb"Agent (/d:\S+)", self.output)

        def reopen(*extra, buffered=b""):
            self.launch(*args, "--agent-ref", reference.decode(), *extra, unconfigured=True,
                        cwd=home, env={"HOME": str(home)}, buffered=buffered)

        database = home / ".local/state/abird/aw/sessions.sqlite3"
        return reopen, database.as_uri() + "?mode=ro"

    def test_pending_recovery_requires_original_opt_in(self):
        requests = []
        args = ("--tui-mode", "compat", "--tools-mode", "off")
        prompt = "› ".encode()
        home = excluded = None

        def refused(url):
            nonlocal home, excluded
            # Both Agents have a scheduled refusal. Only the second opted in at admission.
            self.start_refused_opening(url, *args)
            self.expect(prompt, b"/status\r")
            os.write(self.master, b"/quit\r")
            self.finished(0)
            home = self.home.resolve()
            excluded, = re.findall(rb"Agent (/d:\S+)", self.output)
            self.config.write_text(self.config.read_text() + 'restart="retry-last"\n')
            self.launch(*args, unconfigured=True, cwd=home, env={"HOME": str(home)})
            self.expect(prompt)
            self.expect(prompt, b"OnlyThisOpening\r")
            self.expect(prompt, b"/pending\r")
            self.assertIn(b"attempt 2 scheduled", self.output)
            os.write(self.master, b"/quit\r")
            self.finished(0)

        self.serve_ollama(requests, before_listen=refused)

        def run(*targets, tools="off"):
            return subprocess.run([AW, "agent", "recover-due", "--tools-mode", tools, *targets],
                                  cwd=home, env={"HOME": str(home)}, input=b"DoNotSend\n",
                                  capture_output=True, timeout=10)

        self.assertNotEqual(run().returncode, 0)
        self.assertNotEqual(run("--agent-pending", excluded).returncode, 0)
        self.assertNotEqual(run("--agent-pending", tools="read-only").returncode, 0)
        self.assertEqual(requests, [])
        result = run("--agent-pending")
        self.assertEqual((result.returncode, result.stdout), (0, b""), result.stderr)
        self.assertIn(b"Completed", result.stderr)
        self.assertNotIn(excluded, result.stderr)
        self.assertNotIn(b"OnlyThisOpening", result.stderr)
        self.assertEqual(run("--agent-pending").returncode, 0)
        self.assertEqual([body["messages"][-1]["content"] for _, body in requests], ["OnlyThisOpening"])

    def test_named_recovery_keeps_going_past_an_unavailable_agent(self):
        requests = []
        self.start_cold_retry(requests)
        home = self.home.resolve()
        reference, = re.findall(rb"Agent (/d:\S+)", self.output)
        cmd = [AW, "agent", "recover-due", "--tools-mode", "off"]
        missing = reference.decode().rsplit("/a:", 1)[0] + "/a:missing"
        def run(*refs):
            return subprocess.run([*cmd, *refs], cwd=home, env={"HOME": str(home)},
                                  input=b"DoNotSend\n", capture_output=True, timeout=10)
        self.assertNotEqual(run(reference, reference).returncode, 0)
        self.assertEqual(requests, [])
        result = run(missing, reference)
        self.assertEqual((result.returncode, result.stdout), (1, b""), result.stderr)
        self.assertIn(b"Completed", result.stderr)
        self.assertEqual(run(reference).returncode, 0)
        self.assertEqual([body["messages"][-1]["content"] for _, body in requests], ["RetryMe"])

    def test_named_recovery_waits_for_renewal_under_a_monthly_ceiling(self):
        requests = []
        _, database = self.start_cold_retry(requests)
        home = self.home.resolve()
        reference, = re.findall(rb"Agent (/d:\S+)", self.output)
        config = self.config.read_text()
        reset = int(time.time()) + 5

        def follow(monthly):
            self.config.write_text(config + (
                '[[chat_budget]]\nscope="session"\nattempts=1\n'
                f'period={{interval={{seconds=3600,anchor_seconds={reset % 3600}}}}}\n'
                f'[[chat_budget]]\nscope="store"\nattempts={monthly}\nperiod="monthly"\n'
            ))
            return subprocess.run([AW, "agent", "recover-due", "--tools-mode", "off", "--agent-follow", reference],
                                  cwd=home, env={"HOME": str(home)}, input=b"", capture_output=True, timeout=12)

        # Even across the Session reset, a zero parent allowance can never fit.
        blocked = follow(0)
        self.assertEqual(blocked.returncode, 1, blocked.stderr)
        self.assertEqual(requests, [])
        self.assertLess(time.time(), reset)
        allowed = follow(2)
        self.assertEqual(allowed.returncode, 0, allowed.stderr)
        self.assertIn(b"waiting for retry", allowed.stderr)
        self.assertEqual([body["messages"][-1]["content"] for _, body in requests], ["RetryMe"])
        with closing(sqlite3.connect(database, uri=True)) as db:
            started, = db.execute("SELECT started_at FROM runs WHERE startup_retry=1").fetchone()
            self.assertGreaterEqual(started, reset * 1_000_000)

    def test_named_recovery_releases_owner_and_obeys_stop(self):
        requests = []
        reopen, database = self.start_cold_retry(requests, initial_ms=4000)
        home = self.home.resolve()
        reference, = re.findall(rb"Agent (/d:\S+)", self.output)
        cmd = [AW, "agent", "recover-due", "--tools-mode", "off", "--agent-follow", reference.decode()]
        with subprocess.Popen(cmd, cwd=home, env={"HOME": str(home)}, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as worker:
            self.assertTrue(select.select([worker.stderr], [], [], 6)[0])
            self.assertIn(b"waiting for retry", worker.stderr.readline())
            reopen()
            prompt = "› ".encode()
            self.expect(prompt)
            self.expect(prompt, b"/pending stop 1\r")
            os.write(self.master, b"/quit\r")
            self.finished(0)
            out, err = worker.communicate(timeout=10)
            self.assertEqual((worker.returncode, out), (0, b""), err)
            self.assertIn(b"no pending", err)
        self.assertEqual(requests, [])
        with closing(sqlite3.connect(database, uri=True)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM runs").fetchone(), (1,))

    def test_named_recovery_follows_only_the_refused_operation_without_a_terminal(self):
        requests = []

        def refused(url):
            self.start_refused_opening(url, "--tui-mode", "compat", "--tools-mode", "off",
                                       retry_last=True, attempts=3, initial_ms=800)
            self.expect("› ".encode(), b"/status\r")
            os.write(self.master, b"/quit\r")
            self.finished(0)
            reference, = re.findall(rb"Agent (/d:\S+)", self.output)
            home = self.home.resolve()
            cmd = [AW, "agent", "recover-due", "--tools-mode", "off", "--agent-follow", reference.decode()]
            nonlocal worker
            worker = subprocess.Popen(cmd, cwd=home, env={"HOME": str(home)}, stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE, stderr=subprocess.PIPE, bufsize=0)
            self.addCleanup(worker.__exit__, None, None, None)
            self.addCleanup(lambda: worker.kill() if worker.poll() is None else None)
            worker.stdin.write(b"DoNotSend\n")
            # Keep the destination closed through the second recorded refusal.
            for marker in (b"waiting for retry", b"Failed", b"waiting for retry"):
                self.assertTrue(select.select([worker.stderr], [], [], 6)[0])
                self.assertIn(marker, worker.stderr.readline())

        worker = None
        self.serve_ollama(requests, before_listen=refused)
        out, err = worker.communicate(timeout=10)
        self.assertEqual((worker.returncode, out), (0, b""), err)
        self.assertIn(b"Completed", err)
        self.assertNotIn(b"RetryMe", err)
        self.assertNotIn(b"OfflineAnswer", err)
        self.assertEqual([body["messages"][-1]["content"] for _, body in requests], ["RetryMe"])
        database = self.home / ".local/state/abird/aw/sessions.sqlite3"
        with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as db:
            self.assertEqual(db.execute(
                "SELECT count(DISTINCT operation_id),count(*),max(attempt_no),sum(startup_retry) FROM runs"
            ).fetchone(), (1, 3, 3, 2))

    def test_cold_startup_wait_disarms_on_input_and_retries_once_when_idle(self):
        requests = []
        reopen, database = self.start_cold_retry(requests, initial_ms=6000)
        with closing(sqlite3.connect(database, uri=True)) as db:
            due_at, = db.execute("SELECT due_at FROM retry_schedules WHERE state='scheduled'").fetchone()

        waiting = b"Waiting for retry of Turn 1"
        reopen("--agent-recover-due=wait")
        self.expect(waiting)
        # The first key must reach the composer, not just cancel the timer.
        self.expect(b"/pend", b"/pend")
        self.expect("› ".encode(), b"ing\r")
        self.assertIn(b"attempt 2 scheduled", self.output)
        os.write(self.master, b"/quit\r")
        self.finished(0)
        self.assertEqual(self.output.count(waiting), 1)
        self.assertEqual(requests, [])

        # Both launches must reach the same future wait. No input until the answer.
        self.assertLess(time.time_ns() // 1_000, due_at)
        reopen("--agent-recover-due=wait")
        self.expect(waiting)
        self.expect(b"OfflineAnswer", timeout=12)
        self.finish_cold_retry(requests, database, due_at=due_at)

    def test_cold_startup_recovers_due_opening_only_when_armed(self):
        requests = []
        reopen, database = self.start_cold_retry(requests)
        prompt = "› ".encode()

        # Refusing a changed destination must leave the only retry available.
        elsewhere = []
        saved_config = self.config
        original = saved_config.read_text()
        other_url = self.serve_ollama(elsewhere).decode()
        saved_config.write_text(re.sub(r'base_url="[^"]+"', f'base_url="{other_url}"', original))
        reopen("--agent-recover-due")
        self.finished(2)
        saved_config.write_text(original)
        self.assertIn(b"destination/auth binding changed", self.output)
        self.assertEqual(elsewhere, [])

        # Same endpoint and account, different provider-visible request.
        saved_config.write_text(original.replace('model="fixture"', 'model="fixture"\nmax_tokens=83'))
        reopen("--agent-recover-due")
        self.finished(2)
        self.assertIn(b"original provider request and authority", self.output)
        saved_config.write_text(original)
        self.assertEqual(requests, [])

        # Already due: buffered input must disarm even a zero-delay wait.
        reopen("--agent-recover-due=wait", buffered=b"UnsentDraft")
        self.expect(prompt + b"UnsentDraft")
        os.write(self.master, b"\x15/quit\r")
        self.finished(0)
        self.assertEqual(requests, [])

        reopen()
        self.expect(prompt)
        self.expect(prompt, b"/pending\r")
        self.assertIn(b"attempt 2 scheduled", self.output)
        os.write(self.master, b"/quit\r")
        self.finished(0)
        self.assertEqual(requests, [])

        reopen("--agent-recover-due")
        self.expect(prompt)
        self.assertIn(b"OfflineAnswer", self.output)
        self.finish_cold_retry(requests, database)

    def finish_cold_retry(self, requests, database, *, due_at=None):
        os.write(self.master, b"/quit\r")
        self.finished(0)
        self.assertEqual([body["messages"][-1]["content"] for _, body in requests], ["RetryMe"])
        with closing(sqlite3.connect(database, uri=True)) as db:
            self.assertEqual(db.execute(
                "SELECT count(DISTINCT operation_id),count(*),max(attempt_no),sum(startup_retry) FROM runs"
            ).fetchone(), (1, 2, 2, 1))
            if due_at is not None:
                started_at, = db.execute("SELECT started_at FROM runs WHERE startup_retry=1").fetchone()
                self.assertGreaterEqual(started_at, due_at)

    def test_queue_uses_exact_original_input_across_reopen(self):
        requests = []
        command, queue, reopen = self.start_saved_queue(requests)
        command(b"/fork side", b"sqlite")
        command(b"/prompts human Start", "Human · StartHere".encode())
        command(b"/switch main", b"sqlite")
        first = queue(b"check", b"RunTestsOnce")
        second = queue(b"review", b"ReviewOnce")
        self.assertEqual(first, queue(b"check", b"RunTestsOnce"))
        command(b"/queue check DifferentText", b"key was reused with changed semantics")
        self.expect("› ".encode(), b"\x15")  # clear the deliberately preserved conflicting draft
        command(b"/pending hold", b"Held")
        command(first, b"admission is held")
        command(b"/pending show check", first)
        command(b"/pending delivery check", b"Held")
        command(b"/pending resume", b"Open")
        command(second, b"not the next eligible")
        extra = queue(b"optional", b"NeverDispatch").split()[-1]
        review = second.split()[-1]
        command(b"/pending move " + review + b" 1 after " + extra + b" 1", b"Moved pending input")
        command(b"/pending discard " + extra + b" 1", b"Discarded pending input")
        command(b"/pending show optional", b"Deleted")
        reopen()
        command(b"/prompts human Start", "Human · StartHere".encode())
        self.assertEqual(len(requests), 1)
        command(first, b"OfflineAnswer")
        command(b"/pending show check", b"Completed")
        command(b"/prompts human RunTests", "Human · RunTestsOnce".encode())
        self.assertEqual(len(requests), 2)
        reopen()
        moved = b"/pending run-id " + review + b" 2"
        command(b"/pending show review", moved)
        command(moved, b"OfflineAnswer")
        reopen()
        # The last Turn is not evidence for a different publication.
        command(b"/pending delivery check", b"Turn 2")
        observed = command(b"/pending delivery review", b"Turn 3")
        self.assertIn(b"Settled", observed)
        self.assertNotIn(b"ReviewOnce", observed)
        deliveries = command(b"/pending", b"No outstanding queued inputs")
        self.assertIn(b"Recent deliveries", deliveries)
        self.assertLess(deliveries.index(review), deliveries.index(first.split()[-1]))
        self.assertEqual(deliveries.count(b"Settled"), 2)
        command(b"/prompts human Review", "Human · ReviewOnce".encode())
        os.write(self.master, b"/quit\r")
        self.finished(0)
        self.assertEqual([body["messages"][-1]["content"] for _, body in requests],
                         ["StartHere", "RunTestsOnce", "ReviewOnce"])

    def test_pending_management_across_reopen_runs_only_the_edited_input(self):
        requests = []
        command, queue, reopen = self.start_saved_queue(requests)
        prompt = "› ".encode()
        draft = b"Review this by hand"
        edited = b"Run  only the edited check."
        drop = queue(b"optional", b"NeverDispatch").split()[-1]
        pull = queue(b"review", draft).split()[-1]
        run = queue(b"check", b"Original check").split()[-1]

        def pending(*expected):
            rows = re.findall(rb"(hi_\w+) rev (\d+)", command(b"/pending"))
            self.assertEqual([item for item, _ in rows], list(expected))
            return {item: item + b" " + rev for item, rev in rows}

        command(b"/pending edit " + run + b" 1 " + edited)
        command(b"/pending edit " + run + b" 1 Stale overwrite", b"aw: ")
        self.expect(prompt, b"\x15")
        current = pending(drop, pull, run)
        self.assertEqual(current[run], run + b" 2")
        command(b"/pending move " + current[run] + b" before " + current[drop])
        current = pending(run, drop, pull)
        command(b"/pending move " + current[pull] + b" after " + current[run])
        reopen()
        current = pending(run, pull, drop)
        self.assertEqual(len(requests), 1)

        # Pull the middle item into the composer, then clear it without submitting.
        self.expect(prompt + draft, b"/pending pull " + current[pull] + b"\r")
        self.expect(prompt, b"\x15")
        current = pending(run, drop)
        command(b"/pending run-id " + run + b" 1", b"aw: ")
        self.expect(prompt, b"\x15")
        # The original head is still pending at its current revision, but
        # only the moved head can run while both compete.
        command(b"/pending run-id " + current[drop], b"not the next eligible")
        self.assertEqual(len(requests), 1)
        command(b"/pending run-id " + current[run], b"OfflineAnswer")
        self.assertNotIn(b"Turn 2", command(b"/pending delivery check", b"Superseded"))
        command(b"/pending delivery review", b"Withdrawn")
        command(b"/prompts unknown Run", "Unknown · ".encode() + edited)
        pending(drop)
        command(b"/pending drop " + current[drop])
        self.assertIn(run, command(b"/pending", b"No outstanding queued inputs"))

        # Enter on a pulled draft sends the text, not the admission command.
        slash = b"/pending hold"
        literal = queue(b"literal", slash).split()[-1]
        self.expect(prompt + b"/" + slash, b"/pending pull " + literal + b" 1\r")
        self.assertEqual(len(requests), 2)
        command(b"", b"OfflineAnswer")
        status = command(b"/pending", b"No outstanding queued inputs")
        self.assertIn("Future admission · Open".encode(), status)
        os.write(self.master, b"/quit\r")
        self.finished(0)
        self.assertEqual([body["messages"][-1]["content"] for _, body in requests],
                         ["StartHere", edited.decode(), slash.decode()])

    def test_compaction_override_stays_with_the_selected_model(self):
        prompt = "› ".encode()

        def command(line, expected):
            start = len(self.output)
            self.expect(prompt, line + b"\r")
            reply = self.output[start:]
            self.assertNotIn(b"aw: ", reply)
            self.assertIn(expected, reply)

        self.launch("--tui-mode", "compat")
        self.expect(prompt)
        command(b"/compaction recent", b"compaction: recent (Session override")
        command(b'/model-policy {"max_tokens":1024}', b'"effective":')
        command(b"/model fixture", b"fixture ")
        command(b"/compaction", b"compaction: recent (Session override")
        # Switch before the rebuilt Agent consumes its pending method.
        command(b"/model-policy default", b'"model":"fixture"')
        command(b"/model sibling", b"sibling ")
        command(b"/compaction", b"compaction: off (inherited")
        os.write(self.master, b"/quit\r")
        self.finished(0)

    def test_compat_interrupt_while_waiting_for_input(self):
        self.launch("--tui-mode", "compat")
        self.expect("› ".encode())
        self.child.terminate()
        self.finished(128 + signal.SIGTERM)
        self.assertNotIn(ENTER, self.output)
        self.assertNotIn(b"\x1b[6n", self.output)


if __name__ == "__main__":
    unittest.main()
