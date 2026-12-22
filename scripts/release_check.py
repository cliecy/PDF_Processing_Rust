#!/usr/bin/env python3
"""Decide whether the current version on main has to be released, and from which commit.

Used by the `check` job of .github/workflows/release.yml, in a full checkout of main with `gh`
authenticated. Prints the reason and writes release, sha, tools, version and tag to $GITHUB_OUTPUT.

  release_check.py --repo OWNER/NAME [--manual] [--dry-run]
"""
import argparse
import json
import os
import re
import subprocess
import sys

CONF = "src-tauri/tauri.conf.json"
CI_WORKFLOW = "ci.yml"


def run(*cmd):
    return subprocess.run(cmd, check=True, stdout=subprocess.PIPE, text=True).stdout


def decide(tag, sha, published, tag_sha, ci, manual=False):
    """Return (action, reason); action is release, skip, wait or fail.

    published: a non-draft GitHub release exists for the tag
    tag_sha:   the commit the tag points at, or None
    ci:        (status, conclusion) of the release commit's own CI run, or None
    """
    if published:
        return "skip", f"{tag} is already published. Nothing to release."
    if tag_sha and tag_sha != sha:
        return "fail", (f"The tag {tag} exists without a published release and points at {tag_sha}, "
                        f"not at the release commit {sha}. A maintainer has to look at the tag.")
    if ci is None:
        # CI starts on every push to main, so its run is about to appear. A manual run has nothing to wait for.
        return ("fail" if manual else "wait"), f"There is no CI run for the release commit {sha} yet."
    status, conclusion = ci
    if status != "completed":
        return "wait", f"CI for the release commit {sha} is still running; its completion releases {tag}."
    if conclusion != "success":
        return "fail", (f"CI for the release commit {sha} concluded {conclusion}. Re-run that CI run if the "
                        "failure was temporary, or fix main and merge a new release PR.")
    resumed = " (resuming: the tag exists, the release does not)" if tag_sha else ""
    return "release", f"Releasing {tag} from {sha}{resumed}."


def version_at(commit):
    return json.loads(run("git", "show", f"{commit}:{CONF}"))["version"]


def release_commit(head="HEAD"):
    """The commit on the first-parent history of `head` that introduced its current version."""
    version, found = version_at(head), None
    # Newest first. Commits that changed the file without changing the version are passed over.
    for commit in run("git", "log", "--first-parent", "--format=%H", head, "--", CONF).split():
        if version_at(commit) != version:
            break
        found = commit
    return found, version


def is_published(repo, tag):
    out = run("gh", "api", "--paginate", f"repos/{repo}/releases?per_page=100",
              "--jq", ".[] | select(.draft | not) | .tag_name")
    return tag in out.split()


def tag_commit(tag):
    refs = dict(reversed(l.split("\t")) for l in run(
        "git", "ls-remote", "origin", f"refs/tags/{tag}", f"refs/tags/{tag}^{{}}").splitlines())
    # An annotated tag also lists the commit it points at, as "<tag>^{}".
    return refs.get(f"refs/tags/{tag}^{{}}") or refs.get(f"refs/tags/{tag}")


def ci_run(repo, sha):
    runs = json.loads(run("gh", "api", f"repos/{repo}/actions/workflows/{CI_WORKFLOW}/runs"
                          f"?head_sha={sha}&event=push&branch=main&per_page=1"))["workflow_runs"]
    return (runs[0]["status"], runs[0]["conclusion"]) if runs else None


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--repo", required=True)
    p.add_argument("--manual", action="store_true", help="started by hand, not by a CI run")
    p.add_argument("--dry-run", action="store_true", help="go ahead whatever the decision is")
    args = p.parse_args(argv)

    sha, version = release_commit()
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"Unexpected version {version!r} in {CONF}")
    tag = f"app-v{version}"
    action, reason = decide(tag, sha, is_published(args.repo, tag), tag_commit(tag),
                            ci_run(args.repo, sha), args.manual)
    if args.dry_run:
        print(f"::notice::Dry run of {tag} from {sha}. A real run would {action}: {reason}")
        action = "release"
    else:
        print({"fail": "::error::", "wait": "::notice::"}.get(action, "") + reason)

    with open(os.environ.get("GITHUB_OUTPUT", os.devnull), "a", encoding="utf-8") as out:
        for key, value in (("release", "true" if action == "release" else "false"), ("sha", sha),
                           ("tools", run("git", "rev-parse", "HEAD").strip()),
                           ("version", version), ("tag", tag)):
            out.write(f"{key}={value}\n")
    return 1 if action == "fail" else 0


if __name__ == "__main__":
    sys.exit(main())
