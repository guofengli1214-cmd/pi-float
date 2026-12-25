# Pi Float

轻量级 Linux 桌面悬浮 AI 助手，直接驱动你**本机安装的 `pi` CLI**（`pi --mode rpc`），**不内置 pi、不内置 Chromium**，体积小、内存占用低。

## 核心特性

- **悬浮球 + 迷你置顶面板**：平时缩为 `56×56` 桌面悬浮球 + 系统托盘图标，点击或按快捷键展开；不挡屏，闲置时标注透明窗口完全销毁以释放内存。
- **一键切换工作目录**：在悬浮窗顶部直接选择文件夹、输入路径（支持 `~`）、置顶常用目录或切换最近目录，自动在该目录重启 Pi 会话。
- **截屏翻译 & 一步步指导**：自动截取当前屏幕发送给 Pi 翻译外文、分析界面报错；指导模式自带「已完成此步，截图继续」按钮。
- **双模式桌面标注**（`overlay.html`）：
  - **AI 穿透标注**：Pi 可调用 `pi-float ctl annotate` 在桌面绘制高亮框、箭头、步骤序号气泡与点击波纹，鼠标直接穿透操作下层窗口。
  - **交互式画板 / 框选**：矩形、箭头、画笔、荧光笔、序号 ①②③、文字、区域框选；支持 **「穿透固定在桌面」**、**「发给 Pi」** 或 **「直接翻译」**。
- **安全可控的屏幕操作**：
  - `仅观察`（observe）：禁止鼠标/键盘自动化，仅允许截图与标注。
  - `逐次确认`（confirm，默认）：每次点击/输入前在目标位置闪烁预览并在面板确认。
  - `自动操作`（auto）：实时执行并高亮闪烁，随时可点 **停止** 或按紧急停止快捷键中断。
- **终端执行 + 快捷指令 / 脚本启动器 (`Ctrl+K`)**：
  - 输入框 `!命令` 直接运行 bash（可选是否加入对话上下文）。
  - 支持本地提示词/脚本库（`~/.config/pi-float/shortcuts.json`），同时自动聚合 Pi 的扩展命令、提示词模板与 skills。
  - **Pi 可自行写入快捷指令与脚本**：让 Pi 调用 `pi-float ctl shortcut-add` 即可把常用命令/提示词注册进你的快捷面板。
- **完整支持 Pi 扩展交互**：流式输出、思考折叠、工具调用进度、Extension UI 对话框（`select` / `confirm` / `input` / `editor` / `notify`）及模型/思考等级切换。

## 安装

前往 [GitHub Releases](https://github.com/guofengli1214-cmd/pi-float/releases) 下载对应安装包：

- **Debian / Ubuntu**：`sudo dpkg -i pi-float_*.deb && sudo apt -f install`
- **Fedora / openSUSE**：`sudo rpm -i pi-float-*.rpm`
- **通用 AppImage**：`chmod +x Pi\ Float_*.AppImage && ./Pi\ Float_*.AppImage`

> 前提：本机已安装 `pi` CLI（`@earendil-works/pi-coding-agent` 或兼容版本）。Pi Float 会自动探测 `PATH`、login shell 以及 `~/.nvm` / `~/.fnm` / `~/.volta` / `~/.local/bin` / `~/.cargo/bin` / `~/.bun/bin`。

## Linux 环境依赖说明（截图 & 屏幕操作）

| 场景 | 推荐工具 | 安装命令（Ubuntu/Debian） |
| --- | --- | --- |
| X11 截图 | 内置 `x11rb` 兜底；可选 `scrot` / `maim` / `gnome-screenshot` | `sudo apt install scrot` |
| X11 鼠标/键盘操作 | `xdotool` | `sudo apt install xdotool` |
| Wayland 截图 | `grim`（或 `spectacle` / `gnome-screenshot`） | `sudo apt install grim` |
| Wayland 鼠标/键盘操作 | `ydotool` + `wtype`（或 `dotool`） | `sudo apt install ydotool wtype` |

### Wayland 全局快捷键绑定

Wayland 桌面环境会限制应用直接抓取全局快捷键，建议在系统设置（GNOME / KDE / Hyprland / Sway）中把以下 **极速 CLI 命令** 绑定到快捷键（通过 Unix Domain Socket 通信，毫秒级响应，不启动新窗口）：

```bash
pi-float ctl toggle         # 展开 / 收起悬浮窗
pi-float ctl translate      # 截屏翻译
pi-float ctl annotate-mode  # 框选截图 / 桌面画板标注
pi-float ctl guide          # 一步步指导当前页面
pi-float ctl stop           # 紧急停止 AI 与屏幕操作
```

### NVIDIA 显卡渲染提示

如果部分 Linux + NVIDIA 驱动环境下 WebKitGTK 出现透明窗口异常或闪屏，可使用：

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 pi-float
```

## 控制接口 (`pi-float ctl`)

Pi 或脚本可通过环境变量 `$PI_FLOAT_BIN` 与 `$PI_FLOAT_SOCK` 直接调用：

```bash
# 截图（返回保存路径与分辨率）
pi-float ctl screenshot

# 在桌面绘制点击穿透标注（默认 norm1000 坐标 0..1000）
pi-float ctl annotate --json '[{"kind":"step","x":240,"y":180,"step_num":1,"text":"点击设置","color":"#e89b3c"}]'
pi-float ctl annotate-clear

# 请求屏幕操作（受安全模式控制）
pi-float ctl input click --x 500 --y 500 --button left --reason "打开菜单"
pi-float ctl input type --text "hello" --reason "输入关键词"
pi-float ctl input key --keys "ctrl+l" --reason "聚焦地址栏"

# 注册 / 查询快捷指令
pi-float ctl shortcut-add --name "端口速查" --kind shell --content "ss -tlnp" --category "运维" --created-by ai
pi-float ctl shortcut-list
```

## 从源码构建

```bash
# Ubuntu / Debian 依赖
sudo apt-get update && sudo apt-get install -y \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev patchelf libgtk-3-dev

npm ci
npm run typecheck
npm run build
cd src-tauri && cargo test
cd .. && npx tauri build
```

## Architecture (English Summary)

- **Stack**: Tauri v2 (Rust + WebKitGTK) + zero-framework Vanilla TypeScript & CSS (`dist/` < 100 KB).
- **Local Pi RPC**: Spawns the user's installed `pi --mode rpc` with strict LF (`0x0A`) JSONL framing, automatic login-shell/nvm/fnm/volta discovery, and graceful `--append-system-prompt` fallback.
- **Memory Discipline**: Single `main` WebView resizing between orb and panel; fullscreen `overlay` WebView is created lazily and closed completely when idle.
- **Safety**: Three modes (`observe` / `confirm` / `auto`) enforced inside the Rust IPC server before any `xdotool`/`ydotool`/`wtype`/`dotool` call executes.

## License

MIT
