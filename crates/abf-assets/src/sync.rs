//! Real HTTP transport abstraction (`HttpFetcher`) and live Open Access museum
//! providers (The Met / Art Institute of Chicago / Cleveland Museum of Art).
//!
//! Uses system `curl` for zero extra Cargo dependencies so `--locked --offline`
//! builds and unit tests (via [`MockHttpFetcher`]) stay fast and deterministic.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::museum::{MuseumCache, MuseumItem, MuseumProvider};
use crate::sha256::sha256_hex;
use crate::sources::License;

/// Minimal synchronous HTTP GET abstraction.
pub trait HttpFetcher: Send + Sync {
    /// Fetch raw response bytes for an HTTPS URL.
    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, String>;

    /// Fetch UTF-8 text response for an HTTPS URL.
    fn get_text(&self, url: &str) -> Result<String, String> {
        let bytes = self.get_bytes(url)?;
        String::from_utf8(bytes).map_err(|e| format!("response is not valid UTF-8: {e}"))
    }
}

/// Production [`HttpFetcher`] backed by the system `curl` binary.
#[derive(Debug, Clone)]
pub struct CurlHttpFetcher {
    pub timeout_secs: u64,
    pub user_agent: String,
}

impl Default for CurlHttpFetcher {
    fn default() -> Self {
        Self {
            timeout_secs: 30,
            user_agent: "autobookforge/0.1".into(),
        }
    }
}

impl CurlHttpFetcher {
    fn curl_bin() -> &'static str {
        if cfg!(windows) {
            "curl.exe"
        } else {
            "curl"
        }
    }
}

impl HttpFetcher for CurlHttpFetcher {
    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        if !url.starts_with("https://") {
            return Err(format!("refusing non-HTTPS URL: {url}"));
        }
        let output = Command::new(Self::curl_bin())
            .args([
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--max-time",
                &self.timeout_secs.to_string(),
                "--user-agent",
                &self.user_agent,
                url,
            ])
            .output()
            .map_err(|e| format!("failed to launch curl: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("curl failed ({}): {}", output.status, stderr.trim()));
        }
        Ok(output.stdout)
    }
}

/// Deterministic in-memory [`HttpFetcher`] for offline unit tests.
#[derive(Debug, Default, Clone)]
pub struct MockHttpFetcher {
    responses: HashMap<String, Vec<u8>>,
}

impl MockHttpFetcher {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, url: impl Into<String>, body: impl Into<Vec<u8>>) {
        self.responses.insert(url.into(), body.into());
    }
}

impl HttpFetcher for MockHttpFetcher {
    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        self.responses
            .get(url)
            .cloned()
            .ok_or_else(|| format!("mock URL not registered: {url}"))
    }
}

/// Supported live CC0 Open Access museum backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveMuseumBackend {
    Met,
    Aic,
    Cma,
}

impl LiveMuseumBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            LiveMuseumBackend::Met => "met",
            LiveMuseumBackend::Aic => "aic",
            LiveMuseumBackend::Cma => "cma",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "met" => Some(LiveMuseumBackend::Met),
            "aic" | "artic" => Some(LiveMuseumBackend::Aic),
            "cma" | "cleveland" => Some(LiveMuseumBackend::Cma),
            _ => None,
        }
    }
}

/// Live museum client implementing [`MuseumProvider`] over an [`HttpFetcher`].
pub struct LiveMuseumProvider<'a> {
    backend: LiveMuseumBackend,
    fetcher: &'a dyn HttpFetcher,
}

impl<'a> LiveMuseumProvider<'a> {
    pub fn new(backend: LiveMuseumBackend, fetcher: &'a dyn HttpFetcher) -> Self {
        Self { backend, fetcher }
    }

    /// Download an artwork's image bytes, verify non-empty image magic bytes,
    /// store into `cache`, and return `(cached_path, sha256_hex)`.
    pub fn fetch_and_cache(
        &self,
        item: &MuseumItem,
        cache: &MuseumCache,
    ) -> Result<(PathBuf, String), String> {
        if !item.image_url.starts_with("https://") {
            return Err(format!("invalid artwork image URL: {}", item.image_url));
        }
        let bytes = self.fetcher.get_bytes(&item.image_url)?;
        if !looks_like_image(&bytes) {
            return Err(format!(
                "downloaded payload for {} is not a recognized JPEG/PNG/WebP image",
                item.id
            ));
        }
        let digest = sha256_hex(&bytes);
        let path = cache
            .put(&item.id, &bytes)
            .map_err(|e| format!("failed to write museum cache: {e}"))?;
        Ok((path, digest))
    }

