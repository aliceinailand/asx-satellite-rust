//! File drag-and-drop into web content (Grok, ChatGPT, upload zones).
//!
//! WebKitGTK ≥ 2.50.3 (CVE-2025-13947) empties `dataTransfer.files` on all
//! non-Cocoa ports. Upstream restore (PR #73114) is not released. Workaround
//! (stemdeck / memry / meron pattern): GTK `DropTarget` in Capture phase →
//! Rust reads the file → JS `__asxFileDrop` feeds a synthetic paste / file
//! input into the page.
//!
//! Host WebKitGTK is 2.52.x — always needs this path until ≥ 2.55 ships the fix.

use crate::shell::{GtkShell, OpenTab, Shell};
use copper_engine::{Frames, InjectionTime, PageView, UserScript, WeakPage, World};
use copper_engine_webkitgtk::WebKitPage;
use gtk4 as gtk;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use glib::object::IsA;
use std::path::Path;
use std::sync::Once;

const MAX_BYTES: u64 = 50 * 1024 * 1024;

static LOGGED: Once = Once::new();

fn webkit_version() -> (u32, u32, u32) {
    (
        webkit6::functions::major_version(),
        webkit6::functions::minor_version(),
        webkit6::functions::micro_version(),
    )
}

/// CVE-2025-13947 break starts at 2.50.3; fix not in any release yet.
fn workaround_needed() -> bool {
    let (maj, min, _) = webkit_version();
    maj > 2 || (maj == 2 && min >= 50)
}

/// File drop on a GTK widget (window chrome, tab strip, content stage).
pub fn attach_file_drop_target(
    widget: &impl IsA<gtk::Widget>,
    shell: &Shell,
    phase: gtk::PropagationPhase,
) {
    let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    drop.set_propagation_phase(phase);
    let weak = shell.downgrade();
    drop.connect_drop(move |_, value, _, _| {
        let (Some(shell), Ok(files)) = (weak.upgrade(), value.get::<gdk::FileList>()) else {
            return false;
        };
        handle_file_list(&shell, &files)
    });
    widget.add_controller(drop);
}

fn handle_file_list(shell: &Shell, files: &gdk::FileList) -> bool {
    let mut handled = false;
    for file in files.files() {
        if let Some(path) = file.path() {
            open_local_file(shell, &path);
            handled = true;
        }
    }
    handled
}

pub fn register(shell: &Shell) {
    LOGGED.call_once(|| {
        let (maj, min, mic) = webkit_version();
        if workaround_needed() {
            eprintln!(
                "FileDrop: WebKitGTK={maj}.{min}.{mic} — GTK capture workaround ON (dataTransfer.files empty until PR #73114)"
            );
        } else {
            eprintln!(
                "FileDrop: WebKitGTK={maj}.{min}.{mic} — native HTML5 DnD assumed"
            );
        }
    });

    attach_file_drop_target(shell.window().upcast_ref::<gtk::Widget>(), shell, gtk::PropagationPhase::Bubble);
    attach_file_drop_target(
        shell.ui().stage.widget.upcast_ref::<gtk::Widget>(),
        shell,
        gtk::PropagationPhase::Capture,
    );
    attach_file_drop_target(
        shell.ui().topbar.widget.upcast_ref::<gtk::Widget>(),
        shell,
        gtk::PropagationPhase::Capture,
    );
    attach_file_drop_target(
        shell.ui().column.widget.upcast_ref::<gtk::Widget>(),
        shell,
        gtk::PropagationPhase::Capture,
    );
}

