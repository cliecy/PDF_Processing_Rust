#!/usr/bin/env python3
"""Check a pull request against the merge bar in AGENTS.md.

Input: the JSON array from `gh api repos/{repo}/pulls/{n}/files` (filename, status, patch).
Output: one JSON object, {"verdict": ..., "reasons": [...]}, where verdict is
  ready    nothing in the rules stops it (CI and the review still have to pass),
  changes  the author has something small to fix,
  owner    the owner must decide (protected files, app permissions, a version change),
  blocked  the PR contains something no PR may contain (signing key files).

The rules only look at file names and added lines, never run PR code.
"""
import argparse
import fnmatch
import json
import re
import sys

# External PRs that touch these need the owner. scripts/ holds only signing, release and review scripts.
PROTECTED = ["LICENSE", ".github/*", "scripts/*"]
KEYS = ["*.p12", "*.pfx", "*.pem", "*.key", "*.keychain", "*.keychain-db"]
RELEASE_FILES = {"CHANGELOG.md", "package.json", "package-lock.json", "src-tauri/tauri.conf.json",
                 "src-tauri/Cargo.toml", "src-tauri/Cargo.lock"}
VERSION_LINE = {
    "src-tauri/tauri.conf.json": re.compile(r'^\+  "version":', re.M),
    "package.json": re.compile(r'^\+  "version":', re.M),
    "src-tauri/Cargo.toml": re.compile(r"^\+version = ", re.M),
}
# Files users would notice a change in.
USER_VISIBLE = ["src/*", "public/*", "index.html", "src-tauri/src/*", "src-tauri/icons/*",
                "src-tauri/tauri.conf.json"]
JUNK = ["dist/*", "node_modules/*", "src-tauri/target/*", "*.pdf", "*.DS_Store", "*.pyc",
        ".idea/*", ".vscode/*", ".env", ".env.*", ".claude/settings.local.json"]
CJK = re.compile(r"[\u4e00-\u9fff]")


def matches(name, patterns):
    return any(fnmatch.fnmatchcase(name, p) for p in patterns)


def added_bullets(patch):
    return [l[1:].strip() for l in (patch or "").splitlines()
            if l.startswith("+") and not l.startswith("+++") and l[1:].lstrip().startswith("- ")]


def check(files, external, release_pr=False, no_changelog=False):
    # A rename also touches the old path.
    names = [f["filename"] for f in files] + [f["previous_filename"] for f in files if f.get("previous_filename")]
    by_name = {f["filename"]: f for f in files}
    blocked, owner, changes = [], [], []

    keys = [n for n in names if matches(n, KEYS)]
    if keys:
        blocked.append("Contains key or certificate files, which must never be committed: " + ", ".join(keys))

    if release_pr:
        extra = [n for n in names if n not in RELEASE_FILES]
        if extra:
            owner.append("The release PR changes files a release should not touch: " + ", ".join(extra))
        return verdict(blocked, owner, changes)

    protected = [n for n in names if matches(n, PROTECTED)]
    if protected and external:
        owner.append("Touches protected files: " + ", ".join(protected))

    if any(n.startswith("src-tauri/capabilities/") for n in names):
        owner.append("Changes the app's Tauri permissions (src-tauri/capabilities/).")

    bumped = [n for n, line in VERSION_LINE.items() if line.search(by_name.get(n, {}).get("patch") or "")]
    if bumped:
        owner.append("Changes the version (" + ", ".join(bumped) + "). Merging that publishes a release, "
                     "so versions are bumped only by the release PR.")

    junk = [n for n in names if matches(n, JUNK)]
    if junk:
        changes.append("Remove generated or local files: " + ", ".join(junk))

    # A maintainer's `no-changelog` label says users cannot notice the change. Only the CHANGELOG rule is skipped.
    if not no_changelog and any(matches(n, USER_VISIBLE) for n in names):
        bullets = added_bullets(by_name.get("CHANGELOG.md", {}).get("patch"))
        has_zh = any(CJK.search(b) for b in bullets)
        has_en = any(not CJK.search(b) for b in bullets)
        if not (has_zh and has_en):
            changes.append("Add one line to both Unreleased sections of CHANGELOG.md "
                           "(English and 中文), unless users cannot notice the change.")

    return verdict(blocked, owner, changes)


def verdict(blocked, owner, changes):
    for name, reasons in (("blocked", blocked), ("owner", owner), ("changes", changes)):
        if reasons:
            return {"verdict": name, "reasons": blocked + owner + changes, "changes": bool(changes)}
    return {"verdict": "ready", "reasons": [], "changes": False}


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("files", help="JSON file from the pulls/{n}/files API, or - for stdin")
    p.add_argument("--external", action="store_true", help="the author is not a maintainer")
    p.add_argument("--release-pr", action="store_true", help="the PR is a release PR from this repository")
    p.add_argument("--no-changelog", action="store_true",
                   help="a maintainer labelled the PR no-changelog: users cannot notice the change")
    args = p.parse_args(argv)
    text = sys.stdin.read() if args.files == "-" else open(args.files, encoding="utf-8").read()
    data = json.loads(text)
    # `gh api --paginate --slurp` gives a list of pages.
    if data and isinstance(data[0], list):
        data = [f for page in data for f in page]
    print(json.dumps(check(data, args.external, args.release_pr, args.no_changelog), ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
