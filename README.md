# Shuttle Desktop

Shuttle 是一款基于 Tauri 2、React 和 Rust 的桌面命令管理工具，兼容 Flutter Shuttle 的 JSON 配置。你可以按项目保存常用命令，一键启动本地开发服务、查看实时日志，或在系统终端中打开 SSH 会话。

```bash
npm ci
# 启动桌面应用
npm run tauri dev
# 仅构建 macOS 调试应用
npm run tauri -- build --debug --bundles app
```

默认窗口 1080×700，最小 860×560。单独运行 `npm run dev` 只会启动 Vite，浏览器中会提示使用桌面应用。

- **命令管理**　支持新增、编辑、删除和多行脚本。在某个分类下新增命令会自动填入当前分类，分类留空时归入 `General`。
- **分类与搜索**　从侧栏切换 **全部命令**、**正在运行** 或具体分类，在当前列表中按名称、分类或命令内容搜索。
- **运行与日志**　在 Shuttle 中启停后台任务、查看实时输出。需要键盘交互时可将命令交给 macOS「终端」执行。
- **登录自启动**　在侧栏开启 **开机自启动**，再为指定命令开启 **登录后运行**。登录 macOS 时自动执行选中的命令，手动打开 Shuttle 不会触发这些命令。
- **配置迁移**　支持 JSON 导入、导出和导入前预览。macOS 首次使用时可自动复制 Flutter 版配置。
- **菜单栏与托盘**　关闭管理窗口后，后台任务继续运行。点击 Shuttle 图标可查看任务名称，选择 **打开管理页面** 返回窗口，选择 **退出 Shuttle** 会停止由 Shuttle 管理的后台任务。

macOS 12 及以上版本（Apple Silicon 和 Intel）支持两种运行方式。Windows x64 版目前可管理、导入和导出命令，暂不支持执行命令。

## 运行命令

以启动前端开发服务为例。点击 **新增命令**，将名称填为「前端开发服务」，分类填为「本地开发」。假设项目位于 `~/Projects/web`，且已配置 `npm run dev`，在命令框中输入以下内容。

```bash
cd "$HOME/Projects/web" && npm run dev
```

点击 **保存**，再点击命令左侧的 **运行**。打开右侧的 **日志** 可查看服务地址或启动错误。

- **后台运行。** macOS 默认使用 `/bin/zsh -lc` 执行命令，不接收键盘输入。同一条命令运行期间无法重复启动。可在命令列表或日志页点击 **停止**，停止后才能编辑或删除这条命令。
- **查看日志。** 日志按时间显示标准输出（`stdout`）、标准错误（`stderr`）和任务状态。向上滚动可回看历史记录，点击 **跳至最新输出** 恢复自动跟随。每条命令在本次会话中最多保留 1,000 条记录或 1 MiB 输出，达到任一上限时会移除最早的记录。可随时点击 **清空日志**。
- **在终端中运行。** 对于 SSH 登录等交互式任务，在编辑器中开启此选项。输入、输出和停止操作都在 macOS「终端」中完成，Shuttle 不跟踪该进程，也不将其列入 **正在运行**。

### 常用快捷键

| 操作 | macOS | Windows |
| --- | --- | --- |
| 新增命令 | `⌘ N` | `Ctrl + N` |
| 在列表中搜索 | `⌘ F` | `Ctrl + F` |
| 在编辑器中保存 | `⌘ Enter` | `Ctrl + Enter` |
| 清空搜索或从日志页返回列表 | `Esc` | `Esc` |

## 配置导入与迁移

点击 **导出** 可将全部命令及各自的运行选项保存为 JSON 文件。全局自启动开关和会话日志不随配置导出。文件以明文保存命令，分享前请检查是否包含密码或密钥。

**导入会替换全部现有命令，并清除原有会话日志。** 建议先导出备份。停止所有后台任务后，点击 **导入** 选择文件，在预览中检查命令内容和 **登录后运行** 设置，再点击 **全部替换**。导入时不会执行命令。

macOS 上的配置路径如下。

- Tauri 版使用 `~/Library/Application Support/com.fanfq.shuttle/config.json`。
- Flutter 版使用 `~/Library/Application Support/FlutterShuttle/config.json`。

仅当 Tauri 版配置文件不存在时，Shuttle 才会尝试复制 Flutter 版配置。原文件会保留，两个版本后续各自保存。已有的空命令列表也会保留。

## 桌面打包

在工程根目录运行 [build.sh](build.sh)。默认构建 Release，可追加 `--debug` 生成调试包。

```bash
./build.sh                # 自动识别当前系统和架构
./build.sh macos          # 当前 Mac 架构的 Shuttle.app 和 DMG
./build.sh macos-arm      # macOS Apple Silicon
./build.sh macos-intel    # macOS Intel
./build.sh windows64      # Windows x64 NSIS 安装包，支持从 macOS 交叉编译
bash build.sh windows     # Windows Git Bash 下使用当前架构，macOS 下等同 windows64
./build.sh all            # 仅限 macOS，依次构建 Apple Silicon、Intel 和 Windows x64
./build.sh macos --debug  # 当前 Mac 架构的调试包
bash build.sh --help      # 查看完整用法
```

需要 Node.js、npm 和由 rustup 管理的 Rust 工具链。macOS 需要 Xcode 命令行工具。Windows 需要 Git Bash、Visual Studio C++ 桌面开发工具、Windows SDK 和 MSVC Rust 工具链。脚本不支持 Linux 或 WSL。