/// Open a local file in Satellite (PDF viewer, tab, or default app).
pub(crate) fn open_local_file(shell: &Shell, path: &Path) {
    let Ok(meta) = std::fs::metadata(path) else {
        shell.toast("Could not open dropped file");
        return;
    };
    if !meta.is_file() {
        shell.toast("Drop a regular file to open it");
        return;
    }
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if extension == "pdf" {
        crate::features::asx_pdf_viewer::open_pdf_file(shell, path);
        return;
    }
    let uri = gtk::gio::File::for_path(path).uri().to_string();
    match extension.as_str() {
        "txt" | "md" | "json" | "jsonl" | "csv" | "log" | "html" | "htm"
        | "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg"
        | "mp4" | "webm" | "mkv" | "mp3" | "ogg" | "flac" | "wav" => {
            crate::features::asx_nav_policy::allow_user_opened_file(path);
            shell.open(&uri, OpenTab::default());
        }
        "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "zip" => {
            if let Err(error) = gtk::gio::AppInfo::launch_default_for_uri(
                &uri,
                None::<&gtk::gio::AppLaunchContext>,
            ) {
                shell.toast(&format!("Could not open file: {error}"));
            }
        }
        _ => {
            if let Err(error) = gtk::gio::AppInfo::launch_default_for_uri(
                &uri,
                None::<&gtk::gio::AppLaunchContext>,
            ) {
                shell.toast(&format!("No app can open this file: {error}"));
            }
        }
    }
}

/// Attach Capture-phase DropTarget + inject `__asxFileDrop` bridge.
pub fn dress(shell: &Shell, page: &WebKitPage) {
    if !workaround_needed() {
        return;
    }

    let script = UserScript::new(BRIDGE_JS)
        .at(InjectionTime::DocumentEnd)
        .frames(Frames::All);
    let _ = page.add_user_script(&script);

    let widget = page.widget();
    let Some(view) = widget.downcast_ref::<webkit6::WebView>() else {
        return;
    };

    let drop = gtk::DropTarget::new(
        gdk::FileList::static_type(),
        gdk::DragAction::COPY | gdk::DragAction::MOVE | gdk::DragAction::LINK,
    );
    drop.set_propagation_phase(gtk::PropagationPhase::Capture);

    let weak_shell = shell.downgrade();
    let weak_page = page.downgrade();
    drop.connect_drop(move |_target, value, _x, _y| {
        let Ok(list) = value.get::<gdk::FileList>() else {
            eprintln!("FileDrop: cannot extract FileList from drop value (bad MIME/origin)");
            return false;
        };
        let files = list.files();
        if files.is_empty() {
            eprintln!("FileDrop: empty file list (rejected early)");
            return false;
        }

        let Some(shell) = weak_shell.upgrade() else {
            eprintln!("FileDrop: shell already dropped (rejected early)");
            return false;
        };
        let Some(page) = weak_page.upgrade() else {
            eprintln!("FileDrop: page already dropped (rejected early)");
            return false;
        };

        let mut handled = false;
        for file in files {
            let Some(path) = file.path() else {
                eprintln!("FileDrop: cannot get path from GFile (rejected early, corrupted data?)");
                continue;
            };

            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if matches!(ext.as_str(), "pdf" | "mp4" | "webm" | "mkv" | "mp3" | "ogg" | "flac" | "wav" | "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "zip") {
                open_local_file(&shell, &path);
                handled = true;
                continue;
            }

            // LAZY-LOAD PATTERN:
            // 1. Quick validation (is_dir, file exists, metadata) before returning to GLib.
            // 2. Reject immediately if bad MIME or corrupted data detected.
            // 3. Defer expensive I/O (file read + base64 encode) to async after drop completes.
            match validate_drop(&path) {
                Ok(validation) => {
                    // Early accept: return true to GLib now.
                    handled = true;
                    // Defer the expensive I/O to async, so GLib regains control quickly.
                    inject_async(&shell, &page, &path, &validation);
                }
                Err(rejection) => {
                    // Log rejection reason before we lose the drop context.
                    eprintln!("FileDrop: rejected — {}", rejection.reason);
                    // Show user-facing error only if not a spurious entry.
                    if !rejection.silent {
                        open_local_file(&shell, &path);
                    }
                }
            }
        }
        handled
    });

    view.add_controller(drop);
}

struct DropPayload {
    filename: String,
    mime: String,
    b64: String,
}

