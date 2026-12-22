# 在 Studio 核对作者限定的出版结构建议

打开 Studio 的「Skills Playground · 核对本地出版结构建议」，选择实际原始 TXT、原有作者策略 JSON 与已有候选建议 JSON。Studio 重算原始字节 SHA-256，核对策略限定的六种 Python 技能、候选 ID、样式和清单引用。建议只能是策略允许的确切 ID 或 keep-baseline，不能夹带新文字、路径、工具调用或其他字段。

选中某个候选时，界面只显示该候选。再选与策略同名的原始清单，使 Studio 核对其文件摘要。接着可以复制 [Python 的本地验证命令](VET-AUTHOR-STRUCTURE-SKILLS.md)。将文件放在项目根目录，清单放在策略同一目录，然后手动运行。对于 keep-baseline，Python 只写回执，不会执行版式预检。

Studio 只做本地选择、摘要和语法核对，未进行真实出版管线校验。CLI 再确认原生清单、已安装声明及实际语义位置，将结果写入新回执；不产生 EPUB，也不修改原文。没有调用 LLM，六条 Python 路线不等同于 Rust 内置技能或出版批准。