    fn search_met(&self, query: &str, limit: usize) -> Vec<MuseumItem> {
        let q = url_encode(query);
        let search_url = format!(
            "https://collectionapi.metmuseum.org/public/collection/v1/search?hasImages=true&isPublicDomain=true&q={q}"
        );
        let Ok(text) = self.fetcher.get_text(&search_url) else {
            return Vec::new();
        };
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            return Vec::new();
        };
        let Some(ids) = json.get("objectIDs").and_then(Value::as_array) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        for id_val in ids.iter().take(limit.saturating_mul(2).max(limit)) {
            if items.len() >= limit {
                break;
            }
            let Some(id) = id_val.as_u64() else {
                continue;
            };
            if let Some(item) = self.fetch_met(id) {
                items.push(item);
            }
        }
        items
    }

    fn fetch_met(&self, object_id: u64) -> Option<MuseumItem> {
        let url = format!(
            "https://collectionapi.metmuseum.org/public/collection/v1/objects/{object_id}"
        );
        let text = self.fetcher.get_text(&url).ok()?;
        let json: Value = serde_json::from_str(&text).ok()?;
        if json.get("isPublicDomain").and_then(Value::as_bool) != Some(true) {
            return None;
        }
        let image_url = json.get("primaryImage").and_then(Value::as_str)?.trim();
        if image_url.is_empty() {
            return None;
        }
        let thumb_url = json
            .get("primaryImageSmall")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(image_url);
        let title = json
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Untitled")
            .to_string();
        let mut tags = vec!["cc0".to_string(), "met".to_string()];
        if let Some(cls) = json.get("classification").and_then(Value::as_str) {
            if !cls.trim().is_empty() {
                tags.push(cls.trim().to_string());
            }
        }
        Some(MuseumItem {
            id: format!("met.{object_id}"),
            title,
            provider: "met".into(),
            license: License::Cc0,
            image_url: image_url.to_string(),
            thumb_url: thumb_url.to_string(),
            tags,
        })
    }

    fn search_aic(&self, query: &str, limit: usize) -> Vec<MuseumItem> {
        let q = url_encode(query);
        let url = format!(
            "https://api.artic.edu/api/v1/artworks/search?q={q}&query[term][is_public_domain]=true&fields=id,title,image_id,classification_title&limit={limit}"
        );
        let Ok(text) = self.fetcher.get_text(&url) else {
            return Vec::new();
        };
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            return Vec::new();
        };
        let iiif_base = json
            .get("config")
            .and_then(|c| c.get("iiif_url"))
            .and_then(Value::as_str)
            .unwrap_or("https://www.artic.edu/iiif/2");
        let Some(rows) = json.get("data").and_then(Value::as_array) else {
            return Vec::new();
        };
        rows.iter()
            .filter_map(|row| parse_aic_row(row, iiif_base))
            .take(limit)
            .collect()
    }

    fn fetch_aic(&self, id: &str) -> Option<MuseumItem> {
        let url = format!(
            "https://api.artic.edu/api/v1/artworks/{id}?fields=id,title,image_id,classification_title,is_public_domain"
        );
        let text = self.fetcher.get_text(&url).ok()?;
        let json: Value = serde_json::from_str(&text).ok()?;
        if json
            .get("data")
            .and_then(|d| d.get("is_public_domain"))
            .and_then(Value::as_bool)
            != Some(true)
        {
            return None;
        }
        let iiif_base = json
            .get("config")
            .and_then(|c| c.get("iiif_url"))
            .and_then(Value::as_str)
            .unwrap_or("https://www.artic.edu/iiif/2");
        parse_aic_row(json.get("data")?, iiif_base)
    }

    fn search_cma(&self, query: &str, limit: usize) -> Vec<MuseumItem> {
        let q = url_encode(query);
        let url = format!(
            "https://openaccess-api.clevelandart.org/api/artworks/?q={q}&cc0=1&has_image=1&limit={limit}"
        );
        let Ok(text) = self.fetcher.get_text(&url) else {
            return Vec::new();
        };
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            return Vec::new();
        };
        let Some(rows) = json.get("data").and_then(Value::as_array) else {
            return Vec::new();
        };
        rows.iter().filter_map(parse_cma_row).take(limit).collect()
    }

    fn fetch_cma(&self, id: &str) -> Option<MuseumItem> {
        let url = format!("https://openaccess-api.clevelandart.org/api/artworks/{id}");
        let text = self.fetcher.get_text(&url).ok()?;
        let json: Value = serde_json::from_str(&text).ok()?;
        let data = json.get("data")?;
        if data.get("share_license_status").and_then(Value::as_str) != Some("CC0") {
            return None;
        }
        parse_cma_row(data)
    }
}