#[derive(Debug)]
struct DropValidation {
    path: std::path::PathBuf,
    filename: String,
    mime: String,
}

#[derive(Debug)]
struct DropRejection {
    reason: String,
    silent: bool,
}

/// Quick validation at drop time (before expensive I/O).
/// Returns Ok with metadata if the drop is valid, Err with reason + silent flag if rejected.
/// Errors with silent=true are spurious/transient and don't warrant a user toast.
fn validate_drop(path: &Path) -> Result<DropValidation, DropRejection> {
    // Check 1: not a directory.
    if path.is_dir() {
        return Err(DropRejection {
            reason: "Folders not supported — drop a file".into(),
            silent: false,
        });
    }

    // Check 2: file exists and is readable metadata.
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("FileDrop: cannot read metadata for {}: {e}", path.display());
            return Err(DropRejection {
                reason: format!("Cannot read {}: {}", path.display(), e),
                silent: false,
            });
        }
    };

    // Check 3: file size within limits.
    if meta.len() > MAX_BYTES {
        return Err(DropRejection {
            reason: format!(
                "File too large for drag-drop (max {} MB). Use the attach button.",
                MAX_BYTES / (1024 * 1024)
            ),
            silent: false,
        });
    }

    // Check 4: reject non-regular files (sockets, pipes, devices, symlinks to unreachable, etc.)
    if !meta.is_file() {
        return Err(DropRejection {
            reason: "File is not a regular file (device, pipe, or symlink?)".into(),
            silent: true,
        });
    }

    // Validation passed: prepare for I/O.
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();
    let mime = guess_mime(path);

    Ok(DropValidation {
        path: path.to_path_buf(),
        filename,
        mime,
    })
}

fn maybe_fms_ingest(shell: &Shell, path: &Path) {
    if crate::features::asx_container_lock::refuse_current(shell, "seal files into it") {
        return;
    }
    if !crate::features::dnd::is_fms_whitelisted(path) {
        return;
    }
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();
    let path = path.to_path_buf();
    let space_id = shell.browser().current_space_id().to_string();
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let root = match crate::features::fms::default_fms_root() { Ok(root) => root, Err(e) => { tracing::warn!("FMS root unavailable: {e}"); return; } };
        match crate::features::fms::fms_ingest_for_space(
            &root,
            &path.to_string_lossy(),
            None,
            "drag_drop",
            Some(&space_id),
        )
        .await
        {
            Ok(status) if status == "accepted" => {
                if let Some(s) = weak.upgrade() {
                    s.toast(&format!("Added to FMS: {filename}"));
                    s.ui().refresh(&s, &crate::window::Refresh::spaces());
                }
            }
            Ok(status) if status == "rejected_duplicate" => {
                if let Some(s) = weak.upgrade() {
                    s.toast("Duplicate rejected: already in FMS");
                }
            }
            Ok(other) => {
                tracing::debug!("FileDrop: FMS ingest status={other}");
            }
            Err(e) => {
                eprintln!("FileDrop: FMS ingest failed: {e}");
            }
        }
    });
}

/// Async I/O task: defer file read + base64 encoding to background thread.
/// Called after the drop handler returns, so GTK regains control quickly.
fn inject_async(shell: &Shell, page: &WebKitPage, path: &Path, validation: &DropValidation) {
    let path = path.to_path_buf();
    let validation = DropValidation {
        path: validation.path.clone(),
        filename: validation.filename.clone(),
        mime: validation.mime.clone(),
    };

    let weak_shell = shell.downgrade();
    let page = page.clone();

    // Move expensive I/O to background thread to avoid blocking GLib main thread.
    // Use a channel to send the result back (DropPayload is Send).
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        match prepare_drop_async(&validation.path, &validation) {
            Ok(payload) => {
                let _ = tx.send(Ok(payload));
            }
            Err(msg) => {
                let _ = tx.send(Err(msg));
            }
        }
    });

    glib::spawn_future_local(async move {
        loop {
            match rx.try_recv() {
                Ok(Ok(payload)) => {
                    if let Some(shell) = weak_shell.upgrade() {
                        inject(&shell, &page, &path, &payload);
                    }
                    return;
                }
                Ok(Err(msg)) => {
                    if let Some(shell) = weak_shell.upgrade() {
                        shell.toast(&msg);
                    }
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    glib::timeout_future(std::time::Duration::from_millis(25)).await;
                }
            }
        }
    });
}

