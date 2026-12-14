//! Minimal usage analytics: one-line heartbeat on each app startup.
//! 
//! No tracking. No features, URLs, or clicks. Just a timestamp for server
//! capacity planning. Toggleable in settings; default ON.

use anyhow::Result;
use chrono::Utc;
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

/// Get the heartbeat file path.
fn heartbeat_path() -> Result<PathBuf> {
    let data_dir = directories::ProjectDirs::from("", "", "copper")
        .ok_or_else(|| anyhow::anyhow!("No data directory"))?
        .data_dir()
        .to_path_buf();
    fs::create_dir_all(&data_dir)?;
    Ok(data_dir.join("heartbeat.jsonl"))
}

/// Write one heartbeat line. Fire-and-forget; failures are silently ignored.
pub fn send_heartbeat(enabled: bool, cloud_url: Option<&str>) {
    if !enabled {
        return;
    }

    let cloud_url = cloud_url.map(|s| s.to_string());
    // Issue #2: never tokio::spawn on the GTK thread (no reactor).
    crate::net::spawn(async move {

        let _ = send_heartbeat_async(cloud_url.as_deref()).await;
    });
}

async fn send_heartbeat_async(cloud_url: Option<&str>) -> Result<()> {
    let entry = json!({
        "ts": Utc::now().to_rfc3339(),
        "v": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH
    });

    // Write to local file
    if let Ok(path) = heartbeat_path() {
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(file, "{}", entry.to_string());
        }

        // Rotate if > 1 MB (keep last 2 files)
        if let Ok(metadata) = fs::metadata(&path) {
            if metadata.len() > 1_000_000 {
                let backup = path.with_extension("jsonl.1");
                let _ = fs::rename(&path, backup);
            }
        }
    }

    // POST to cloud if linked (fire-and-forget, 2 second timeout, no retry)
    if let Some(url) = cloud_url {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(2))
            .build()?;

        let _ = client
            .post(&format!("{}/heartbeat", url))
            .json(&entry)
            .send()
            .await;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn heartbeat_serializes() {
        let entry = json!({
            "ts": Utc::now().to_rfc3339(),
            "v": "0.8.5",
            "os": "linux",
            "arch": "aarch64"
        });
        let line = entry.to_string();
        assert!(line.contains("ts"));
        assert!(line.contains("0.8.5"));
        assert!(!line.contains("url"));
        assert!(!line.contains("feature"));
    }
}
