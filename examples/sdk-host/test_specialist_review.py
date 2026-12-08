"""Recover a specialist's human decision after the native owner exits."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile


def exercise(root, aw, example, decision):
    state = root / decision
    state.mkdir(mode=0o700)
    calls = []

    def run(*args, lose_reply=False, refused=None):
        proc = subprocess.run(args, cwd=root, env={"PATH": os.environ["PATH"], "HOME": str(root)},
                              stdin=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
                              stdout=subprocess.DEVNULL if lose_reply else subprocess.PIPE, timeout=30)
        calls.extend(line for line in proc.stderr.splitlines() if line.endswith(" provider call"))
        if refused:
            assert proc.returncode != 0 and refused in proc.stderr and not proc.stdout, proc
        else:
            assert proc.returncode == 0, proc
            if not lose_reply:
                return json.loads(proc.stdout)

    def review(*args, **opts):
        return run(aw, "review", *args, "--state-dir", state, "--output-json", **opts)

    def work():
        listing = run(aw, "subagent", "list", "--state-dir", state, "--output-json")
        entry, = listing["subagents"]
        budget, = listing["delegation_roots"]
        totals = tuple(budget[k] for k in ("children_created", "model_attempts_started",
                       "model_attempts_finished", "input_tokens_known", "output_tokens_known"))
        assert totals == (1, 3, 3, 9, 6), totals
        return entry["subagent"]["child_session_id"], budget["id"]

    # The owner has settled the guardian and exited before the CLI opens the Store.
    saved = run(example, state, "--human")
    review_id, session, branch = (saved[k] for k in ("review_id", "session_id", "branch_id"))
    card, = review("pending", session, branch)
    assert (card["review_id"], card["evidence_sha256"], card["state"]) == (
        review_id, saved["source_sha256"], "waiting")
    waiting = review("show", review_id)
    op = waiting["operation"]
    assert op["source_sha256"] == saved["source_sha256"]
    assert op["state"] == "waiting_human" and op["verdict"]["decision"] == "needs_human"
    assert waiting["approval"]["state"] == "waiting" and waiting["release"] is None
    assert calls == ["planner provider call", "specialist provider call", "guardian provider call"]

    child, budget = work()
    assert budget == op["root_id"]
    release = (example, "release", state, review_id)
    withheld = "requires explicit human approval"
    run(*release, session, branch, refused=withheld)

    # Discard the decision response. The owner recovers it through show without voting again.
    review(decision, review_id, lose_reply=True)
    decided = review("show", review_id)
    approval = decided["approval"]
    assert decided["operation"] == op and decided["release"] is None
    assert approval["review_operation_id"] == review_id and approval["decided_at"] is not None
    assert approval["state"] == {"approve": "approved", "deny": "denied"}[decision]
    assert approval["decided_by_user_id"] == approval["requested_by_user_id"]
    assert review("pending", session, branch) == []

    if decision == "approve":
        for wrong_parent in ((child, branch), (session, "other-branch")):
            run(*release, *wrong_parent, refused="another parent")
        assert review("show", review_id)["release"] is None
        run(*release, session, branch, lose_reply=True)
        receipt = review("show", review_id)["release"]
        recovered = run(*release, session, branch)
        assert recovered["receipt"] == receipt
        assert receipt["released_by_user_id"] == approval["decided_by_user_id"]
        assert (receipt["basis"], receipt["review_operation_id"], receipt["source_sha256"]) == (
            "human_approved", review_id, saved["source_sha256"])
        assert hashlib.sha256(recovered["evidence"].encode()).hexdigest() == receipt["source_sha256"]
    else:
        run(*release, session, branch, refused=withheld)
        assert review("show", review_id) == decided

    parent = run(aw, "session", "show", session, "--state-dir", state, "--output-json")
    turn, = parent["history"]["turns"]
    assert turn["id"] == op["parent_turn_id"] and json.loads(turn["answer"]) == saved
    assert work() == (child, budget)
    assert len(calls) == 3, calls


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--aw", type=Path, required=True)
    parser.add_argument("--example", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aw-human-review-") as temp:
        for decision in ("approve", "deny"):
            exercise(Path(temp), args.aw.resolve(), args.example.resolve(), decision)
    print("Recovered approval and denial after shutdown. Approval replay returned the original release "
          "receipt and evidence. Denial withheld the evidence. Each Store retained one child and three fixture calls.")