/// Expensive I/O: read the file and encode to base64.
/// This runs in async context after the drop handler completes.
fn prepare_drop_async(path: &Path, validation: &DropValidation) -> Result<DropPayload, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    Ok(DropPayload {
        filename: validation.filename.clone(),
        mime: validation.mime.clone(),
        b64: base64_encode(&bytes),
    })
}

fn inject(shell: &Shell, page: &WebKitPage, path: &Path, payload: &DropPayload) {
    // Escape via JSON string literals so quotes / newlines in names are safe.
    let fname = serde_json::to_string(&payload.filename).unwrap_or_else(|_| "\"file\"".into());
    let mime = serde_json::to_string(&payload.mime).unwrap_or_else(|_| "\"application/octet-stream\"".into());
    let b64 = serde_json::to_string(&payload.b64).unwrap_or_else(|_| "\"\"".into());
    let js = format!(
        "(function(){{ if (typeof window.__asxFileDrop === 'function') {{ return window.__asxFileDrop({fname}, {mime}, {b64}); }} return false; }})()"
    );
    let weak = shell.downgrade();
    let page = page.clone();
    let name = payload.filename.clone();
    let path = path.to_path_buf();
    glib::spawn_future_local(async move {
        match page.eval(&js, &World::Page).await {
            Ok(value) if value.as_bool() == Some(true) => {
                if let Some(s) = weak.upgrade() {
                    maybe_fms_ingest(&s, &path);
                    s.toast(&format!("Attached {name}"));
                }
            }
            Ok(_) => {
                if let Some(s) = weak.upgrade() {
                    open_local_file(&s, &path);
                }
            }
            Err(error) => {
                if let Some(s) = weak.upgrade() {
                    eprintln!("FileDrop: page attachment failed: {error}");
                    open_local_file(&s, &path);
                }
            }
        }
    });
}

fn guess_mime(path: &Path) -> String {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "md" | "csv" | "log" => "text/plain",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
    .into()
}

