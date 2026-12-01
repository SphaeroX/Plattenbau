//! Blocking JSON HTTP client with disk cache, rate limiting and retries.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use super::MetadataError;

#[derive(Debug, Clone)]
pub struct HttpConfig {
    /// `None` disables the cache.
    pub cache_dir: Option<PathBuf>,
    pub ttl: Duration,
    /// Minimum time between two requests (simple rate limit).
    pub min_interval: Duration,
    /// Base delay for retries (multiplied by attempt number).
    pub retry_base: Duration,
    pub timeout: Duration,
}

impl Default for HttpConfig {
    fn default() -> Self {
        Self {
            cache_dir: None,
            ttl: Duration::from_secs(7 * 24 * 3600),
            min_interval: Duration::from_millis(50),
            retry_base: Duration::from_millis(500),
            timeout: Duration::from_secs(20),
        }
    }
}

pub struct HttpClient {
    client: reqwest::blocking::Client,
    cfg: HttpConfig,
    last: Mutex<Option<Instant>>,
}

const MAX_ATTEMPTS: u32 = 4;

impl HttpClient {
    pub fn new(cfg: HttpConfig) -> Self {
        let client = reqwest::blocking::Client::builder()
            .timeout(cfg.timeout)
            .user_agent("Plattenbau/0.1 (DVD-Archivierung)")
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        Self {
            client,
            cfg,
            last: Mutex::new(None),
        }
    }

    fn cache_path(&self, key: &str) -> Option<PathBuf> {
        let dir = self.cfg.cache_dir.as_ref()?;
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        Some(dir.join(format!("{:016x}.json", h.finish())))
    }

    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn read_cache(&self, key: &str) -> Option<Value> {
        let path = self.cache_path(key)?;
        let entry: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        let fetched = entry["fetchedAt"].as_u64()?;
        if Self::now_secs().saturating_sub(fetched) >= self.cfg.ttl.as_secs() {
            return None;
        }
        (entry["key"].as_str() == Some(key)).then(|| entry["body"].clone())
    }

    fn write_cache(&self, key: &str, body: &Value) {
        if let Some(path) = self.cache_path(key) {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let entry =
                serde_json::json!({ "key": key, "fetchedAt": Self::now_secs(), "body": body });
            let _ = std::fs::write(path, entry.to_string());
        }
    }

    fn throttle(&self) {
        if let Ok(mut last) = self.last.lock() {
            if let Some(t) = *last {
                let elapsed = t.elapsed();
                if elapsed < self.cfg.min_interval {
                    std::thread::sleep(self.cfg.min_interval - elapsed);
                }
            }
            *last = Some(Instant::now());
        }
    }

    /// GET `url` and parse JSON. `cache_key` must not contain secrets.
    /// `provider` is used in error messages.
    pub fn get_json(
        &self,
        url: &str,
        cache_key: &str,
        headers: &[(&str, String)],
        provider: &str,
    ) -> Result<Value, MetadataError> {
        if let Some(v) = self.read_cache(cache_key) {
            return Ok(v);
        }
        let mut attempt = 0;
        loop {
            attempt += 1;
            self.throttle();
            let mut req = self.client.get(url);
            for (k, v) in headers {
                req = req.header(*k, v);
            }
            let resp = req
                .send()
                .map_err(|e| MetadataError::Network(e.without_url().to_string()))?;
            let status = resp.status().as_u16();
            let retry_after = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());
            match status {
                200..=299 => {
                    let body: Value = resp
                        .json()
                        .map_err(|e| MetadataError::Parse(e.to_string()))?;
                    self.write_cache(cache_key, &body);
                    return Ok(body);
                }
                401 => return Err(MetadataError::InvalidApiKey(provider.to_string())),
                404 => return Err(MetadataError::NotFound(cache_key.to_string())),
                429 | 500..=599 if attempt < MAX_ATTEMPTS => {
                    let wait = retry_after
                        .map(|s| Duration::from_secs(s.min(10)))
                        .unwrap_or(self.cfg.retry_base * attempt);
                    std::thread::sleep(wait);
                }
                429 => return Err(MetadataError::RateLimited),
                other => return Err(MetadataError::Network(format!("HTTP-Status {other}"))),
            }
        }
    }

    /// Download binary content (images); no cache, retries like `get_json`.
    pub fn get_bytes(&self, url: &str) -> Result<Vec<u8>, MetadataError> {
        self.fetch_bytes(url, None)
    }

    /// Like [`Self::get_bytes`] for big files: `timeout` replaces the short
    /// default that fits metadata requests.
    pub fn get_bytes_with_timeout(
        &self,
        url: &str,
        timeout: Duration,
    ) -> Result<Vec<u8>, MetadataError> {
        self.fetch_bytes(url, Some(timeout))
    }

    fn fetch_bytes(&self, url: &str, timeout: Option<Duration>) -> Result<Vec<u8>, MetadataError> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            self.throttle();
            let mut req = self.client.get(url);
            if let Some(t) = timeout {
                req = req.timeout(t);
            }
            let resp = req
                .send()
                .map_err(|e| MetadataError::Network(e.without_url().to_string()))?;
            let status = resp.status().as_u16();
            match status {
                200..=299 => {
                    return resp
                        .bytes()
                        .map(|b| b.to_vec())
                        .map_err(|e| MetadataError::Network(e.to_string()));
                }
                404 => return Err(MetadataError::NotFound(url.to_string())),
                429 | 500..=599 if attempt < MAX_ATTEMPTS => {
                    std::thread::sleep(self.cfg.retry_base * attempt);
                }
                other => return Err(MetadataError::Network(format!("HTTP-Status {other}"))),
            }
        }
    }

    /// Like `get_json` but never cached (key checks).
    pub fn get_json_uncached(
        &self,
        url: &str,
        headers: &[(&str, String)],
        provider: &str,
    ) -> Result<Value, MetadataError> {
        let mut req = self.client.get(url);
        for (k, v) in headers {
            req = req.header(*k, v);
        }
        self.throttle();
        let resp = req
            .send()
            .map_err(|e| MetadataError::Network(e.without_url().to_string()))?;
        match resp.status().as_u16() {
            200..=299 => resp.json().map_err(|e| MetadataError::Parse(e.to_string())),
            401 | 403 => Err(MetadataError::InvalidApiKey(provider.to_string())),
            404 => Err(MetadataError::NotFound(provider.to_string())),
            other => Err(MetadataError::Network(format!("HTTP-Status {other}"))),
        }
    }
}
