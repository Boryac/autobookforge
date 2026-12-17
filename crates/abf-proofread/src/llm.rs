//! L4 云端 LLM 分级路由：轻量初筛 → 旗舰深度的双模型路由、滑动窗口切片、动态术语表、
//! 强制 JSON Patch 输出。真实网络访问由 [`LlmProvider`] 实现方负责；本层只定义协议与
//! 路由策略，并对所有产出强制结构化。
//!
//! 幻觉防火墙（[`crate::firewall`]）由引擎在采纳前统一执行，本层不写回原文。

use abf_ir::Span;
use serde_json::Value;

/// 模型档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmTier {
    /// 轻量初筛模型（快、便宜）。
    Light,
    /// 旗舰深度模型（慢、贵）。
    Flagship,
}

/// LLM 给出的一条结构化补丁建议（绝对字节坐标）。
#[derive(Debug, Clone, PartialEq)]
pub struct LlmSuggestion {
    pub span: Span,
    pub proposed: String,
    pub confidence: f32,
    pub reason: String,
}

/// 一次切片的审校请求。
#[derive(Debug, Clone)]
pub struct LlmRequest {
    /// 文档标识。
    pub doc_id: String,
    /// 动态术语表（原文写法 → 规范写法）。
    pub glossary: Vec<(String, String)>,
    /// 该切片在全文中起始的字节偏移。
    pub base_offset: usize,
    /// 切片文本。
    pub text: String,
}

/// LLM 错误。
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("模型不可用: {0}")]
    Unavailable(String),
    #[error("协议/JSON 解析失败: {0}")]
    Protocol(String),
}

/// 云端 LLM 提供方抽象（由调用方注入具体实现）。
pub trait LlmProvider {
    fn model_id(&self) -> &str;
    fn tier(&self) -> LlmTier;
    /// 必须返回结构化补丁；实现方应要求模型输出 JSON Patch 并解析为 [`LlmSuggestion`]。
    fn suggest(&self, req: &LlmRequest) -> Result<Vec<LlmSuggestion>, LlmError>;
}

/// 双模型分级路由器。
pub struct LlmRouter {
    light: Option<Box<dyn LlmProvider>>,
    flagship: Option<Box<dyn LlmProvider>>,
    /// 轻量模型置信度低于该阈值时升级到旗舰模型。
    escalate_below: f32,
}

impl LlmRouter {
    pub fn new(
        light: Option<Box<dyn LlmProvider>>,
        flagship: Option<Box<dyn LlmProvider>>,
        escalate_below: f32,
    ) -> Self {
        Self {
            light,
            flagship,
            escalate_below,
        }
    }

    /// 是否未配置任何模型。
    pub fn is_empty(&self) -> bool {
        self.light.is_none() && self.flagship.is_none()
    }

    /// 分级路由：先轻量初筛，结果为空或存在低置信项则升级旗舰；旗舰不可用时回退轻量。
    pub fn route(&self, req: &LlmRequest) -> Vec<LlmSuggestion> {
        if let Some(light) = &self.light {
            match light.suggest(req) {
                Ok(s) => {
                    let needs_escalation =
                        s.is_empty() || s.iter().any(|x| x.confidence < self.escalate_below);
                    if !needs_escalation {
                        return s;
                    }
                    if let Some(flagship) = &self.flagship {
                        if let Ok(deep) = flagship.suggest(req) {
                            if !deep.is_empty() {
                                return deep;
                            }
                        }
                    }
                    return s;
                }
                Err(_) => {
                    // 轻量不可用 → 回退旗舰。
                }
            }
        }
        if let Some(flagship) = &self.flagship {
            if let Ok(deep) = flagship.suggest(req) {
                return deep;
            }
        }
        Vec::new()
    }
}

/// 把长文本切成带重叠的字符窗口，返回每个窗口的字节 `[start, end)`。
pub fn sliding_windows(text: &str, max_chars: usize, overlap_chars: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if text.is_empty() || max_chars == 0 {
        return out;
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();
    let overlap = overlap_chars.min(max_chars.saturating_sub(1));
    let mut start = 0usize;
    loop {
        let end = (start + max_chars).min(n);
        let bstart = chars[start].0;
        let bend = if end < n { chars[end].0 } else { text.len() };
        out.push((bstart, bend));
        if end >= n {
            break;
        }
        let next = end.saturating_sub(overlap);
        if next <= start {
            start = end;
        } else {
            start = next;
        }
    }
    out
}

/// 构建动态术语表（此处为恒等映射占位；可扩展为别名 → 规范名）。
pub fn build_glossary(terms: &[String]) -> Vec<(String, String)> {
    terms.iter().map(|t| (t.clone(), t.clone())).collect()
}

/// 强制解析 LLM 的 JSON Patch 输出。
///
/// 期望格式：`{"patches":[{"start":<usize>,"end":<usize>,"replacement":"...","confidence":0.9,"reason":"..."}]}`
/// 或直接为补丁数组。`base_offset` 把切片内相对偏移换算为全文绝对偏移。
pub fn parse_patch_json(base_offset: usize, json: &str) -> Result<Vec<LlmSuggestion>, LlmError> {
    let value: Value =
        serde_json::from_str(json).map_err(|e| LlmError::Protocol(format!("非法 JSON: {e}")))?;
    let arr = match &value {
        Value::Array(a) => a.clone(),
        Value::Object(o) => o
            .get("patches")
            .and_then(|p| p.as_array())
            .cloned()
            .ok_or_else(|| LlmError::Protocol("缺少 patches 字段".into()))?,
        _ => return Err(LlmError::Protocol("顶层必须是对象或数组".into())),
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let obj = item
            .as_object()
            .ok_or_else(|| LlmError::Protocol("补丁项必须是对象".into()))?;
        let start = obj
            .get("start")
            .and_then(Value::as_u64)
            .ok_or_else(|| LlmError::Protocol("缺少 start".into()))? as usize;
        let end = obj
            .get("end")
            .and_then(Value::as_u64)
            .ok_or_else(|| LlmError::Protocol("缺少 end".into()))? as usize;
        if end < start {
            return Err(LlmError::Protocol("end < start".into()));
        }
        let replacement = obj
            .get("replacement")
            .and_then(Value::as_str)
            .ok_or_else(|| LlmError::Protocol("缺少 replacement".into()))?
            .to_string();
        let confidence = obj.get("confidence").and_then(Value::as_f64).unwrap_or(0.5) as f32;
        let reason = obj
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("LLM 建议")
            .to_string();
        out.push(LlmSuggestion {
            span: Span::new(base_offset + start, base_offset + end),
            proposed: replacement,
            confidence,
            reason,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_cover_text() {
        let text: String = (0..10).map(|i| char::from(b'a' + i as u8)).collect();
        let ws = sliding_windows(&text, 4, 1);
        assert_eq!(ws[0], (0, 4));
        assert_eq!(ws.last().unwrap().1, text.len());
        // 相邻窗口应有重叠（无缝隙覆盖）。
        for pair in ws.windows(2) {
            assert!(pair[0].1 >= pair[1].0, "窗口间出现缝隙");
        }
    }

    #[test]
    fn parse_patch_maps_offsets() {
        let json = r#"{"patches":[{"start":0,"end":2,"replacement":"更正","confidence":0.9,"reason":"x"}]}"#;
        let p = parse_patch_json(100, json).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].span, Span::new(100, 102));
    }

    #[test]
    fn parse_patch_rejects_bad_json() {
        assert!(parse_patch_json(0, "not json").is_err());
    }
}