fn base64_encode(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(T[((n >> 6) & 63) as usize] as char);
        out.push(T[(n & 63) as usize] as char);
        i += 3;
    }
    match bytes.len() - i {
        1 => {
            let n = (bytes[i] as u32) << 16;
            out.push(T[((n >> 18) & 63) as usize] as char);
            out.push(T[((n >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
            out.push(T[((n >> 18) & 63) as usize] as char);
            out.push(T[((n >> 12) & 63) as usize] as char);
            out.push(T[((n >> 6) & 63) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

/// Page bridge: paste-event primary (Grok/ChatGPT), file-input secondary.
const BRIDGE_JS: &str = r#"(function(){
  if (window.__asxFileDrop) return;
  window.__asxFileDrop = function(filename, mime, base64) {
    try {
      const byteCharacters = atob(base64);
      const byteNumbers = new Array(byteCharacters.length);
      for (let i = 0; i < byteCharacters.length; i++) {
        byteNumbers[i] = byteCharacters.charCodeAt(i);
      }
      const file = new File([new Uint8Array(byteNumbers)], filename, { type: mime || 'application/octet-stream' });

      // 1) Visible / composer-adjacent file input
      const inputs = Array.from(document.querySelectorAll('input[type="file"]'));
      const input = inputs.find(i => !i.disabled && (
        i.offsetParent !== null ||
        i.closest('[class*="composer"], [class*="chat"], [class*="prompt"], form')
      ));
      if (input) {
        try {
          const dt = new DataTransfer();
          dt.items.add(file);
          input.files = dt.files;
          input.dispatchEvent(new Event('change', { bubbles: true }));
          input.dispatchEvent(new Event('input', { bubbles: true }));
          return true;
        } catch (e) { /* DataTransfer missing or files read-only */ }
      }

      // 2) Synthetic paste on composer (ChatGPT / Grok)
      const composer = document.querySelector(
        '[contenteditable="true"], [role="textbox"], textarea, ' +
        '[class*="composer"] [contenteditable], [class*="ProseMirror"], ' +
        '[data-testid*="composer"], [class*="chat"] [contenteditable]'
      );
      if (composer) {
        const event = new Event('paste', { bubbles: true, cancelable: true });
        Object.defineProperty(event, 'clipboardData', {
          value: {
            files: [file],
            items: [{ kind: 'file', type: mime || 'application/octet-stream', getAsFile: () => file }],
            types: ['Files'],
            getData: () => '',
            setData: () => {},
            clearData: () => {}
          }
        });
        composer.focus();
        composer.dispatchEvent(event);
        document.dispatchEvent(new CustomEvent('asx:file-dropped', {
          detail: { filename: filename, mime: mime }
        }));
        return true;
      }

      document.dispatchEvent(new CustomEvent('asx:file-dropped', {
        detail: { filename: filename, mime: mime }
      }));
      return false;
    } catch (e) {
      console.warn('ASX FileDrop failed', e);
      return false;
    }
  };
})();"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_validate_drop_rejects_directory() {
        let result = validate_drop(Path::new("."));
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.reason, "Folders not supported — drop a file");
        assert!(!err.silent);
    }

    #[test]
    fn test_validate_drop_rejects_nonexistent() {
        let result = validate_drop(Path::new("/nonexistent/path/to/file.txt"));
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.reason.contains("Cannot read"));
        assert!(!err.silent);
    }

    #[test]
    fn test_validate_drop_accepts_regular_file() {
        // Create temp file with .txt extension so MIME type is correct
        let dir = tempfile::TempDir::new().expect("create temp dir");
        let path = dir.path().join("test_file.txt");
        std::fs::write(&path, b"test content").expect("write test file");

        let result = validate_drop(&path);
        assert!(result.is_ok());
        let validation = result.unwrap();
        assert_eq!(validation.filename, "test_file.txt");
        assert_eq!(validation.mime, "text/plain");
    }

    #[test]
    fn test_validate_drop_rejects_oversized_file() {
        // Create a file larger than MAX_BYTES
        let size = MAX_BYTES + 1;
        let mut file = NamedTempFile::new().expect("create temp file");
        // We write zeros efficiently
        for _ in 0..size {
            file.write_all(&[0]).expect("write to temp file");
        }
        let path = file.path();

        let result = validate_drop(path);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.reason.contains("too large"));
        assert!(!err.silent);
    }

    #[test]
    fn test_base64_encode_empty() {
        let encoded = base64_encode(&[]);
        assert_eq!(encoded, "");
    }

    #[test]
    fn test_base64_encode_single_byte() {
        let encoded = base64_encode(&[0xAB]);
        assert_eq!(encoded, "qw==");
    }

    #[test]
    fn test_base64_encode_multiple_bytes() {
        let encoded = base64_encode(&[0x48, 0x65, 0x6C, 0x6C, 0x6F]);
        assert_eq!(encoded, "SGVsbG8=");
    }

    #[test]
    fn test_guess_mime_common_types() {
        assert_eq!(guess_mime(Path::new("file.png")), "image/png");
        assert_eq!(guess_mime(Path::new("file.pdf")), "application/pdf");
        assert_eq!(guess_mime(Path::new("file.txt")), "text/plain");
        assert_eq!(guess_mime(Path::new("file.json")), "application/json");
        assert_eq!(guess_mime(Path::new("file.unknown")), "application/octet-stream");
    }

    #[test]
    fn test_guess_mime_case_insensitive() {
        assert_eq!(guess_mime(Path::new("file.PNG")), "image/png");
        assert_eq!(guess_mime(Path::new("file.PDF")), "application/pdf");
    }
}

