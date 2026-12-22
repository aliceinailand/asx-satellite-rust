//! AI endpoint routing from asx-resources, with a local override.
//!
//! The chat URL is not owned by the face binary. Order:
//! 1. `ASX_AI_ENDPOINT`
//! 2. `~/.config/copper/ai-routing.json`
//! 3. cached `ai/routing.json` from asx-resources
//! 4. last-resort local Ollama

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

const RESOURCES_ROUTING_URL: &str =
    "https://raw.githubusercontent.com/aliceinailand/asx-resources/main/ai/routing.json";
const FALLBACK_ENDPOINT: &str = "http://127.0.0.1:11434";
const FALLBACK_CHAT_MODEL: &str = "qwen3:8b";
const FALLBACK_ROUTER_MODEL: &str = "asx-smol-router-v3:q8";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiRouting {
    #[serde(default)]
    pub chat: AiLane,
    #[serde(default)]
    pub router: AiLane,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiLane {
    #[serde(default = "fallback_endpoint")]
    pub endpoint: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub tools: bool,
}

impl Default for AiLane {
    fn default() -> Self {
        Self {
            endpoint: fallback_endpoint(),
            model: String::new(),
            tools: false,
        }
    }
}

fn fallback_endpoint() -> String {
    FALLBACK_ENDPOINT.into()
}

impl Default for AiRouting {
    fn default() -> Self {
        Self {
            chat: AiLane {
                endpoint: FALLBACK_ENDPOINT.into(),
                model: FALLBACK_CHAT_MODEL.into(),
                tools: true,
            },
            router: AiLane {
                endpoint: FALLBACK_ENDPOINT.into(),
                model: FALLBACK_ROUTER_MODEL.into(),
                tools: false,
            },
        }
    }
}

fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| copper_core::platform::home_dir().map(|h| h.join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("copper")
}

pub fn local_override_path() -> PathBuf {
    config_dir().join("ai-routing.json")
}

fn cache_path() -> PathBuf {
    let base = copper_core::platform::home_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".local/share/asx-satellite/addons/pkg");
    base.join("ai-routing.cache.json")
}

fn read_routing(path: &PathBuf) -> Option<AiRouting> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Current routing document, without a network fetch.
pub fn load() -> AiRouting {
    if let Ok(url) = std::env::var("ASX_AI_ENDPOINT") {
        let url = url.trim().to_string();
        if !url.is_empty() {
            let mut routing = read_routing(&local_override_path())
                .or_else(|| read_routing(&cache_path()))
                .unwrap_or_default();
            routing.chat.endpoint = url.clone();
            routing.router.endpoint = url;
            return routing;
        }
    }
    read_routing(&local_override_path())
        .or_else(|| read_routing(&cache_path()))
        .unwrap_or_default()
}

pub fn chat_endpoint() -> String {
    let endpoint = load().chat.endpoint;
    if endpoint.trim().is_empty() {
        FALLBACK_ENDPOINT.into()
    } else {
        endpoint
    }
}

pub fn chat_model() -> String {
    let model = load().chat.model;
    if model.trim().is_empty() {
        FALLBACK_CHAT_MODEL.into()
    } else {
        model
    }
}

/// Write the local override. Does not rewrite the public asx-resources file.
pub fn save_local_endpoint(endpoint: &str) -> Result<(), String> {
    let endpoint = endpoint.trim();
    if endpoint.is_empty() {
        return Err("endpoint is required".into());
    }
    let mut routing = load();
    routing.chat.endpoint = endpoint.to_string();
    routing.router.endpoint = endpoint.to_string();
    let path = local_override_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(&routing).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())
}

/// Best-effort refresh of the public routing file into the cache.
pub fn refresh_cache_blocking() {
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
    else {
        return;
    };
    let Ok(resp) = client.get(RESOURCES_ROUTING_URL).send() else {
        return;
    };
    if !resp.status().is_success() {
        return;
    }
    let Ok(text) = resp.text() else {
        return;
    };
    if serde_json::from_str::<AiRouting>(&text).is_err() {
        return;
    }
    let path = cache_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, text);
}

pub fn model_is_classifier(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    m.contains("smol-router") || m.contains("router-v")
}