fn parse_aic_row(row: &Value, iiif_base: &str) -> Option<MuseumItem> {
    let id = row.get("id")?.as_u64()?;
    let image_id = row.get("image_id").and_then(Value::as_str)?;
    if image_id.trim().is_empty() {
        return None;
    }
    let title = row
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Untitled")
        .to_string();
    let mut tags = vec!["cc0".to_string(), "aic".to_string()];
    if let Some(cls) = row.get("classification_title").and_then(Value::as_str) {
        if !cls.trim().is_empty() {
            tags.push(cls.trim().to_string());
        }
    }
    let base = iiif_base.trim_end_matches('/');
    Some(MuseumItem {
        id: format!("aic.{id}"),
        title,
        provider: "aic".into(),
        license: License::Cc0,
        image_url: format!("{base}/{image_id}/full/1686,/0/default.jpg"),
        thumb_url: format!("{base}/{image_id}/full/400,/0/default.jpg"),
        tags,
    })
}

fn parse_cma_row(row: &Value) -> Option<MuseumItem> {
    let id = row.get("id")?.as_u64()?;
    let images = row.get("images")?;
    let web_url = images
        .get("web")
        .and_then(|w| w.get("url"))
        .and_then(Value::as_str)?;
    if web_url.trim().is_empty() {
        return None;
    }
    let print_url = images
        .get("print")
        .and_then(|p| p.get("url"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(web_url);
    let title = row
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Untitled")
        .to_string();
    let mut tags = vec!["cc0".to_string(), "cma".to_string()];
    if let Some(t) = row.get("type").and_then(Value::as_str) {
        if !t.trim().is_empty() {
            tags.push(t.trim().to_string());
        }
    }
    Some(MuseumItem {
        id: format!("cma.{id}"),
        title,
        provider: "cma".into(),
        license: License::Cc0,
        image_url: print_url.to_string(),
        thumb_url: web_url.to_string(),
        tags,
    })
}

impl MuseumProvider for LiveMuseumProvider<'_> {
    fn name(&self) -> &str {
        self.backend.as_str()
    }

    fn search(&self, query: &str, limit: usize) -> Vec<MuseumItem> {
        if limit == 0 {
            return Vec::new();
        }
        match self.backend {
            LiveMuseumBackend::Met => self.search_met(query, limit),
            LiveMuseumBackend::Aic => self.search_aic(query, limit),
            LiveMuseumBackend::Cma => self.search_cma(query, limit),
        }
    }

    fn fetch(&self, id: &str) -> Option<MuseumItem> {
        let bare = id.split_once('.').map(|(_, r)| r).unwrap_or(id);
        match self.backend {
            LiveMuseumBackend::Met => self.fetch_met(bare.parse().ok()?),
            LiveMuseumBackend::Aic => self.fetch_aic(bare),
            LiveMuseumBackend::Cma => self.fetch_cma(bare),
        }
    }
}

/// Basic magic-byte check for JPEG / PNG / WebP payloads.
pub fn looks_like_image(bytes: &[u8]) -> bool {
    if bytes.len() >= 3 && bytes[0..3] == [0xff, 0xd8, 0xff] {
        return true; // JPEG
    }
    if bytes.len() >= 8 && bytes[0..8] == [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a] {
        return true; // PNG
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return true; // WebP
    }
    false
}

/// Minimal RFC 3986 query-component percent-encoding.
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                use std::fmt::Write;
                let _ = write!(&mut out, "%{b:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn met_search_parses_public_domain_only() {
        let mut mock = MockHttpFetcher::new();
        mock.insert(
            "https://collectionapi.metmuseum.org/public/collection/v1/search?hasImages=true&isPublicDomain=true&q=landscape",
            br#"{"total":2,"objectIDs":[101,102]}"#.to_vec(),
        );
        mock.insert(
            "https://collectionapi.metmuseum.org/public/collection/v1/objects/101",
            br#"{"objectID":101,"isPublicDomain":false,"title":"Restricted","primaryImage":"https://x/1.jpg"}"#.to_vec(),
        );
        mock.insert(
            "https://collectionapi.metmuseum.org/public/collection/v1/objects/102",
            br#"{"objectID":102,"isPublicDomain":true,"title":"Misty Hills","classification":"Paintings","primaryImage":"https://images.metmuseum.org/102.jpg","primaryImageSmall":"https://images.metmuseum.org/102_s.jpg"}"#.to_vec(),
        );

        let provider = LiveMuseumProvider::new(LiveMuseumBackend::Met, &mock);
        let items = provider.search("landscape", 5);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "met.102");
        assert_eq!(items[0].license, License::Cc0);
    }

    #[test]
    fn aic_search_builds_iiif_urls() {
        let mut mock = MockHttpFetcher::new();
        mock.insert(
            "https://api.artic.edu/api/v1/artworks/search?q=wave&query[term][is_public_domain]=true&fields=id,title,image_id,classification_title&limit=2",
            br#"{"config":{"iiif_url":"https://www.artic.edu/iiif/2"},"data":[{"id":24645,"title":"Great Wave","image_id":"abc-123","classification_title":"woodblock print"}]}"#.to_vec(),
        );
        let provider = LiveMuseumProvider::new(LiveMuseumBackend::Aic, &mock);
        let items = provider.search("wave", 2);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "aic.24645");
        assert!(items[0].image_url.contains("abc-123"));
    }

    #[test]
    fn cma_search_parses_cc0_items() {
        let mut mock = MockHttpFetcher::new();
        mock.insert(
            "https://openaccess-api.clevelandart.org/api/artworks/?q=ink&cc0=1&has_image=1&limit=2",
            br#"{"data":[{"id":1234,"title":"Ink Scroll","type":"Painting","images":{"web":{"url":"https://openaccess.clevelandart.org/1234_web.jpg"},"print":{"url":"https://openaccess.clevelandart.org/1234_print.jpg"}}}]}"#.to_vec(),
        );
        let provider = LiveMuseumProvider::new(LiveMuseumBackend::Cma, &mock);
        let items = provider.search("ink", 2);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "cma.1234");
        assert!(items[0].image_url.ends_with("1234_print.jpg"));
    }

    #[test]
    fn fetch_and_cache_validates_image_magic() {
        let mut mock = MockHttpFetcher::new();
        mock.insert("https://example.test/bad.jpg", b"not an image".to_vec());
        mock.insert(
            "https://example.test/ok.jpg",
            vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10],
        );
        let dir = std::env::temp_dir().join(format!("abf_live_museum_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = MuseumCache::open(&dir);
        let provider = LiveMuseumProvider::new(LiveMuseumBackend::Met, &mock);

        let bad = MuseumItem {
            id: "met.bad".into(),
            title: "Bad".into(),
            provider: "met".into(),
            license: License::Cc0,
            image_url: "https://example.test/bad.jpg".into(),
            thumb_url: "https://example.test/bad.jpg".into(),
            tags: vec![],
        };
        assert!(provider.fetch_and_cache(&bad, &cache).is_err());

        let ok = MuseumItem {
            id: "met.ok".into(),
            title: "Ok".into(),
            provider: "met".into(),
            license: License::Cc0,
            image_url: "https://example.test/ok.jpg".into(),
            thumb_url: "https://example.test/ok.jpg".into(),
            tags: vec![],
        };
        let (path, sha) = provider.fetch_and_cache(&ok, &cache).unwrap();
        assert!(path.is_file());
        assert_eq!(sha.len(), 64);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
