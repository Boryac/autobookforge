# 批量出包：离线 CI 示例

- `books.yml.example` 是原有 GitHub Actions 示例，按其注释选择是否采用；此处未安装或更改它。
- `books.gitlab-ci.yml.example` 是手动启动的 GitLab 示例。明确采用时才复制为仓库根目录中的 `.gitlab-ci.yml`；不会自动监听或发布。安排标记为 `abf-offline` 的可信、专用 Linux 运行器，预装 Cargo、Rust 以及 Python 3.9+，并提前备好锁定的 Cargo 依赖和本机构建工具。需要 PDF 时也要预装项目所需的 PDF 工具和字体。作业不拉取依赖，不读取凭证。
- 约定各工程位于 `books/<项目>/Bookfile.toml`，其章节和素材来自工程内的普通文件。CI 只在可信的、没有其他进程同时编辑的工作区运行；不是用于不受信任书稿/配置的隔离环境。

## 本地执行

在项目根目录：

```sh
cargo build --offline --locked -p abf-cli
cargo test --offline --locked --workspace
python3 -B -m unittest discover -s tools/ci -p test_books_ci.py
python3 -B tools/ci/books_ci.py --abf target/debug/abf --books books --stage .abf-ci-validation
```

Windows 用 `target/debug/abf.exe`。为每轮检查选择一个新的根级暂存目录。需要实际出包时才加 `--build`（GitLab 手动运行时设置 `ABF_BUILD_BOOKS=1`），也会先执行 `abf batch … --dry-run --json`；预检失败则不出包。预检是工程配置与可构建性检查，不代表内容质检、真机兼容性或渠道验收。

## 报告和产物

- 失败返回退出码 `2`，保留同轮 `report.json` 中的阶段、逐项目状态及 `retry_bookfiles`（相对路径）。报告不收集 CLI 原始日志、Bookfile 内容或书稿。需要具体解析错误时，在授权的本地终端用 CLI 检查对应路径。重试路径用于人工选择，不作为 shell 命令执行。
- 本轮全部成功后才收集 CLI 报告中、位于对应工程 `output/` 下且经基本签名检查的 EPUB/PDF。不会纳入封面源图、项目历史、缓存、旧包、符号链接或临时半成品。GitLab 产物仅留在 CI 作业中，不会上传到发行渠道。

## 可选：Windows 本地正文质检

在仓库根目录使用已经构建好的 `abf.exe`，并为每次运行指定新的报告目录：

```powershell
python -B tools/ci/books_ci.py --abf target/debug/abf.exe --books books --stage .abf-ci-content-check --content-gate
```

这会实际调用原生 `abf batch --content-gate --dry-run`，不构建或发布，不改稿件，也不与 `--build` 同用。报告只保留相对位置、可定位的受支持项目 ID，以及正文诊断类型与计数，没有原始书稿、错误原文或绝对路径。正文错误会阻断；警告和提示不阻断。只有确切匹配的失败项目才进入 `retry_projects`，可在修订后由操作者显式复检。已有的编译配置检查和 GitHub/GitLab 示例不改变。

## 只构建已复核的那一版（Windows，本地 EPUB）

在仓库根目录运行。下面以 `books\alpha\Bookfile.toml` 为例。这个流程读取硬盘上已保存的 Bookfile、稿件和可选 BibTeX，不包含 Studio 中未保存的编辑。

1. 查看已保存项目的正文检查、目标格式和离线渠道要求。只在 `ready_for_export_review` 为 `true` 时继续，并记下 `inputs_blake3`。加 `--fix` 可以模拟低风险修复并复检，但不会保存修复。

   ```powershell
   $abf = '.\target\debug\abf.exe'
   & $abf preflight --bookfile 'books\alpha\Bookfile.toml'
   ```

2. 把 `$inputs` 替换成刚才的摘要（64 个小写十六进制字符），核对批量命令将处理哪份输入。这一步不会构建，也不会生成产物或收据。

   ```powershell
   $inputs = '<复制 inputs_blake3 的值>'
   & $abf batch books --content-gate --only-project alpha --dry-run --expect-inputs-blake3 $inputs --json
   ```

3. 只有 `jobs[0].outcome` 为 `ready`、`input_review_status` 为 `match` 时，才按需去掉 `--dry-run`。构建会重新核对当前输入，并把本地 EPUB 写到新的独立尝试目录，不覆盖旧产物。

   ```powershell
   & $abf batch books --content-gate --only-project alpha --expect-inputs-blake3 $inputs --json
   ```

- `mismatch`：输入变了，先重新预检。
- `review_blockers`：摘要匹配，但正文或离线渠道检查仍有阻断。
- `unavailable`：未能完成检查，先核对本地根目录和项目配置。无效参数也可能直接报错，不生成 JSON。

`--only-project` 只接受一个本地根目录下的精确直属项目 ID。如果传入的就是项目目录，用 `--only-project '.'`，不要把路径填成 ID。

`inputs_blake3` 是输入检查摘要，由 `--expect-inputs-blake3` 接收。构建后的 `attempt_receipt.receipt_blake3` 是另一种摘要，只用于 `--inspect-run` 或 `--recover-run` 的 `--receipt-blake3`。Bookfile 预检可以报告 PDF 配置，但此摘要绑定的批构建目前只支持完整 EPUB。此流程不上传，也不代表平台验收或批准发布。
