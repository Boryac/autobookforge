//! 最小权限模型与宿主沙箱策略。
//!
//! 插件在清单里**声明**它需要的权限；宿主用 [`SandboxPolicy`] 做上限裁定，只有完全落在
//! 策略内的申请才被授予。运行期再由 [`Sandbox`] 逐个 [`Operation`] 鉴权，默认拒绝网络 /
//! 子进程 / 环境变量等高风险能力。本模块是确定性的能力闸门，不加载任何字节码。

use serde::{Deserialize, Serialize};

/// 插件申请的权限（默认零权限）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Permissions {
    /// 允许读取的路径前缀。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filesystem_read: Vec<String>,
    /// 允许写入的路径前缀。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filesystem_write: Vec<String>,
    /// 允许访问的网络主机（域名 / IP）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub network: Vec<String>,
    /// 是否允许派生子进程。
    #[serde(default)]
    pub run_process: bool,
    /// 是否允许读取环境变量。
    #[serde(default)]
    pub read_env: bool,
    /// 内存上限（MB）。
    #[serde(default)]
    pub max_memory_mb: u32,
    /// CPU 时间上限（毫秒）。
    #[serde(default)]
    pub max_cpu_ms: u64,
}

impl Permissions {
    /// 是否为零权限（无任何申请）。
    pub fn is_empty(&self) -> bool {
        self.filesystem_read.is_empty()
            && self.filesystem_write.is_empty()
            && self.network.is_empty()
            && !self.run_process
            && !self.read_env
            && self.max_memory_mb == 0
            && self.max_cpu_ms == 0
    }

    /// 摘要文本（供市场展示 / 审计）。
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.filesystem_read.is_empty() {
            parts.push(format!("读:{}", self.filesystem_read.join(",")));
        }
        if !self.filesystem_write.is_empty() {
            parts.push(format!("写:{}", self.filesystem_write.join(",")));
        }
        if !self.network.is_empty() {
            parts.push(format!("网络:{}", self.network.join(",")));
        }
        if self.run_process {
            parts.push("子进程".into());
        }
        if self.read_env {
            parts.push("环境变量".into());
        }
        if self.max_memory_mb > 0 {
            parts.push(format!("内存≤{}MB", self.max_memory_mb));
        }
        if self.max_cpu_ms > 0 {
            parts.push(format!("CPU≤{}ms", self.max_cpu_ms));
        }
        if parts.is_empty() {
            "无".into()
        } else {
            parts.join("; ")
        }
    }
}

/// 宿主沙箱上限策略。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxPolicy {
    /// 是否允许网络访问。
    pub allow_network: bool,
    /// 是否允许派生子进程。
    pub allow_process: bool,
    /// 是否允许读取环境变量。
    pub allow_env: bool,
    /// 允许访问的路径根（读写均须落在其下）。
    pub allowed_path_roots: Vec<String>,
    /// 内存硬上限（MB）。
    pub max_memory_mb: u32,
    /// CPU 时间硬上限（毫秒）。
    pub max_cpu_ms: u64,
}

impl Default for SandboxPolicy {
    fn default() -> Self {
        Self::marketplace()
    }
}

impl SandboxPolicy {
    /// 市场默认策略：拒绝网络 / 子进程 / 环境变量，内存 64MB、CPU 1s。
    pub fn marketplace() -> Self {
        Self {
            allow_network: false,
            allow_process: false,
            allow_env: false,
            allowed_path_roots: vec!["output".into(), "assets".into(), "tmp".into()],
            max_memory_mb: 64,
            max_cpu_ms: 1_000,
        }
    }

    /// 宽松策略（仅用于内部可信插件）。
    pub fn permissive() -> Self {
        Self {
            allow_network: true,
            allow_process: true,
            allow_env: true,
            allowed_path_roots: vec![".".into()],
            max_memory_mb: 512,
            max_cpu_ms: 10_000,
        }
    }

    /// 判定插件申请是否完全落在策略内；返回授予的权限或全部拒绝原因。
    pub fn check(&self, req: &Permissions) -> Result<Permissions, Vec<String>> {
        let mut denied = Vec::new();
        if !req.network.is_empty() && !self.allow_network {
            denied.push(format!("网络访问被策略拒绝: {}", req.network.join(",")));
        }
        if req.run_process && !self.allow_process {
            denied.push("子进程被策略拒绝".into());
        }
        if req.read_env && !self.allow_env {
            denied.push("读取环境变量被策略拒绝".into());
        }
        for p in req.filesystem_read.iter().chain(req.filesystem_write.iter()) {
            if !self.path_allowed(p) {
                denied.push(format!("路径越界: {p}"));
            }
        }
        if req.max_memory_mb > self.max_memory_mb {
            denied.push(format!(
                "内存申请 {}MB 超过上限 {}MB",
                req.max_memory_mb, self.max_memory_mb
            ));
        }
        if req.max_cpu_ms > self.max_cpu_ms {
            denied.push(format!(
                "CPU 申请 {}ms 超过上限 {}ms",
                req.max_cpu_ms, self.max_cpu_ms
            ));
        }
        if denied.is_empty() {
            Ok(req.clone())
        } else {
            Err(denied)
        }
    }

