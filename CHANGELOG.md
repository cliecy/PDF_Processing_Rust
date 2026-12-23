# Changelog

All notable user-facing changes to PDF Toolkit. Versions follow [Semantic Versioning](https://semver.org/); release tags are `app-v<version>`. The Chinese part follows the English one.

Entries for 1.2.1 and earlier were reconstructed from the commit history, because the GitHub releases for those versions only contain download assets.

[中文](#更新日志)

## Unreleased

## 2.0.0 - 2026-12-23

- **See the pages you work on.** Delete, Extract, Rotate, Reorder and Split show a picture of every page. Click pages to select them (Shift-click for a run of pages), turn them with the rotate buttons, or drag them into a new order. Typing pages such as `1-3, 5, 8-` still works. (#12)
- **PDF to images needs no extra software.** Poppler is no longer used, so the tool works right after installation on macOS, Windows and Linux. Pictures now show the visible page area, as PDF readers do. Text in Chinese, Japanese or Korean fonts that are not embedded in the PDF uses a system font; on Linux, install Noto Sans CJK if such text is missing. (#12)
- **Passwords.** The new **Password protection** tool adds an open password (AES-256) or removes one you know. Every tool now asks for the password of a protected PDF instead of refusing the file. New files are saved without a password, except by "add password". If the author restricted editing, you need the permissions password to change the file. New passwords cannot contain accented letters such as `é` or voiced kana such as `が`, because macOS Preview could not open the file. (#12)
- **Page numbers and watermarks.** A new tool adds page numbers (position, first page, first number, total) or a text watermark in any language, with a preview of the result. (#12)
- No page is lost silently: every new PDF is reopened and its page count checked before it is saved, and an existing file stays as it was if saving fails. Damaged PDFs are repaired where possible, and refused when content would be lost. If some pages cannot be read, every tool tells you before you save, and Merge shows it next to the file concerned. (#12)
- Split no longer overwrites files that already exist in the output folder. (#12)
- Merge keeps the size, rotation and fonts of pages in PDFs that define them for a group of pages. Rotate now turns such pages correctly too. (#12)
- Images to PDF: phone photos are no longer sideways, and CMYK JPEGs keep their colours. (#12)
- Windows: files in Merge and Images to PDF can now be reordered by dragging. (#12)
- After an error you can go back with your settings kept. (#12)
- The app no longer loads a font from Google and makes no network connections. (#12)
- Upgrading needs no action: the version is 2.0.0 because of the size of this update, all existing tools remain, and the supported systems are the same. If you installed Poppler only for this app, you can remove it. (#12)
- This version was tested by running the app on a Mac with Apple silicon. The Windows and Linux versions are built and tested automatically, but were not tried on real machines. If something does not work there, please open an issue. (#12)

## 1.2.4 - 2026-12-22

- macOS: every release is now signed with the same self-signed certificate, which helps macOS recognize an update as the same app. When you upgrade from 1.2.3 or earlier, macOS may ask again for permissions you already granted, such as access to your Documents or Downloads folder. (#9)

## 1.2.3 - 2026-12-20

- macOS: the app is now fully ad-hoc signed. After downloading, macOS no longer reports it as "damaged"; the first launch may still need **System Settings → Privacy & Security → Open Anyway**. (#6)

## 1.2.2 - 2026-12-20

- Updated frontend and Rust dependencies to fix security advisories, including Vite 6 and lopdf 0.42. (#3)
- Linux: added a Nix flake. `nix run .` starts the app, `nix build .` builds it with Poppler included, and `nix profile add .#pdf-toolkit` installs it with a PDF Toolkit desktop launcher.
- Development: every pull request is now checked automatically (format, lint, tests, frontend build), the release script refuses to overwrite an existing release, and the outdated `build.sh` was removed; use `npm run tauri build`. (#5)

## 1.2.1 - 2026-09-29

- Encrypted PDFs are now rejected with an error by merge, split, delete, extract, compress, rotate and reorder, instead of producing a broken file.
- Images to PDF reports an error when no image is selected.
- PDF to images checks the DPI (9–2400) and the output format (PNG or JPG) before converting.
- Clicking an action button twice quickly no longer starts the operation twice.
- Split: overlapping page ranges are now flagged on screen and the split button is disabled.
- Merge and Images to PDF: adding a file that is already in the list no longer adds it twice.
- Compress: removed the misleading percentage next to the optimization level.

## 1.2.0 - 2026-07-20

First published release. It includes all changes since the first builds, including the unpublished 1.0.1.

- New tool: **Reorder pages**, to change the order of the pages in a PDF.
- Linux builds (AppImage, deb, rpm for x64 and arm64) alongside macOS (Apple Silicon and Intel) and Windows.
- Merge keeps each source document's page size and works more reliably; tool pages keep their state when you switch between them.
- Delete pages refuses to delete every page, and extract pages refuses an empty selection, instead of writing an empty PDF.
- Files that cannot be read (encrypted or corrupt) now show an error in the result card.
- Images to PDF embeds JPEGs without re-encoding (smaller output, no quality loss) and keeps transparent images correct by placing them on white.
- Split, delete and extract no longer keep the removed pages' data in the output file, so outputs are smaller.
- Invalid or duplicate page numbers are rejected with a clear error.
- PDF to images works more reliably: it finds Poppler installed with Scoop or Chocolatey on Windows, and runs Poppler correctly from the Linux AppImage.
- Removed the unused Settings button from the sidebar.

---

# 更新日志

PDF Toolkit 面向用户的主要改动。版本号遵循[语义化版本](https://semver.org/lang/zh-CN/)，release tag 格式为 `app-v<版本号>`。

1.2.1 及更早版本的条目根据提交历史整理，因为这些版本的 GitHub release 只有下载文件，没有说明。

## 未发布

## 2.0.0 - 2026-12-23

- **直接看到要处理的页面。** 删除、提取、旋转、重排和分割会显示每一页的缩略图。点击即可选择页面（按住 Shift 点击可选择连续的多页），用旋转按钮转动页面，或拖动页面调整顺序。仍然可以输入页码，例如 `1-3, 5, 8-`。(#12)
- **PDF 转图片不再需要安装其他软件。** 不再使用 Poppler，在 macOS、Windows 和 Linux 上安装后即可使用。图片现在只包含页面的可见区域，与 PDF 阅读器一致。PDF 中没有嵌入的中日韩字体会用系统字体显示；Linux 上如果缺少这类文字，请安装 Noto Sans CJK。(#12)
- **密码。** 新工具**密码保护**可以添加打开密码（AES-256），或移除已知的密码。所有工具遇到有密码的 PDF 时会询问密码，不再直接拒绝。除「添加密码」外，保存的新文件不带密码。如果作者限制了编辑，修改文件需要权限密码。新密码不能包含 `é`、`が` 这类带附加符号的字符，否则 macOS 预览会打不开文件。(#12)
- **页码与水印。** 新工具可以添加页码（可设置位置、起始页、起始数字和总数）或任意语言的文字水印，并预览结果。(#12)
- 不会悄悄丢失页面：每个新 PDF 在保存前都会重新打开并核对页数；如果保存失败，已有的文件保持不变。损坏的 PDF 会尽量修复，如果会丢失内容则拒绝处理。如果有页面无法读取，每个工具都会在保存前提示，合并时会显示在对应的文件旁。(#12)
- 分割不再覆盖输出文件夹中已有的文件。(#12)
- 如果 PDF 为一组页面统一设置了尺寸、旋转方向或字体，合并后会保留这些设置，旋转也能正确转动这些页面。(#12)
- 图片转 PDF：手机照片不再横过来，CMYK 格式的 JPEG 颜色正确。(#12)
- Windows：合并和图片转 PDF 中的文件现在可以拖动排序。(#12)
- 出错后可以返回修改，之前的设置会保留。(#12)
- 应用不再从 Google 加载字体，也不会连接网络。(#12)
- 升级后无需任何操作：版本号为 2.0.0 是因为这次更新较大，原有工具全部保留，支持的系统不变。如果只为本应用安装过 Poppler，可以将其卸载。(#12)
- 这个版本在 Apple 芯片的 Mac 上运行测试过。Windows 和 Linux 版本经过自动构建和测试，但没有在真实电脑上运行过。如果遇到问题，欢迎提交 issue。(#12)

## 1.2.4 - 2026-12-22

- macOS：从这一版起，每个版本都用同一个自签证书签名，有助于 macOS 把更新识别为同一个应用。从 1.2.3 或更早版本升级时，macOS 可能会再次询问之前已授予的权限，例如访问「文稿」或「下载」文件夹。(#9)

## 1.2.3 - 2026-12-20

- macOS：应用现在有完整的 ad-hoc 签名。下载后 macOS 不会再提示「已损坏，无法打开」；首次打开可能仍需要在 **系统设置 → 隐私与安全性 → 仍要打开** 中放行。(#6)

## 1.2.2 - 2026-12-20

- 升级前端和 Rust 依赖以修复安全公告，包括 Vite 6 和 lopdf 0.42。(#3)
- Linux：新增 Nix flake。`nix run .` 启动应用，`nix build .` 构建（已包含 Poppler），`nix profile add .#pdf-toolkit` 安装并添加 PDF Toolkit 桌面启动项。
- 开发：每个 PR 都会自动检查（格式、lint、测试、前端构建）；发版脚本会拒绝覆盖已有的 release；删除了过时的 `build.sh`，请改用 `npm run tauri build`。(#5)

## 1.2.1 - 2026-09-29

- 合并、分割、删除、提取、压缩、旋转、重排遇到加密 PDF 时会报错，不再输出损坏的文件。
- 图片转 PDF 在没有选择图片时会报错。
- PDF 转图片会先检查 DPI（9–2400）和输出格式（PNG 或 JPG）。
- 快速连点操作按钮不会再重复执行。
- 分割：页面范围重叠时会在界面上提示，并禁用分割按钮。
- 合并和图片转 PDF：重复添加列表中已有的文件不会再出现两次。
- 压缩：去掉了优化等级旁容易误解的百分比。

## 1.2.0 - 2026-07-20

第一个正式发布的版本，包含从最初构建以来的全部改动（包括未发布的 1.0.1）。

- 新工具：**页面重排**，调整 PDF 页面的先后顺序。
- 新增 Linux 安装包（x64 和 arm64 的 AppImage、deb、rpm），同时提供 macOS（Apple Silicon 和 Intel）和 Windows 版本。
- 合并保留每个源文件的页面尺寸，流程更可靠；在工具之间切换时会保留各页面的状态。
- 删除页面不允许删除全部页面，提取页面不允许空选择，不再写出空 PDF。
- 无法读取的文件（加密或损坏）会在结果卡片中显示错误。
- 图片转 PDF 直接嵌入 JPEG，不再重新编码（文件更小、无画质损失），透明图片会正确地叠加在白色背景上。
- 分割、删除、提取的输出文件不再残留被删除页面的数据，文件更小。
- 无效或重复的页码会给出明确的错误提示。
- PDF 转图片更可靠：能找到 Windows 上用 Scoop 或 Chocolatey 安装的 Poppler，Linux AppImage 中也能正确调用 Poppler。
- 移除了侧边栏中没有功能的「设置」按钮。
