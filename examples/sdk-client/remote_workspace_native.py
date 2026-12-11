"""Real native Workspace consumer for the stock two-AwNode fixture."""
from contextlib import contextmanager
import errno
import fcntl
import json
import os
import pty
import re
import select
import signal
import struct
import subprocess
import termios
import time

from test_owner_copy import stop_owner


class NativeWorkspace:
    def __init__(self, process, master, layout):
        self.process, self.master, self.layout = process, master, layout
        self.output = bytearray()
        self.rows = 48

    def drain(self, seconds=.15):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if not select.select([self.master], [], [], .03)[0]:
                continue
            try:
                data = os.read(self.master, 65536)
            except OSError as error:
                if error.errno == errno.EIO:
                    return
                raise
            if not data:
                return
            self.output.extend(data)
        # Bound diagnostics, not the actual terminal transport.
        if len(self.output) > 128 * 1024:
            del self.output[:-64 * 1024]

    def wait(self, predicate, label, seconds=25):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            self.drain()
            if predicate():
                return
            if self.process.poll() is not None:
                break
        raise AssertionError((label, self.process.poll(), self.plain()[-2000:]))

    def plain(self):
        return re.sub(rb"\x1b\[[0-?]*[ -/]*[@-~]", b"", self.output).decode(errors="replace")

    def redraw(self):
        # Ratatui sends only changed cells; resizing requests a complete frame.
        self.output.clear()
        self.rows = 49 if self.rows == 48 else 48
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack("HHHH", self.rows, 220, 0, 0))
        self.process.send_signal(signal.SIGWINCH)
        self.drain(.35)

    def contains(self, text):
        compact = "".join(text.split())
        deadline = time.monotonic() + 25
        while time.monotonic() < deadline:
            self.drain(.3)
            if compact in "".join(self.plain().split()):
                return
            if self.process.poll() is not None:
                break
            self.redraw()
        raise AssertionError((text, self.process.poll(), self.plain()[-2000:]))

    def type(self, text):
        for byte in text.encode():
            os.write(self.master, bytes([byte]))
            time.sleep(.008)

    def action(self, command):
        self.drain()
        self.output.clear()
        os.write(self.master, b"\x1bOP")  # F1
        self.drain(.18)
        self.type(command)
        os.write(self.master, b"\r")
        self.drain(.25)

    def save(self):
        self.layout.unlink(missing_ok=True)
        self.action(">layout-save")
        self.wait(self.layout.exists, "saved layout")
        return json.loads(self.layout.read_text())["workspace"]

    def focus(self, pane):
        self.action(f">focus {pane}")

    def initial(self, root, marker):
        self.contains("Original local Session.")
        print("Native: original Session rendered.", flush=True)
        self.action("!Agent")
        self.type("draft-LEFT-RIGHT")
        os.write(self.master, b"\x1b[D" * 5)
        self.action(">terminal-start")
        self.contains("shell ready.")
        self.type("echo $$ > native-before.pid\r")
        self.wait((root / "native-before.pid").exists, "original shell PID")
        pid = (root / "native-before.pid").read_text()
        print("Native: original live shell started.", flush=True)
        self.action(">files")
        self.action(">file remote.txt")
        self.contains("different local source")
        before = self.save()
        print("Native: Local File and terminal retained.", flush=True)
        local_tab, = [t for t in before["tabs"].values()
                      if t["target"]["kind"] == "file"]
        terminal, = {t["target"]["terminal"] for t in before["tabs"].values()
                     if t["target"]["kind"] == "terminal"}

        self.action(">remote files")
        self.contains("Read-only Files folder opened")
        self.action(">file remote.txt")
        after = self.save()
        remote_tab, = [t for t in after["tabs"].values()
                       if t["target"]["kind"] == "file"
                       and t["target"]["scope_id"].startswith("remote_")]
        assert after["tabs"][str(local_tab["id"])] == local_tab
        assert {t["target"]["terminal"] for t in after["tabs"].values()
                if t["target"]["kind"] == "terminal"} == {terminal}
        remote_scope = remote_tab["target"]["scope_id"]
        remote_group, = [int(p) for p, pane in after["panes"].items()
                         if remote_tab["id"] in pane.get("tabs", [])]
        local_group, = [int(p) for p, pane in after["panes"].items()
                        if local_tab["id"] in pane.get("tabs", [])]
        # Maximize the exact preview so a narrow split cannot clip the marker.
        self.focus(remote_group)
        self.action(">maximize")
        self.contains(marker)
        print("Native: remote File rendered.", flush=True)
        self.action(">maximize")
        # Explicitly reject using a remote scope as a Local root or shell.
        self.action(f">files-reconnect {root}")
        self.contains("Remote Files scope cannot reconnect")
        self.action(">terminal-start")
        self.contains("Remote Files is read-only")
        self.action("!Agent")
        self.type("CHECK")
        self.contains("draft-LEFT-CHECKRIGHT")
        self.action(">terminal-open 1")
        self.type("echo $$ > native-after.pid\r")
        self.wait((root / "native-after.pid").exists, "same shell after selection")
        assert (root / "native-after.pid").read_text() == pid
        print("Native: remote-only refusal, draft/caret and original shell verified.", flush=True)
        self.focus(remote_group)
        return remote_group, local_group, remote_scope, terminal, pid

    def open_remote_agent(self, exact):
        self.action(">remote agents")
        self.contains("authorized remote Agents")
        self.contains("Fixture remote Agent")
        os.write(self.master, b"\r")
        self.drain(.3)
        self.contains("Committed remote answer.")
        layout = self.save()
        group = layout["focused"]
        tab_id = layout["panes"][str(group)]["active"]
        tab = layout["tabs"][str(tab_id)]
        assert tab["pinned"] and tab["target"]["kind"] == "agent_view"
        assert all(tab["target"][key] == value for key, value in exact.items())
        assert tab["target"]["remote"]["target_id"].startswith("rwt_")
        return group, tab

    def agent_initial(self, root, exact):
        self.contains("Original local Session.")
        self.action("!Agent")
        self.type("draft-LEFT-RIGHT")
        os.write(self.master, b"\x1b[D" * 5)
        self.action(">terminal-start")
        self.contains("shell ready.")
        self.type("echo $$ > native-agent.pid\r")
        self.wait((root / "native-agent.pid").exists, "original Agent shell PID")
        pid = (root / "native-agent.pid").read_text()
        before = self.save()
        terminal, = {t["target"]["terminal"] for t in before["tabs"].values() if t["target"]["kind"] == "terminal"}
        self.action("!Agent")
        group, tab = self.open_remote_agent(exact)
        self.action(">terminal-start")
        self.contains("Remote Agent view is read-only")
        self.action(">refresh")
        self.contains("Committed remote answer.")
        self.action("!Agent")
        self.type("CHECK")
        self.contains("draft-LEFT-CHECKRIGHT")
        return group, tab, terminal, pid

    def agent_unavailable(self, identities):
        self.focus(identities[0])
        self.action("!Remote")
        self.action(">refresh")
        self.contains("target unavailable")
        self.redraw()
        assert "Committed remote answer." not in self.plain()

    def agent_recovered(self):
        self.action(">refresh")
        self.contains("Committed remote answer.")
        self.action("!Agent")
        self.contains("draft-LEFT-CHECKRIGHT")

    def agent_replacement(self, identities, exact):
        group, old, _, _ = identities
        self.focus(group)
        self.action("!Remote")
        self.action(">refresh")
        self.contains("source changed")
        self.redraw()
        assert "Committed remote answer." not in self.plain()
        fresh_group, fresh = self.open_remote_agent(exact)
        assert fresh["id"] != old["id"]
        assert fresh["target"]["remote"]["source_id"] != old["target"]["remote"]["source_id"]
        layout = self.save()
        assert layout["tabs"][str(old["id"])] == old
        return fresh_group, fresh

    def agent_before_expiry(self, fresh, expires_at):
        group, pinned = fresh
        self.action("!Agent")
        self.wait(lambda: time.time_ns() // 1000 >= expires_at - 10_000_000, "near Agent deadline", 70)
        self.focus(group)
        tabs = self.save()["panes"][str(group)]["tabs"]
        os.write(self.master, b"\x1b" + str(tabs.index(pinned["id"]) + 1).encode())
        self.contains("snapshot stale")
        self.redraw()
        assert "Committed remote answer." not in self.plain()
        self.action(">refresh")
        self.contains("Committed remote answer.")

    def agent_unadmitted(self, root, identities, fresh, reason):
        _, old, terminal, pid = identities
        group, new = fresh
        self.focus(group)
        if reason == "grant expired":
            self.redraw()
            self.contains(reason)
            assert "Committed remote answer." not in self.plain()
        self.action(">refresh")
        self.contains(reason)
        self.redraw()
        assert "Committed remote answer." not in self.plain()
        self.action("!Agent")
        self.contains("draft-LEFT-CHECKRIGHT")
        self.action(">terminal-open 1")
        self.type("echo $$ > native-agent-denied.pid\r")
        self.wait((root / "native-agent-denied.pid").exists, "same shell after Agent denial")
        assert (root / "native-agent-denied.pid").read_text() == pid
        layout = self.save()
        assert layout["tabs"][str(old["id"])] == old
        assert layout["tabs"][str(new["id"])] == new
        assert {t["target"]["terminal"] for t in layout["tabs"].values() if t["target"]["kind"] == "terminal"} == {terminal}
        self.action(">quit-all")
        self.wait(lambda: self.process.poll() is not None, "native exit")
        assert self.process.returncode == 0

    def pin_remote_change(self, expected):
        before = self.save()
        existing = {ctx for c in before["containers"].values() for ctx in c.get("git_contexts", {}).values()}
        self.action(">remote git")
        self.contains("Git repository opened")
        layout = self.save()
        nav, context, group = next(
            (int(pane), context, container["groups"][0])
            for container in layout["containers"].values()
            for pane, context in container.get("git_contexts", {}).items()
            if context.startswith("remote_") and context not in existing)
        self.focus(nav)
        self.action(">maximize")
        self.action(">filter remote.txt")
        self.redraw()
        self.contains("remote.txt")
        os.write(self.master, b"\x1b[B\r")  # group heading -> exact change
        self.drain(.5)
        self.action(">maximize")
        self.focus(group)
        self.action(">maximize")
        self.contains(expected)
        self.action(">pin")
        layout = self.save()
        pinned = layout["tabs"][str(layout["panes"][str(group)]["active"])]
        assert pinned["pinned"] and pinned["target"]["review"].startswith(context + "_")
        self.action(">maximize")
        return nav, context, group, pinned

    def git_initial(self, root, exported, marker, pause_peer):
        nav, context, group, pinned = self.pin_remote_change("+newer")
        self.action(">maximize")
        # No mutation, feedback injection or Local terminal from a remote Review.
        self.action(">stage")
        self.contains("Remote Review is read-only")
        self.action(">send-review")
        self.contains("cannot send to Local Agent")
        self.action(">terminal-start")
        self.contains("Remote Review is read-only")

        # Refresh uses the original exact Review ID, not today's file bytes.
        (exported / "remote.txt").write_text(marker + "\nMAIN_NATIVE_NEW\n")
        with pause_peer():
            self.action(">refresh")
            self.contains("target unavailable")
            self.redraw()
            assert marker not in self.plain() and "+newer" not in self.plain()
            self.action(">maximize")
            self.focus(nav)
            self.action(">maximize")
            self.action(">refresh")
            self.contains("target unavailable")
            self.redraw()
            assert "remote.txt" not in self.plain()
        self.action(">refresh")
        self.contains("remote.txt")
        self.action(">maximize")
        self.focus(group)
        self.action(">maximize")
        self.action(">refresh")
        self.contains("Exact remote Review verified; snapshot unchanged")
        self.redraw()
        self.contains("+newer")
        assert "MAIN_NATIVE_NEW" not in self.plain()
        self.action(">maximize")
        print("Native: exact immutable remote Review and read-only boundary passed.", flush=True)

        self.focus(nav)
        self.action(">git branches")
        self.action(">maximize")
        self.action(">filter native-side")
        self.redraw()
        self.contains("native-side")
        os.write(self.master, b"\r")
        self.drain(.5)
        self.action(">maximize")
        self.focus(group)
        self.action(">maximize")
        self.contains("BRANCH_NATIVE")
        self.action(">maximize")
        self.focus(nav)
        self.action(">git worktrees")
        self.action(">maximize")
        self.action(">filter native-side")
        self.redraw()
        self.contains("native-side")
        os.write(self.master, b"\r")
        self.contains("Git worktree selected")
        self.action(">maximize")
        layout = self.save()
        selected = next(c["git_contexts"][str(nav)] for c in layout["containers"].values()
                        if str(nav) in c.get("git_contexts", {}))
        assert selected.startswith("remote_") and selected != context
        assert layout["tabs"][str(pinned["id"])] == pinned
        self.action(f">git-reconnect {root}")
        self.contains("Remote Git scopes cannot reconnect as Local")

        self.action(">git changes")
        self.action(">maximize")
        self.action(">filter remote.txt")
        self.redraw()
        self.contains("remote.txt")
        os.write(self.master, b"\x1b[B\r")
        self.drain(.5)
        self.action(">maximize")
        self.focus(group)
        self.action(">maximize")
        self.contains("SIDE_NATIVE")
        layout = self.save()
        side = layout["tabs"][str(layout["panes"][str(group)]["active"])]
        assert side["target"]["review"].startswith(selected + "_")
        assert layout["tabs"][str(pinned["id"])] == pinned
        self.action(">maximize")
        # Select the original tab by its stable position in this group.
        self.focus(group)
        self.action(">maximize")
        layout = self.save()
        tabs = layout["panes"][str(group)]["tabs"]
        index = tabs.index(pinned["id"]) + 1
        os.write(self.master, b"\x1b" + str(index).encode())
        self.drain()
        self.contains("snapshot stale")
        self.redraw()
        assert "+newer" not in self.plain() and marker not in self.plain()
        self.action(">refresh")
        self.contains("Exact remote Review verified; snapshot unchanged")
        self.redraw()
        self.contains("+newer")
        self.action(">maximize")
        print("Native: branch comparison, exact worktree selection and retained Review passed.", flush=True)
        return group, pinned["id"], side["id"]

    def git_unavailable(self, identities, reason):
        group, *reviews = identities
        self.focus(group)
        layout = self.save()
        tabs = layout["panes"][str(group)]["tabs"]
        for tab in reviews:
            os.write(self.master, b"\x1b" + str(tabs.index(tab) + 1).encode())
            self.drain()
            self.action(">maximize")
            self.action(">refresh")
            self.contains(reason)
            self.redraw()
            assert all(text not in self.plain() for text in ("SIDE_NATIVE", "+newer", "MAIN_NATIVE_NEW"))
            self.action(">maximize")
        print("Native: unavailable Reviews scrubbed with no Local fallback.", flush=True)

    def revoked(self, root, identities):
        remote_group, local_group, remote_scope, terminal, pid = identities
        self.focus(remote_group)
        self.action(">refresh")
        self.contains("Remote Files")
        self.contains("unavailable")
        self.focus(local_group)
        self.action(">file remote.txt")
        self.action(">refresh")
        self.contains("different local source")
        self.action(">terminal-open 1")
        self.type("echo $$ > native-denied.pid\r")
        self.wait((root / "native-denied.pid").exists, "same shell after denial")
        assert (root / "native-denied.pid").read_text() == pid
        layout = self.save()
        assert {t["target"]["terminal"] for t in layout["tabs"].values()
                if t["target"]["kind"] == "terminal"} == {terminal}
        assert any(t["target"].get("scope_id") == remote_scope for t in layout["tabs"].values())
        self.action(">quit-all")
        self.wait(lambda: self.process.poll() is not None, "native exit")
        assert self.process.returncode == 0


@contextmanager
def native_workspace(root, aw, env, config, provider):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 48, 220, 0, 0))
    before = termios.tcgetattr(slave)
    layout = root / "native-layout.json"
    args = [aw, "workspace", "open", "local",
            "--workspace-directory", root, "--tools-root", root,
            "--state-dir", root / "state", "--workspace-layout", layout,
            "--workspace-remote-target", config,
            "--provider-profile", "llama", "--model-id", "fixture",
            "--provider-base-url", f"http://127.0.0.1:{provider.server_port}/v1",
            "--tools-mode", "off", "Create the original native Session."]
    try:
        with subprocess.Popen(args, cwd=root, env={**env, "TERM": "xterm-256color"},
                              stdin=slave, stdout=slave, stderr=slave,
                              start_new_session=True) as process:
            try:
                yield NativeWorkspace(process, master, layout)
                assert process.returncode == 0
                assert termios.tcgetattr(slave) == before
            finally:
                stop_owner(process)
    finally:
        os.close(slave)
        os.close(master)