    fn path_allowed(&self, path: &str) -> bool {
        if self.allowed_path_roots.iter().any(|r| r == ".") {
            return true;
        }
        self.allowed_path_roots
            .iter()
            .any(|root| path == root || path.starts_with(&format!("{root}/")))
    }
}

/// 沙箱鉴权结论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxReport {
    /// 是否完全满足策略。
    pub ok: bool,
    /// 授予的权限。
    pub granted: Permissions,
    /// 被拒绝的能力说明。
    pub denied: Vec<String>,
}

/// 运行期鉴权操作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    /// 读取路径。
    ReadPath(String),
    /// 写入路径。
    WritePath(String),
    /// 访问网络主机。
    Net(String),
    /// 派生进程。
    Spawn,
    /// 读取环境变量。
    Env(String),
    /// 申请内存（MB）。
    AllocMb(u32),
    /// 消耗 CPU（毫秒）。
    CpuMs(u64),
}

/// 运行期沙箱：持有已授予权限，对每个操作逐一鉴权。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sandbox {
    granted: Permissions,
}

impl Sandbox {
    /// 由已授予权限构造。
    pub fn new(granted: Permissions) -> Self {
        Self { granted }
    }

    /// 按策略裁定并构造（拒绝即失败）。
    pub fn from_policy(policy: &SandboxPolicy, req: &Permissions) -> Result<Self, Vec<String>> {
        policy.check(req).map(Self::new)
    }

    /// 已授予权限。
    pub fn granted(&self) -> &Permissions {
        &self.granted
    }

    /// 鉴权单次操作。
    pub fn authorize(&self, op: &Operation) -> Result<(), String> {
        match op {
            Operation::ReadPath(p) => self.check_path(p, &self.granted.filesystem_read, "读"),
            Operation::WritePath(p) => self.check_path(p, &self.granted.filesystem_write, "写"),
            Operation::Net(host) => {
                if self.granted.network.iter().any(|h| h == host) {
                    Ok(())
                } else {
                    Err(format!("未授权网络主机: {host}"))
                }
            }
            Operation::Spawn => {
                if self.granted.run_process {
                    Ok(())
                } else {
                    Err("未授权派生子进程".into())
                }
            }
            Operation::Env(k) => {
                if self.granted.read_env {
                    Ok(())
                } else {
                    Err(format!("未授权读取环境变量: {k}"))
                }
            }
            Operation::AllocMb(mb) => {
                if *mb <= self.granted.max_memory_mb {
                    Ok(())
                } else {
                    Err(format!("内存超限: {mb}MB > {}MB", self.granted.max_memory_mb))
                }
            }
            Operation::CpuMs(ms) => {
                if *ms <= self.granted.max_cpu_ms {
                    Ok(())
                } else {
                    Err(format!("CPU 超时: {ms}ms > {}ms", self.granted.max_cpu_ms))
                }
            }
        }
    }

    fn check_path(&self, path: &str, allowed: &[String], verb: &str) -> Result<(), String> {
        if allowed.iter().any(|root| path == root || path.starts_with(&format!("{root}/"))) {
            Ok(())
        } else {
            Err(format!("未授权{verb}路径: {path}"))
        }
    }
}

/// 便捷构造：按策略裁定并返回审计报告。
pub fn audit(policy: &SandboxPolicy, req: &Permissions) -> SandboxReport {
    match policy.check(req) {
        Ok(granted) => SandboxReport {
            ok: true,
            granted,
            denied: Vec::new(),
        },
        Err(denied) => SandboxReport {
            ok: false,
            granted: Permissions::default(),
            denied,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marketplace_denies_network() {
        let req = Permissions {
            network: vec!["evil.example".into()],
            ..Default::default()
        };
        let report = audit(&SandboxPolicy::marketplace(), &req);
        assert!(!report.ok);
        assert!(report.denied.iter().any(|d| d.contains("网络")));
    }

    #[test]
    fn grants_within_policy() {
        let req = Permissions {
            filesystem_read: vec!["assets/fonts".into()],
            max_memory_mb: 32,
            max_cpu_ms: 500,
            ..Default::default()
        };
        let sb = Sandbox::from_policy(&SandboxPolicy::marketplace(), &req).expect("应授予");
        sb.authorize(&Operation::ReadPath("assets/fonts/a.ttf".into()))
            .expect("读放行");
        assert!(sb.authorize(&Operation::WritePath("etc/passwd".into())).is_err());
        assert!(sb.authorize(&Operation::AllocMb(100)).is_err());
    }

    #[test]
    fn path_escape_denied() {
        let req = Permissions {
            filesystem_read: vec!["../secrets".into()],
            ..Default::default()
        };
        let report = audit(&SandboxPolicy::marketplace(), &req);
        assert!(!report.ok);
        assert!(report.denied.iter().any(|d| d.contains("路径越界")));
    }
}
