#!/usr/bin/env python3
"""Turn the PR gate result into the final verdict and the PR comment.

  pr_report.py GATE_JSON [--owner-approved] --body OUT.md

Prints the verdict (ready, changes, owner or blocked) and writes the comment body.
The owner-approved label accepts the "owner" points. It never overrides "changes" or "blocked".
"""
import argparse
import json
import sys

MARKER = "<!-- pdf-toolkit-merge-checks -->"
TITLES = {
    "ready": "✅ The merge checks pass. CI and a review of the code still have to pass too.",
    "changes": "✏️ A few changes are needed before this can be merged.",
    "owner": "🙋 The owner needs to decide on this PR.",
    "blocked": "⛔ This PR contains something that must not be merged.",
}


def final_verdict(gate, owner_approved=False):
    if gate["verdict"] == "owner" and owner_approved:
        return "changes" if gate.get("changes") else "ready"
    return gate["verdict"]


def body(final, reasons, owner_approved=False):
    lines = [MARKER, "## Merge checks (AGENTS.md)", "", TITLES[final], ""]
    if owner_approved and final == "ready" and reasons:
        lines += ["The owner accepted the points below with the `owner-approved` label.", ""]
    lines += [f"- {r}" for r in reasons]
    if reasons:
        lines.append("")
    lines.append("Maintainers: add `owner-approved` to accept a `needs-owner` result, or `no-changelog` when "
                 "users cannot notice the change. Either label re-runs these checks.")
    return "\n".join(lines) + "\n"


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("gate")
    p.add_argument("--owner-approved", action="store_true")
    p.add_argument("--body", required=True)
    args = p.parse_args(argv)
    gate = json.load(open(args.gate, encoding="utf-8"))
    final = final_verdict(gate, args.owner_approved)
    with open(args.body, "w", encoding="utf-8") as out:
        out.write(body(final, gate.get("reasons", []), args.owner_approved))
    print(final)
    return 0


if __name__ == "__main__":
    sys.exit(main())
