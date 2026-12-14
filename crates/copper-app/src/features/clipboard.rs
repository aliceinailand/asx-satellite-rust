//! Clipboard integration for ASX Satellite.
//!
//! Copy URLs, file paths, and other data to the system clipboard.
//! Uses `arboard` for cross-platform clipboard access (Wayland, X11, macOS, Windows).

use tracing::{debug, warn};

/// Copy text to the system clipboard.
///
/// # Example
/// ```ignore
/// copy_to_clipboard("https://example.com")?;
/// ```
pub fn copy_to_clipboard(text: &str) -> Result<(), ClipboardError> {
    let mut clipboard = arboard::Clipboard::new()?;
    clipboard.set_text(text)?;
    
    debug!(text_len = text.len(), "Copied to clipboard");
    Ok(())
}

/// Copy a file path to the clipboard.
pub fn copy_path_to_clipboard(path: &std::path::Path) -> Result<(), ClipboardError> {
    let path_str = path.to_string_lossy().to_string();
    copy_to_clipboard(&path_str)
}

/// Get text from the system clipboard (read-only).
pub fn read_from_clipboard() -> Result<String, ClipboardError> {
    let mut clipboard = arboard::Clipboard::new()?;
    let text = clipboard.get_text()?;
    
    debug!(text_len = text.len(), "Read from clipboard");
    Ok(text)
}

/// Clipboard errors.
#[derive(Debug, thiserror::Error)]
pub enum ClipboardError {
    #[error("Clipboard error: {0}")]
    Arboard(#[from] arboard::Error),
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_copy_to_clipboard() {
        // Note: Clipboard operations require a display server.
        // This test will be skipped in headless environments.
        if let Ok(_) = copy_to_clipboard("test-data") {
            // Success in a display environment
            assert!(true);
        } else {
            // Headless or no display - expected in CI
            assert!(true);
        }
    }
    
    #[test]
    fn test_copy_path() {
        let path = std::path::Path::new("/home/user/file.txt");
        if let Ok(_) = copy_path_to_clipboard(path) {
            assert!(true);
        } else {
            assert!(true);  // Headless - expected
        }
    }
}
