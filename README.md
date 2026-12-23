# PDF Toolkit

一个跨平台的 PDF 处理工具，基于 Tauri 构建，支持 macOS、Windows 和 Linux。

## 功能特性

### PDF 编辑
- **PDF 合并** - 将多个 PDF 文件合并为一个
- **PDF 分割** - 点击新文件的第一页，或输入页面范围，将 PDF 分割为多个文件
- **删除页面** - 从 PDF 中删除指定页面
- **提取页面** - 从 PDF 中提取指定页面
- **旋转页面** - 左转或右转全部或部分页面
- **页面重排** - 拖动页面，调整先后顺序
- **页码与水印** - 在每一页上添加页码或文字水印，保存前可预览

删除、提取、旋转、重排和分割会直接显示每一页的缩略图。可以点击或拖动页面，也可以输入页码，例如 `1-3, 5, 8-`；按住 Shift 点击可选择连续的多页。

### 转换与优化
- **PDF 压缩** - 减小 PDF 文件体积
- **图片转 PDF** - 将 JPEG、PNG、GIF、WebP 转换为 PDF
- **PDF 转图片** - 将 PDF 页面转换为 PNG 或 JPG，无需安装其他软件

### 密码
- **密码保护** - 为 PDF 添加打开密码（AES-256），或移除已知的密码
- 所有工具都能打开有密码的 PDF，打开时会询问密码。除「添加密码」外，保存的新文件不带密码

所有处理都在本机完成，应用不会连接网络。

## 系统要求

### 运行要求
- macOS 10.13+、Windows 10+ 或主流桌面 Linux 发行版
- PDF 中没有嵌入的中日韩字体会使用系统字体显示。Linux 上如果这类文字显示不出来，请安装 Noto Sans CJK

### 开发要求
- Node.js >= 18（运行 `npm test` 需要 22.18 或更高版本）
- Rust >= 1.92

## NixOS

启用 Nix 的 `nix-command` 和 `flakes` 后，可在本项目目录中运行以下命令。Flake 支持 x86_64 和 aarch64 Linux。

```bash
nix run .      # 启动 PDF Toolkit
nix build .    # 构建到 ./result，可执行文件为 ./result/bin/pdf-toolkit
```

要将命令加入当前用户的 PATH，并在应用菜单中搜索 **PDF Toolkit**，运行 `nix profile add .#pdf-toolkit`。如果通过 NixOS 配置安装，将 `inputs.pdf-toolkit.packages.${pkgs.stdenv.hostPlatform.system}.default` 加入 `environment.systemPackages` 后重建系统（假设该 flake 输入名为 `pdf-toolkit`）。

要开发桌面应用，可使用 flake 提供的 Rust、Node.js 和 WebKitGTK 环境：

```bash
nix develop
npm ci
npm run tauri dev
```

## 安装依赖

```bash
# 安装前端依赖
npm install
```

## 开发

```bash
npm run tauri dev
```

## 构建

### 打包成 DMG（分发给别人）

在 **macOS** 上执行：

```bash
# 1. 安装依赖（首次或更新后）
npm install

# 2. 打包（会生成 .app 和 .dmg）
npm run tauri build
```

打包完成后，DMG 文件位置：

- **Apple Silicon**：`src-tauri/target/release/bundle/dmg/PDF Toolkit_<version>_aarch64.dmg`
- **Intel Mac**：先执行 `npm run tauri build -- --target x86_64-apple-darwin`，产物在 `src-tauri/target/x86_64-apple-darwin/release/bundle/dmg/`

把生成的 **.dmg** 发给对方即可。对方双击 DMG → 把「PDF Toolkit」拖到「应用程序」→ 完成安装。

### 仅构建当前架构

```bash
npm run tauri build
```

构建产物目录：`src-tauri/target/release/bundle/`
- `macos/`：PDF Toolkit.app
- `dmg/`：PDF Toolkit_<version>_aarch64.dmg（或 x86_64）

## 技术栈

- **前端**: React + TypeScript + Tailwind CSS
- **后端**: Rust + Tauri v2
- **PDF 处理**: lopdf（编辑）、hayro（页面渲染），均为纯 Rust

## 维护

维护流程（构建、测试、发版、处理 issue 和 PR）见 [AGENTS.md](AGENTS.md)，版本改动记录见 [CHANGELOG.md](CHANGELOG.md)。

## 许可证

[MIT License](LICENSE)
