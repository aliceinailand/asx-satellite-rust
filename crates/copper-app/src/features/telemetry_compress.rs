//! Telemetry compression for sharing session data.
//!
//! Compresses telemetry in Zstandard format (level 3, ~100 MB/s).
//! Base64-encodes for transmission (server APIs often expect text).

use serde_json::json;
use tracing::debug;
use base64::Engine;

/// Compress telemetry JSON + encode to base64.
///
/// # Example
/// ```ignore
/// let telemetry = json!({
///     "session_id": "abc123",
///     "tab_count": 5,
///     "memory_mb": 412,
/// });
/// let compressed = compress_telemetry(&telemetry)?;
/// // compressed is base64-encoded zstd stream, ready to send over HTTP
/// ```
pub fn compress_telemetry(telemetry: &serde_json::Value) -> Result<String, TelemetryError> {
    // Serialize to JSON bytes
    let json_bytes = serde_json::to_vec(telemetry)?;
    
    // Compress with zstd level 3
    let compressed = zstd::encode_all(&json_bytes[..], 3)?;
    
    // Base64 encode for transmission
    let engine = base64::engine::general_purpose::STANDARD;
    let encoded = engine.encode(&compressed);
    
    debug!(
        json_size_bytes = json_bytes.len(),
        compressed_size_bytes = compressed.len(),
        ratio = format!("{:.1}%", (compressed.len() as f64 / json_bytes.len() as f64) * 100.0),
        "Telemetry compressed"
    );
    
    Ok(encoded)
}

/// Decompress base64 + zstd telemetry back to JSON.
pub fn decompress_telemetry(encoded: &str) -> Result<serde_json::Value, TelemetryError> {
    // Decode from base64
    let engine = base64::engine::general_purpose::STANDARD;
    let compressed = engine.decode(encoded)?;
    
    // Decompress with zstd
    let json_bytes = zstd::decode_all(&compressed[..])?;
    
    // Parse JSON
    let telemetry = serde_json::from_slice(&json_bytes)?;
    
    debug!(
        encoded_size = encoded.len(),
        json_size = json_bytes.len(),
        "Telemetry decompressed"
    );
    
    Ok(telemetry)
}

/// Telemetry compression errors.
#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    
    #[error("Compression error: {0}")]
    ZstdEncode(#[from] std::io::Error),
    
    #[error("Base64 decode error: {0}")]
    Base64Decode(#[from] base64::DecodeError),
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_compress_decompress_roundtrip() {
        let telemetry = json!({
            "session_id": "abc123",
            "tab_count": 5,
            "memory_mb": 412,
            "timestamp": "2024-01-15T10:30:00Z",
        });
        
        let compressed = compress_telemetry(&telemetry).unwrap();
        let decompressed = decompress_telemetry(&compressed).unwrap();
        
        assert_eq!(telemetry, decompressed);
    }
    
    #[test]
    fn test_compress_reduces_size() {
        // Large telemetry to show compression benefit
        let mut tabs = vec![];
        for i in 0..100 {
            tabs.push(json!({
                "id": format!("tab-{}", i),
                "url": "https://example.com/page-with-long-url-to-show-compression",
                "title": "Example Page Title That Repeats Many Times",
                "memory_mb": 50 + i,
            }));
        }
        
        let large_telemetry = json!({
            "session_id": "abc123",
            "tabs": tabs,
        });
        
        let json_size = serde_json::to_vec(&large_telemetry).unwrap().len();
        let compressed = compress_telemetry(&large_telemetry).unwrap();
        
        // Base64 adds ~33% overhead, so actual compressed < json_size / 1.33
        // But with repetitive data, we should see >70% size reduction
        let ratio = compressed.len() as f64 / json_size as f64;
        assert!(ratio < 0.75, "Compression ratio {:.1}% is worse than expected", ratio * 100.0);
    }
}
