#!/usr/bin/env python3
"""Prepare a PDF Toolkit release the way AGENTS.md "Releases" describes.

  pending            exit 0 and print the number of Unreleased lines if there are any, else exit 1
  version            print the version; fail if the files that hold it disagree
  prepare --bump B   bump the version everywhere (B = patch, minor or major) and move both Unreleased
                     sections under the new version; print the new version
  notes VERSION      print the release notes built from that version's CHANGELOG sections

It only edits text files. It never builds, signs or runs anything.
"""
import argparse
import datetime
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# Every place that holds the version. Group 1 is what precedes it, group 2 the version itself.
VERSION_FIELDS = [
    ("src-tauri/tauri.conf.json", r'(^  "version": ")([^"]*)'),
    ("package.json", r'(^  "version": ")([^"]*)'),
    ("package-lock.json", r'(\A\{\n  "name": "[^"]*",\n  "version": ")([^"]*)'),
    ("package-lock.json", r'(^    "": \{\n      "name": "[^"]*",\n      "version": ")([^"]*)'),
    ("src-tauri/Cargo.toml", r'(\A\[package\]\n(?:[^\[\n].*\n)*?version = ")([^"]*)'),
    ("src-tauri/Cargo.lock", r'(^name = "pdf-toolkit"\nversion = ")([^"]*)'),
]
EN_HEAD, ZH_HEAD = "## Unreleased", "## 未发布"
SECTION_END = re.compile(r"^(#{1,2} |---$)", re.M)


def read(root, rel):
    return (root / rel).read_text(encoding="utf-8")


def write(root, rel, text):
    (root / rel).write_text(text, encoding="utf-8", newline="\n")


def current_version(root):
    found = []
    for rel, pattern in VERSION_FIELDS:
        m = re.search(pattern, read(root, rel), re.M)
        if not m:
            raise SystemExit(f"No version found in {rel}")
        found.append((rel, m.group(2)))
    if len({v for _, v in found}) != 1:
        raise SystemExit("The version differs between files: " + ", ".join(f"{r} {v}" for r, v in found))
    return found[0][1]


def next_version(version, bump):
    major, minor, patch = (int(x) for x in version.split("."))
    if bump == "patch":
        return f"{major}.{minor}.{patch + 1}"
    if bump == "minor":
        return f"{major}.{minor + 1}.0"
    if bump == "major":
        return f"{major + 1}.0.0"
    raise SystemExit(f"Unknown bump {bump!r}: use patch, minor or major.")


def section(changelog, head):
    """Return (start, end) of the body of the section that begins with `head`."""
    m = re.search(r"^%s\n" % re.escape(head), changelog, re.M)
    if not m:
        raise SystemExit(f"CHANGELOG.md has no '{head}' section")
    end = SECTION_END.search(changelog, m.end())
    return m.end(), (end.start() if end else len(changelog))


def entries(text):
    return [l for l in text.splitlines() if re.match(r"\s*[-*] +\S", l)]


def clean(body):
    """Drop headings (### Added, ...) that have no entries below them."""
    parts = re.split(r"^(?=#{3,} )", body, flags=re.M)
    return "".join(p for i, p in enumerate(parts) if entries(p) or (i == 0 and p.strip())).strip()


def unreleased(changelog):
    return [clean(changelog[slice(*section(changelog, head))]) for head in (EN_HEAD, ZH_HEAD)]


def version_section(changelog, version):
    """English and Chinese bodies of `## X.Y.Z - YYYY-MM-DD`."""
    heads = list(re.finditer(r"^## %s(?: - .*)?\n" % re.escape(version), changelog, re.M))
    if len(heads) != 2:
        raise SystemExit(f"Expected {version} in both parts of CHANGELOG.md, found {len(heads)}")
    bodies = []
    for m in heads:
        end = SECTION_END.search(changelog, m.end())
        bodies.append(clean(changelog[m.end():end.start() if end else len(changelog)]))
    if not all(entries(b) for b in bodies):
        raise SystemExit(f"The {version} sections of CHANGELOG.md need entries in both languages.")
    return bodies


def pending(root=ROOT):
    return sum(len(entries(body)) for body in unreleased(read(root, "CHANGELOG.md")))


def prepare(root, bump, date=None):
    new = next_version(current_version(root), bump)
    date = date or datetime.date.today().isoformat()

    changelog = read(root, "CHANGELOG.md")
    en, zh = unreleased(changelog)
    if not entries(en) or not entries(zh):
        raise SystemExit("Both Unreleased sections need entries before a release.")
    if re.search(r"^## %s( |$)" % re.escape(new), changelog, re.M):
        raise SystemExit(f"CHANGELOG.md already has a {new} section.")
    for head, body in ((EN_HEAD, en), (ZH_HEAD, zh)):
        a, b = section(changelog, head)
        changelog = changelog[:a] + f"\n## {new} - {date}\n\n{body}\n\n" + changelog[b:]
    write(root, "CHANGELOG.md", changelog)

    for rel, pattern in VERSION_FIELDS:
        write(root, rel, re.sub(pattern, lambda m: m.group(1) + new, read(root, rel), count=1, flags=re.M))
    return new


def notes(root, version):
    en, zh = version_section(read(root, "CHANGELOG.md"), version)
    return f"""## 更新内容
{zh}

## 升级说明
- 从本页下载对应平台的安装包，直接覆盖安装旧版本即可。
- Mac 版使用固定的自签证书，未经 Apple 公证：macOS 首次打开时可能需要到 **系统设置 → 隐私与安全性 → 仍要打开** 放行；Windows 的 SmartScreen 可能需要点 **更多信息 → 仍要运行**。
- PDF 转图片仍需要安装 Poppler：macOS 用 `brew install poppler`，Debian/Ubuntu 用 `sudo apt install poppler-utils`，Windows 请安装 Poppler for Windows 并加入 `PATH`。
- 发布前的检查：该提交的 CI（格式、lint、测试）、发布流程中各平台的 `cargo test`、两个 macOS 安装包的签名检查，以及上传后重新下载全部安装包核对。任何一项失败都不会发布。

## What's changed
{en}

## Upgrade notes
- Download the asset for your platform from this release and install it over the old version.
- The Mac app is signed with a consistent self-signed certificate and is not notarized by Apple: on macOS the first launch may need **System Settings → Privacy & Security → Open Anyway**. On Windows, SmartScreen may need **More info → Run anyway**.
- PDF → image still needs Poppler: `brew install poppler` on macOS, `sudo apt install poppler-utils` on Debian/Ubuntu, or Poppler for Windows on `PATH`.
- Checks before publishing: CI on the released commit (format, lint, tests), `cargo test` in the release workflow on every platform, signature checks of both macOS bundles, and a second download of every uploaded asset to compare it with the build. If any of them fails, nothing is published.
"""


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--root", type=Path, default=ROOT)
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("pending")
    sub.add_parser("version")
    pp = sub.add_parser("prepare")
    pp.add_argument("--bump", choices=["patch", "minor", "major"], default="patch")
    pn = sub.add_parser("notes")
    pn.add_argument("version")
    args = p.parse_args(argv)

    if args.cmd == "pending":
        n = pending(args.root)
        print(n)
        return 0 if n else 1
    if args.cmd == "version":
        print(current_version(args.root))
    elif args.cmd == "prepare":
        print(prepare(args.root, args.bump))
    elif args.cmd == "notes":
        sys.stdout.buffer.write(notes(args.root, args.version.lstrip("v")).encode("utf-8"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
