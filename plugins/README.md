# WASM / Rhai 插件市场

`abf-plugins` 提供**声明式**的插件分发与治理：包格式、沙箱权限声明、市场索引与许可自动嵌入。
执行期字节码沙箱（加载 `.wasm` / 执行 `.rhai`）留待后续 milestone，本阶段聚焦可校验 / 可分发 / 可审计。

> **当前状态：权限策略层，非可执行插件。** 本 crate 当前是**权限策略层**——`SandboxPolicy` 裁定 + `Sandbox::authorize(Operation)` 逐操作鉴权；插件只做静态校验（清单 / 包结构 / 校验和 / 许可 / 权限），**无 `wasmtime` / `rhai` 运行时依赖**。WASM / Rhai 执行引擎为后续阶段，**当前尚不可执行插件**。

## 插件包格式（ZIP，固定自描述）

| 路径 | 说明 |
| --- | --- |
| `plugin.toml` | 清单：id / version / kind(wasm\|rhai) / entry / permissions / license（权限与许可唯一真源） |
| `<entry>` | 入口：`.wasm` 或 `.rhai` |
| `LICENSE` | 许可全文（**强制自动嵌入**，缺失即非法包） |

```toml
schema_version = 1
api_version = "1.0"
id = "com.example.artpack"
name = "Art Pack"
version = "1.2.0"
kind = "wasm"
entry = "plugin.wasm"

[license]
spdx = "MIT"
name = "MIT License"
url = "https://opensource.org/licenses/MIT"

[permissions]
max_memory_mb = 32
max_cpu_ms = 800
```

## 沙箱 / 权限

`SandboxPolicy::marketplace()` 默认**拒绝网络 / 子进程 / 环境变量**，内存 64MB、CPU 1s，
读写路径限定在 `output|assets|tmp`；`Sandbox::authorize(Operation)` 逐操作鉴权。任何越权申请
在打包与安装阶段即被拒绝。

## 许可

SPDX 分类复用 `abf-assets::sources::License`（与 M2 资产红线同一判据）；`PluginLicensePolicy`
执行 NC / 专有黑名单；分发时 `ThirdPartyNotices` 自动汇总可归档 `NOTICE`。

## 分发与安装

`PluginIndex`（`index.json`）登记 blake3 校验和与下载地址；安装经**三重闸门**：
校验和一致 → 包结构合法 → 许可 + 沙箱合规。

```bash
abf plugin market                         # 打印种子市场索引
abf plugin list                           # 列出索引插件
abf plugin inspect path/to/x.abfp         # 审计报告（JSON）
abf plugin verify  path/to/x.abfp         # 校验闸门
abf plugin install com.autobookforge.artpack
```
