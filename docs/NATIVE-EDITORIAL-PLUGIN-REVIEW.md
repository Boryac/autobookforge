# 本地插件与技能：作者限定的只读提案核对

`abf_plugins::EditorialGate` 只审查操作提案，不加载插件入口、执行技能或分发系统权限。旧的插件权限模型和路径检查不构成操作系统级隔离，不能视为这个入口已经接入真实沙箱。

1. 可信调用方独立保存作者确认的 `autobookforge.plugin-editorial-scope.v1` JSON：`scope_id`、`plugin_id`、`source_blake3`、`package_blake3` 及 `regions`。每个区域用小写 ASCII `id` 和 `byte_start`、`byte_end` 表示，最多 16 个，不允许重叠。作者确认的作用域不能由待审插件提供。摘要只匹配确切字节，不认证身份。
2. `EditorialGate::from_author_scope` 核对原始 UTF-8 书稿和本地插件原始字节。保留 BOM、CRLF 等原始偏移，不正则搜索或自动选段。
3. `review` 再次核对当前的完整快照。提案只允许 `inspect_source_range` 和精确的 `scope_id`、`plugin_id`、`region_id`、`byte_start`、`byte_end`。范围须在一个已授权区域内、处于 UTF-8 字符边界并不超过 16 KiB。跨区、过期或不明提案默认拒绝。

审核只返回可复核的范围或固定拒绝原因，不返回书稿文字、路径、环境变量或图片内容。文件读写、联网、派生进程、执行技能和读取环境变量都不是可批准的操作。正面结果只表示提案符合作者声明，不执行操作、不持久化日志、不提供真实隔离保证。