脚本每次运行只执行一次 `npm ci`，再按目标依次构建前端、编译 Rust 并打包。使用 `all` 时，任一目标失败会停止后续构建，已完成的产物会保留。

版本取自 [src-tauri/tauri.conf.json](src-tauri/tauri.conf.json) 的 `version`。以 `0.1.0` 为例，各平台的归档目录如下。

| 平台 | 归档目录 | 产物 |
| --- | --- | --- |
| macOS Apple Silicon | `release/0.1.0/darwin-aarch64/` | `Shuttle.app` 和 DMG |
| macOS Intel | `release/0.1.0/darwin-x86_64/` | `Shuttle.app` 和 DMG |
| Windows x64 | `release/0.1.0/windows-x86_64/` | `*-setup.exe` |

调试包目录名以 `-debug` 结尾。重复打包同一版本和架构时，旧产物移入同级的 `<目录名>.previous.*/artifacts/`。`dist/` 仅存放 Vite 前端构建结果。

### 在 macOS 上交叉打包 Windows

首次使用 `windows64` 或 `all` 前，先安装交叉编译工具。

```bash
brew install llvm lld nsis
cargo install --locked cargo-xwin
```

脚本会尝试从 Homebrew 查找 LLVM，并通过 `rustup target add` 安装缺少的 Rust 目标。首次交叉编译需要联网下载 Windows SDK，默认缓存到 `src-tauri/target/xwin/`，也可通过 `XWIN_CACHE_DIR` 指定缓存目录。

## GitHub Actions 打包与发布

[Build desktop installers](.github/workflows/build.yml) 使用 Node.js 24 和 Rust stable，复用仓库根目录的 [build.sh](build.sh)。工作流和脚本需要一起提交。打包前会校验版本、运行元数据测试、检查脚本语法并执行 Playwright 测试。

### 手动打包

工作流推送到默认分支后，打开 **Actions → Build desktop installers → Run workflow**，选择分支并运行。在本次运行的 **Artifacts** 中下载对应平台的 ZIP，解压后可得到 macOS 的 DMG 或 Windows x64 的 NSIS 安装包。产物保留 30 天。手动运行会跳过 **Create draft release**，普通分支推送不会触发打包。

### 标签发布

1. 确认 [src-tauri/tauri.conf.json](src-tauri/tauri.conf.json) 中的 `version`。例如版本为 `0.1.0` 时，在待发布的提交上创建并推送对应的标签。

   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```

2. 标签必须严格匹配 `v<version>`，版本不匹配会在打包前失败。三个目标独立构建，某个目标失败时其他目标可以继续上传产物，但不会创建发布草稿。
3. 三个安装包全部就绪后，工作流创建或复用 **Shuttle v0.1.0** 草稿并上传附件。带有 `-beta.1` 等预发布后缀的版本会标记为预发布。
4. 等工作流全部完成后，到 **Releases** 检查附件、填写更新说明并手动发布。重跑时只替换草稿的同名附件，检测到已发布的版本或同一标签存在多个草稿时会停止。

工作流使用 GitHub 自动提供的 `GITHUB_TOKEN`，仅草稿任务申请 `contents: write`。当前没有配置开发者证书签名或 Apple 公证。发布前仍需在目标系统上验证安装与运行。

## 代码结构

- [src/App.tsx](src/App.tsx) 管理命令列表、分类筛选、搜索与快捷键。[src/native.ts](src/native.ts) 封装 Tauri 调用和运行状态、日志事件订阅。
- [src/Navigation.tsx](src/Navigation.tsx) 和 [src/CommandList.tsx](src/CommandList.tsx) 负责侧栏与命令列表。[src/Dialogs.tsx](src/Dialogs.tsx) 负责编辑、删除确认和导入预览。[src/LogView.tsx](src/LogView.tsx) 展示实时日志。
- [src-tauri/src/lib.rs](src-tauri/src/lib.rs) 注册桌面命令并处理启动和退出。[catalog.rs](src-tauri/src/catalog.rs) 管理配置迁移和运行中命令的修改限制，[storage.rs](src-tauri/src/storage.rs) 负责 JSON 校验、读写和文件选择。
- [runner.rs](src-tauri/src/runner.rs) 和 [runner/](src-tauri/src/runner) 负责命令执行、进程停止和日志采集。[desktop.rs](src-tauri/src/desktop.rs) 管理托盘、窗口显隐及系统登录项。

## UI 样式

界面采用左侧导航和右侧命令列表或日志页的双栏布局。[src/App.css](src/App.css) 使用 CSS 变量定义配色、字体和间距，跟随系统切换浅色与深色外观。[src/strings.ts](src/strings.ts) 提供中英文文案。

窗口宽度不超过 940px 时缩小搜索框与列间距，高度不超过 610px 时压缩工具栏、列表行和弹窗间距。系统开启减少动态效果时，界面会关闭动画与过渡。

## 验证

安装依赖后，在工程根目录运行以下检查。

```bash
bash -n build.sh
node --test .github/scripts/build-metadata.test.mjs
npm test
npm run build
cd src-tauri
cargo test --lib --locked
cargo check --locked
```

[Playwright 测试](tests/shuttle.spec.ts) 默认使用本机 Chrome，通过模拟桌面接口验证命令管理、筛选、日志和导入确认。Rust 测试覆盖配置迁移与读写，Unix 环境下还会启动本地子进程，验证实时输出和停止操作。菜单栏交互、系统终端授权及登录后自动运行需要在 macOS 实机上单独验证。
