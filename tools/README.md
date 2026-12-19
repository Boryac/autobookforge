# tools

## patch.py

幂等补丁执行器：读全文 -> 精确替换 -> 写回，逐项报告 `applied` / `already` / `NOTFOUND`。

```bash
python tools/patch.py patches.json
```

`patches.json` 格式：

```json
[{"name": "说明", "file": "相对项目根的路径", "old": "原文", "new": "新文"}]
```

用途：在批量修改时逐项确认落盘结果，避免「工具返回成功但磁盘没变」的静默失败。

## uiaudit.mjs

多视口界面审查。走 CDP 直连 headless Chrome，**测量真实几何**（`getBoundingClientRect` /
`scrollHeight`），而不是只看截图判断。

```bash
node tools/uiaudit.mjs http://127.0.0.1:8000/ ./out
```

检查项：

- 每张磁贴是否被裁切（`scrollHeight - clientHeight`，且 `overflow` 非 visible）
- 页面横向溢出元素
- 16 个关键控件是否可达（相对滚动容器）
- 输出 `out/_uiaudit.txt` 与各视口整页截图

默认视口：1600x1000 / 1366x768 / 1280x800。

## uicheck.mjs

单视口精细检查，额外输出右栏 2 倍放大截图，便于看细节。

```bash
node tools/uicheck.mjs http://127.0.0.1:8000/ ./out 1600 1000
```

输出：`_uicheck.json`（完整几何）、`_uicheck-full.png`、`_uicheck-side.png`、
`_uicheck-side-bottom.png`（滚到底部，用于验证粘性定位）。

两个脚本均零依赖（Node 内置 `WebSocket` + `fetch`），无需 puppeteer。
Windows 下若 Chrome 不在默认路径，用 `CHROME=<path>` 覆盖。

## package-studio.ps1

构建并打包桌面端（Tauri v2，Windows x64）：`npm run build` → 触碰 `src/main.rs`（cargo 不追踪
`studio/dist`，前端资源由过程宏在编译期嵌入）→ `cargo build --release` → 收集 exe 与
`WebView2Loader.dll` → 规范化完整性标签 → 压缩为 zip。

`studio/src-tauri/Cargo.toml` 默认启用 `custom-protocol` feature（Tauri v2 用它区分发布/开发）：
启用后 `generate_context!` 才会把 `studio/dist` 嵌入 exe；否则 exe 会去加载 `devUrl`
（localhost:5183），离开 Vite 开发服务器就是白屏。

```powershell
# cargo 与 Windows 工具链需在 PATH 上；已有构建时可加 -SkipBuild 只做打包
powershell -NoProfile -ExecutionPolicy Bypass -File tools\package-studio.ps1
```

产出：`dist/AutoBookForge-Studio-<版本>-win-x64/`（`autobookforge-studio.exe`、`WebView2Loader.dll`、
`README.txt`）与同名 zip。

若构建目录带有 `Low Mandatory Level` 完整性标签（某些沙箱工具会这样标记工作区），exe 会以低完整性启动并
导致 WebView2 初始化失败（`0x800700AA`，窗口白屏数秒后退出）；脚本会把交付文件重打为 `Medium` 标签。
交付包解压到此类目录后仍需按包内 `README.txt` 重打标签。

## capture-window.ps1

启动桌面 exe，按步骤脚本对真实窗口做按键 / 点击 / 输入并逐步截图，用于端到端验证真实引擎（IPC）路径。

```powershell
# 步骤脚本为 UTF-8 文本，每行一个动作；-STA 用于剪贴板粘贴输入
powershell -STA -NoProfile -ExecutionPolicy Bypass -File tools\capture-window.ps1 `
  -ExePath studio\src-tauri\target\release\autobookforge-studio.exe `
  -OutDir target\shots\run-1 -StepsFile target\steps.txt
```

动作：`shot <名称>` 截窗口图；`keys <SendKeys>`（如 `keys 2`、`keys ^k`、`keys {ESC}`）；
`type <文本>` 经剪贴板粘贴（可输入中文）；`click <x>,<y>` 按窗口相对坐标点击（坐标取自上一轮截图）；
`dblclick <x>,<y>` 双击；`drag <x1>,<y1>,<x2>,<y2>` 按下 → 移动 → 松开（验证无边框窗口拖动区）；
`wait <毫秒>` 为前一动作指定等待时间。结束时会正常关闭应用（窗口已被关闭按钮关掉时退出码非零属预期）。
