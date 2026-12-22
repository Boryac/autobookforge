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

## local_rust.py

专用 Rust 构建根的只读磁盘预检与可选强制 Cargo check 入口，仅使用 Python 标准库。

```powershell
# 默认手动模式：只做只读预检，绝不运行 Cargo
python tools/local_rust.py

# 显式启用：默认根预检通过后，只检查无界面 CLI 及其依赖
python tools/local_rust.py --check-cli

# 或检查现有根 workspace；两个检查选项互斥
python tools/local_rust.py --check

# 合成路径预检（只读；任一种检查模式均会拒绝非默认根）
python tools/local_rust.py --root C:\some\synthetic\root

# 运行被 mock 的单元测试（不会调用真实 Cargo）
python -m unittest tools/test_local_rust.py
```

### 根与布局

- 默认且两种检查模式唯一允许的根：`D:\AutoBookForge-Dot-Validation`。
- 要求该根已存在且为普通目录、路径中无链接/重解析点；`<root>/dot-scope.txt` 必须精确为
  `Boryac/autobookforge:dot/prd-v2-next`（允许 UTF-8 BOM 与单个末尾 LF/CRLF）。
- 要求 `<root>/native` 与 `<root>/tmp` 已存在且为普通目录；根下其他文件（如 `validation.log`、`logs\`）忽略。
- `--root` 在默认手动模式下仍保持只读，可用于任意合成路径；但两种检查模式遇到任何非默认根（含大小写/相对路径解析后不等）直接以退出码 2 拒绝，不调用 Cargo。
- 启动器自身不创建或删除文件。两种检查模式仅为准入后的 Cargo 子进程重定向构建输出目录（`CARGO_TARGET_DIR` 等）和 `TEMP` / `TMP`；这不是文件系统沙箱，继承的 `CARGO_HOME` 不会被改动或清除。

### 阈值（fail-closed，按磁盘口径）

- 卷空闲空间 `< 8 GiB` 拒绝（`low_free_space`）。
- `native` + `tmp` 逻辑字节合计 `>= 4 GiB` 拒绝（`combined_budget`）。
- 扫描条目数 `> 100000` 拒绝（`entry_limit`）。
- 链接/重解析点、缺失目录、坏/缺失 scope 标记一律拒绝。
- 全部阈值为硬门槛：达到阈值即 `admitted=false`、退出码 2，绝不启动 Cargo，也没有联网回退。

### 精确命令与环境

两种互斥检查模式仅在默认根预检通过后调用一次，固定参数列表、`shell=False`、显式仓库 `Cargo.toml` 与工作目录：

```text
cwd: <repo>
--check-cli: cargo check --offline --locked -p abf-cli --bin abf --manifest-path <repo>/Cargo.toml
--check:     cargo check --offline --locked --workspace --manifest-path <repo>/Cargo.toml
```

- 不透传任何 Cargo 参数；两种选项互斥，拒绝未识别或缩写的参数。
- `--check-cli` 只检查 `abf-cli` 的 `abf` 二进制及其编译依赖，不检查整个 workspace、不跑测试、不引入独立 Tauri workspace。两种模式均不做最终链接、不会产生经过验证的新 EXE。
- `--workspace` 依据现有 manifest 文档化排除桌面端：根 `Cargo.toml` 的 `members` 不含桌面包且
  `exclude = ["studio/src-tauri"]`，`studio/src-tauri/Cargo.toml` 自带独立 `[workspace]`。
  `crates/abf-cli/Cargo.toml` 的包名为 `abf-cli`，二进制目标为 `abf`。
- 显式环境覆盖（在继承的环境中覆盖，其余变量保留）：
  - `CARGO_BUILD_JOBS=1`（单 job）
  - `CARGO_INCREMENTAL=0`（关闭增量）
  - `CARGO_PROFILE_DEV_DEBUG=0`（dev 零调试信息）
  - `CARGO_TARGET_DIR=<root>\native`、`CARGO_BUILD_TARGET_DIR=<root>\native`、`CARGO_BUILD_BUILD_DIR=<root>\native`
    （固定 D 盘 target，并压掉外部备选目录变量）
  - `TEMP=<root>\tmp`、`TMP=<root>\tmp`
- **不设置也不改动 `CARGO_HOME`**：子进程原样继承宿主环境中的 `CARGO_HOME`（或保持未设置）。因此不能保证 C 盘零写入。
- `--offline --locked` 保证无网络、不更新 lockfile；失败时直接返回子进程状态，无静默联网回退。

### 退出码与后检

- 默认只读预检的标准输出是单个 JSON 对象；两种检查模式都会透传 Cargo 输出，最后才打印 JSON 报告。自动化请优先解析只读预检的标准输出，或提取检查输出末尾的完整 JSON 对象。

- 检查模式指定非默认根、D 盘预检拒绝或未能启动 Cargo：退出码 `2`，`check.ran=false`。
- Cargo 子进程返回非零时原样透传；若子进程返回 `0` 且后检通过，则退出 `0`，后检超限或无法核实则退出 `3`。实际进程退出码与顶层 `exit_code` 一致；子进程原始退出码始终保留在 `check.exit_code`。
- 子进程结束后只读复查一次 D 盘验证根，将结论和拒绝原因记入 `check.post_check`，不删除文件，也不在运行中强制限制资源。
- **磁盘 vs RAM**：8 GiB / 4 GiB / 100000 条目等阈值是磁盘空闲空间、逻辑字节与目录扫描范围的准入/后检指标，
  **不是**内存限制或运行时资源上限；报告始终保持 `runtime_ram_cap: false`，不宣称任何 RAM 或运行时长上限。
- 测试全部使用 mock 的 `subprocess.run` 与模拟磁盘用量，不会调用真实 Cargo 或联网。
