"""The PR gate, the release preparation and the release decision follow AGENTS.md."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

project = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(project / "scripts"))
import pr_gate  # noqa: E402
import pr_report  # noqa: E402
import prepare_release  # noqa: E402
import release_check  # noqa: E402


def f(name, patch=""):
    return {"filename": name, "status": "modified", "patch": patch}


CHANGELOG_BOTH = f("CHANGELOG.md", "@@ -9 +9,2 @@\n ## Unreleased\n+- Fix merging.\n@@ -65 +66,2 @@\n+- 修复合并。\n")
CODE = f("src-tauri/src/pdf_operations.rs")


class Gate(unittest.TestCase):
    def verdict(self, files, external=True, **kw):
        return pr_gate.check(files, external, **kw)["verdict"]

    def test_docs_only_is_ready(self):
        self.assertEqual(self.verdict([f("README.md")]), "ready")

    def test_user_visible_change_needs_both_changelog_lines(self):
        for name in [CODE["filename"], "src/pages/MergePdf.tsx", "src-tauri/tauri.conf.json"]:
            self.assertEqual(self.verdict([f(name)]), "changes", name)
            self.assertEqual(self.verdict([f(name), f("CHANGELOG.md", "+- Fix merging.\n")]), "changes", name)
            self.assertEqual(self.verdict([f(name), f("CHANGELOG.md", "+- 修复合并。\n")]), "changes", name)
            self.assertEqual(self.verdict([f(name), CHANGELOG_BOTH]), "ready", name)

    def test_no_changelog_label_skips_only_the_changelog_rule(self):
        self.assertEqual(self.verdict([CODE], no_changelog=True), "ready")
        self.assertEqual(self.verdict([CODE, f("LICENSE")], no_changelog=True), "owner")
        self.assertEqual(self.verdict([CODE, f("dist/index.html")], no_changelog=True), "changes")

    def test_protected_files_need_the_owner_on_external_prs(self):
        for name in ["LICENSE", ".github/workflows/ci.yml", ".github/import-macos-key.sh", ".github/MAINTAINERS",
                     "scripts/tauri-build-checked.sh", "scripts/prepare_release.py"]:
            self.assertEqual(self.verdict([f(name)]), "owner", name)
            self.assertEqual(self.verdict([f(name)], external=False), "ready", name)
        moved = {**f("docs/LICENSE"), "previous_filename": "LICENSE"}
        self.assertEqual(self.verdict([moved]), "owner")

    def test_permissions_and_versions_need_the_owner(self):
        caps = f("src-tauri/capabilities/pdf-toolkit-capabilities.json")
        self.assertEqual(self.verdict([caps], external=False), "owner")
        for name, line in [("src-tauri/tauri.conf.json", '+  "version": "9.9.9",'),
                           ("package.json", '+  "version": "9.9.9",'), ("src-tauri/Cargo.toml", '+version = "9.9.9"')]:
            patch = f(name, "@@ -1 +1 @@\n" + line + "\n")
            self.assertEqual(self.verdict([patch, CHANGELOG_BOTH], external=False), "owner", name)
        dependency = f("src-tauri/Cargo.toml", '@@ -1 +1 @@\n+lopdf = { version = "0.43" }\n')
        self.assertEqual(self.verdict([dependency]), "ready")

    def test_junk_and_keys(self):
        for name in ["dist/index.html", "src-tauri/target/release/x", "sample.pdf", ".env"]:
            self.assertEqual(self.verdict([f(name)]), "changes", name)
        self.assertEqual(self.verdict([f(".github/release.p12")], external=False), "blocked")

    def test_release_pr(self):
        ok = [f(n) for n in sorted(pr_gate.RELEASE_FILES)]
        self.assertEqual(self.verdict(ok, external=False, release_pr=True), "ready")
        self.assertEqual(self.verdict(ok + [CODE], external=False, release_pr=True), "owner")
        # What `prepare` edits is exactly what the gate lets through.
        self.assertEqual(pr_gate.RELEASE_FILES, {"CHANGELOG.md", *(rel for rel, _ in prepare_release.VERSION_FIELDS)})


class Report(unittest.TestCase):
    def test_owner_approval_only_overrides_owner(self):
        self.assertEqual(pr_report.final_verdict({"verdict": "owner"}, owner_approved=True), "ready")
        self.assertEqual(pr_report.final_verdict({"verdict": "owner"}), "owner")
        self.assertEqual(pr_report.final_verdict({"verdict": "changes"}, owner_approved=True), "changes")
        self.assertEqual(pr_report.final_verdict({"verdict": "blocked"}, owner_approved=True), "blocked")
        # A missing CHANGELOG line still counts once the owner has accepted the rest.
        both = pr_gate.check([f("LICENSE"), CODE], external=True)
        self.assertEqual(both["verdict"], "owner")
        self.assertEqual(pr_report.final_verdict(both, owner_approved=True), "changes")

    def test_body_has_marker_and_reasons(self):
        text = pr_report.body("changes", ["Add a CHANGELOG line."])
        self.assertTrue(text.startswith(pr_report.MARKER))
        self.assertIn("- Add a CHANGELOG line.", text)
        workflow = (project / ".github/workflows/pr-review.yml").read_text(encoding="utf-8")
        self.assertIn(pr_report.MARKER, workflow)


class Release(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        for rel in {"CHANGELOG.md", *(rel for rel, _ in prepare_release.VERSION_FIELDS)}:
            (self.root / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(project / rel, self.root / rel)
        # Fails if the version files of the repository disagree.
        self.version = prepare_release.current_version(project)

    def set_unreleased(self, en="", zh=""):
        """Replace the Unreleased bodies, whatever the real CHANGELOG holds today."""
        path = self.root / "CHANGELOG.md"
        text = path.read_text(encoding="utf-8")
        for head, body in ((prepare_release.EN_HEAD, en), (prepare_release.ZH_HEAD, zh)):
            a, b = prepare_release.section(text, head)
            text = text[:a] + "\n" + (body + "\n\n" if body else "") + text[b:]
        path.write_text(text, encoding="utf-8")

    def test_next_version(self):
        self.assertEqual(prepare_release.next_version("1.2.3", "patch"), "1.2.4")
        self.assertEqual(prepare_release.next_version("1.2.3", "minor"), "1.3.0")
        self.assertEqual(prepare_release.next_version("1.2.3", "major"), "2.0.0")
        with self.assertRaises(SystemExit):
            prepare_release.next_version("1.2.3", "huge")

    def test_prepare_moves_entries_and_bumps(self):
        self.set_unreleased("- Fix a thing.", "- 修复一个问题。")
        before = (self.root / "CHANGELOG.md").read_text(encoding="utf-8")
        files = {rel: (self.root / rel).read_text(encoding="utf-8") for rel, _ in prepare_release.VERSION_FIELDS}
        self.assertEqual(prepare_release.pending(self.root), 2)

        new = prepare_release.prepare(self.root, "minor", date="2030-01-02")
        self.assertEqual(new, prepare_release.next_version(self.version, "minor"))
        self.assertEqual(prepare_release.current_version(self.root), new)
        self.assertEqual(prepare_release.pending(self.root), 0)
        after = (self.root / "CHANGELOG.md").read_text(encoding="utf-8")
        self.assertEqual(after, before
                         .replace("## Unreleased\n", f"## Unreleased\n\n## {new} - 2030-01-02\n")
                         .replace("## 未发布\n", f"## 未发布\n\n## {new} - 2030-01-02\n"))

        # Only the app's own version lines changed.
        for rel, old in files.items():
            changed = [(a, b) for a, b in zip(old.splitlines(), (self.root / rel).read_text(encoding="utf-8").splitlines())
                       if a != b]
            self.assertEqual(len(changed), 2 if rel == "package-lock.json" else 1, rel)
            for a, b in changed:
                self.assertEqual(b, a.replace(self.version, new), rel)
        lock = json.loads((self.root / "package-lock.json").read_text(encoding="utf-8"))
        self.assertEqual((lock["version"], lock["packages"][""]["version"]), (new, new))

        notes = prepare_release.notes(self.root, new)
        self.assertTrue(notes.startswith("## 更新内容\n- 修复一个问题。\n\n## 升级说明\n- "))
        self.assertIn("\n\n## What's changed\n- Fix a thing.\n\n## Upgrade notes\n- ", notes)

    def test_prepare_refuses_empty(self):
        for en, zh in [("", ""), ("- Only English.", ""), ("", "- 只有中文。"), ("### Added\n\n### Fixed", "### 新增")]:
            self.set_unreleased(en, zh)
            with self.assertRaises(SystemExit):
                prepare_release.prepare(self.root, "patch")
        self.assertEqual(prepare_release.current_version(self.root), self.version)

    def test_headings_without_entries_are_dropped(self):
        self.set_unreleased("### Added\n\n### Fixed\n\n- Fix a thing.\n\n### Removed", "### 新增\n\n- 新增一项。\n\n### 修复")
        self.assertEqual(prepare_release.pending(self.root), 2)
        new = prepare_release.prepare(self.root, "patch")
        en, zh = prepare_release.version_section((self.root / "CHANGELOG.md").read_text(encoding="utf-8"), new)
        self.assertEqual((en, zh), ("### Fixed\n\n- Fix a thing.", "### 新增\n\n- 新增一项。"))

    def test_version_files_must_agree(self):
        path = self.root / "src-tauri/Cargo.toml"
        path.write_text(path.read_text(encoding="utf-8").replace(self.version, "0.0.1", 1), encoding="utf-8")
        with self.assertRaises(SystemExit):
            prepare_release.current_version(self.root)

    def test_notes_need_the_version_in_both_languages(self):
        with self.assertRaises(SystemExit):
            prepare_release.notes(self.root, "9.9.9")
        self.assertIn("## 更新内容\n- ", prepare_release.notes(project, "1.2.3"))


class Decision(unittest.TestCase):
    def action(self, published=False, tag_sha=None, ci=("completed", "success"), manual=False):
        return release_check.decide("app-v1.2.4", "abc", published, tag_sha, ci, manual)[0]

    def test_not_yet_released(self):
        self.assertEqual(self.action(), "release")

    def test_already_published(self):
        self.assertEqual(self.action(published=True, tag_sha="abc"), "skip")
        self.assertEqual(self.action(published=True, tag_sha="other", ci=None), "skip")

    def test_tag_without_release(self):
        self.assertEqual(self.action(tag_sha="abc"), "release")
        self.assertEqual(self.action(tag_sha="other"), "fail")

    def test_ci_not_finished(self):
        for status in ("queued", "in_progress"):
            self.assertEqual(self.action(ci=(status, None)), "wait")
            self.assertEqual(self.action(ci=(status, None), manual=True), "wait")
        self.assertEqual(self.action(ci=None), "wait")
        self.assertEqual(self.action(ci=None, manual=True), "fail")

    def test_ci_failed(self):
        for conclusion in ("failure", "cancelled", "timed_out"):
            self.assertEqual(self.action(ci=("completed", conclusion)), "fail")


class ReleaseCommit(unittest.TestCase):
    """Finding the commit that introduced the current version, in a throwaway repository."""

    def git(self, *args):
        return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args],
                              cwd=self.root, check=True, capture_output=True, text=True).stdout.strip()

    def commit(self, version=None, other=""):
        if version:
            self.version = version
        path = self.root / release_check.CONF
        path.parent.mkdir(exist_ok=True)
        path.write_text(json.dumps({"version": self.version, "other": other}), encoding="utf-8")
        self.git("add", ".")
        self.git("commit", "-q", "--allow-empty", "-m", "c")
        return self.git("rev-parse", "HEAD")

    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        self.git("init", "-q", "-b", "main")
        run = release_check.run
        self.addCleanup(setattr, release_check, "run", run)
        release_check.run = lambda *cmd: subprocess.run(
            cmd, cwd=self.root, check=True, capture_output=True, text=True).stdout

    def test_later_commits_do_not_move_the_release(self):
        first = self.commit("1.0.0")
        self.assertEqual(release_check.release_commit(), (first, "1.0.0"))
        bump = self.commit("1.0.1")
        self.commit()                   # does not touch the file
        self.commit(other="changed")    # touches the file, same version
        self.assertEqual(release_check.release_commit(), (bump, "1.0.1"))

    def test_revert_and_merge_commit(self):
        self.commit("1.0.0")
        self.commit("1.0.1")
        reverted = self.commit("1.0.0")
        self.assertEqual(release_check.release_commit(), (reverted, "1.0.0"))
        self.git("switch", "-q", "-c", "topic")
        self.commit("1.0.2")
        self.git("switch", "-q", "main")
        self.git("merge", "-q", "--no-ff", "-m", "m", "topic")
        # CI ran for the merge commit, not for the commit inside the merged branch.
        self.assertEqual(release_check.release_commit(), (self.git("rev-parse", "HEAD"), "1.0.2"))

    def test_tag_commit(self):
        sha = self.commit("1.0.0")
        self.git("remote", "add", "origin", str(self.root))
        self.assertIsNone(release_check.tag_commit("app-v1.0.0"))
        self.git("tag", "app-v1.0.0")
        self.git("tag", "-a", "-m", "x", "annotated")
        self.assertEqual(release_check.tag_commit("app-v1.0.0"), sha)
        self.assertEqual(release_check.tag_commit("annotated"), sha)


if __name__ == "__main__":
    unittest.main()
