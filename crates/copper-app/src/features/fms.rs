//! File Memory System (FMS) face: New Container ingest, AREAD verdicts,
//! and the version-proposal dialog.
//!
//! Bytes live in the Library (`copper-asx-fms`). This module is the GTK
//! surface: drop/upload into a Container, kill-at-source toasts, and
//! explicit confirmation before a family link.

use crate::shell::{GtkShell, Shell};
use copper_asx_fms::{Classification, FmsStore, IngestOutcome, VersionProposal};
use gtk4 as gtk;
use gtk4::gdk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::path::{Path, PathBuf};

pub use copper_asx_fms::{FmsError, sha256_hex};

/// Payload kept for older callers that only need hash + size.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct FmsPayload {
    pub path: PathBuf,
    pub sha256: String,
    pub size_bytes: u64,
    pub mime: String,
    pub added_at: String,
}

fn store() -> Result<FmsStore, FmsError> {
    let root = if let Some(override_root) = std::env::var_os("ASX_FMS_ROOT") {
        PathBuf::from(override_root)
    } else {
        FmsStore::default_root()?
    };
    FmsStore::open(root)
}

fn space_meta(shell: &Shell, space_id: &str) -> Option<(String, String, u32)> {
    let b = shell.browser();
    let space = b.space(space_id)?;
    Some((
        space.resolved_container_id().to_string(),
        space.resolved_ledger_root(),
        space.ops_ceiling,
    ))
}

/// Ensure the FMS workspace for a Satellite Container exists.
pub fn ensure_container(shell: &Shell, space_id: &str) -> Result<String, FmsError> {
    let (container_id, ledger_root, ops_ceiling) = space_meta(shell, space_id)
        .ok_or_else(|| FmsError::UnknownContainer(space_id.to_string()))?;
    store()?.create_container(&container_id, &ledger_root, ops_ceiling)?;
    Ok(container_id)
}

/// After New Container: persist the FMS workspace and open the ingest surface.
pub fn on_container_created(shell: &Shell, space_id: &str) {
    match ensure_container(shell, space_id) {
        Ok(_) => present_ingest_dialog(shell, space_id),
        Err(e) => shell.toast(&format!("Container FMS workspace failed: {e}")),
    }
}

/// Ingest a path into the given Satellite space / Container.
pub fn ingest_path_into_space(
    shell: &Shell,
    space_id: &str,
    path: &Path,
) -> Result<IngestOutcome, FmsError> {
    let container_id = ensure_container(shell, space_id)?;
    store()?.ingest_path(&container_id, path)
}

/// Apply an ingest outcome: toast, or show the version-proposal dialog.
pub fn handle_outcome(shell: &Shell, outcome: IngestOutcome) {
    match outcome {
        IngestOutcome::Sealed { sha256, .. } => {
            shell.toast(&format!("Sealed {sha256}"));
        }
        IngestOutcome::DuplicateKilled { sha256 } => {
            shell.toast(&format!("Exact duplicate — linked existing seal {sha256}"));
        }
        IngestOutcome::NeedsConfirmation { proposal, .. } => {
            present_version_proposal(shell, proposal);
        }
    }
}

/// Drop/upload dialog for a newly created Container.
pub fn present_ingest_dialog(shell: &Shell, space_id: &str) {
    let dialog = adw::Dialog::new();
    dialog.set_title("Add file to Container");
    dialog.set_content_width(420);

    let header = adw::HeaderBar::new();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let hint = gtk::Label::new(Some(
        "Drop a file here or choose a file. Identity is sha256 of the bytes. Filename is a candidate only.",
    ));
    hint.set_wrap(true);
    hint.set_xalign(0.0);
    body.append(&hint);

    let drop_label = gtk::Label::new(Some("Drop file to seal"));
    drop_label.add_css_class("dim-label");
    let drop_frame = gtk::Frame::new(None);
    drop_frame.set_child(Some(&drop_label));
    drop_frame.set_hexpand(true);
    drop_frame.set_vexpand(true);
    drop_frame.set_size_request(-1, 96);
    body.append(&drop_frame);

    let choose = gtk::Button::with_label("Choose file…");
    choose.add_css_class("suggested-action");
    body.append(&choose);

    view.set_content(Some(&body));
    dialog.set_child(Some(&view));

    let drop = gtk::DropTarget::new(
        gdk::FileList::static_type(),
        gdk::DragAction::COPY | gdk::DragAction::MOVE | gdk::DragAction::LINK,
    );
    let weak = shell.downgrade();
    let sid = space_id.to_string();
    let dlg = dialog.downgrade();
    drop.connect_drop(move |_, value, _, _| {
        let Ok(list) = value.get::<gdk::FileList>() else {
            return false;
        };
        let Some(s) = weak.upgrade() else {
            return false;
        };
        let mut handled = false;
        for file in list.files() {
            if let Some(path) = file.path() {
                ingest_and_surface(&s, &sid, &path);
                handled = true;
            }
        }
        if handled && let Some(d) = dlg.upgrade() {
            d.close();
        }
        handled
    });
    drop_frame.add_controller(drop);

    let weak = shell.downgrade();
    let sid = space_id.to_string();
    let dlg = dialog.downgrade();
    choose.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        if let Some(d) = dlg.upgrade() {
            d.close();
        }
        pick_file_and_ingest(&s, &sid);
    });

    dialog.present(Some(shell.window()));
}

fn pick_file_and_ingest(shell: &Shell, space_id: &str) {
    let chooser = gtk::FileDialog::builder()
        .title("Seal file into Container")
        .build();
    let weak = shell.downgrade();
    let sid = space_id.to_string();
    let win = shell.window().clone();
    chooser.open(Some(&win), gio::Cancellable::NONE, move |result| {
        let Some(s) = weak.upgrade() else { return };
        let Ok(file) = result else { return };
        let Some(path) = file.path() else { return };
        ingest_and_surface(&s, &sid, &path);
    });
}

/// Ingest one path and surface the verdict / proposal dialog.
pub fn ingest_and_surface(shell: &Shell, space_id: &str, path: &Path) {
    match ingest_path_into_space(shell, space_id, path) {
        Ok(outcome) => handle_outcome(shell, outcome),
        Err(e) => shell.toast(&format!("FMS ingest failed: {e}")),
    }
}

/// Ingest into the active Container (file drop on the page).
pub fn ingest_into_active(shell: &Shell, path: &Path) {
    let space_id = shell.browser().current_space_id().to_string();
    ingest_and_surface(shell, &space_id, path);
}

fn present_version_proposal(shell: &Shell, proposal: VersionProposal) {
    let heading = match proposal.classification {
        Classification::ExactAppend => "Exact append — link to file family?",
        Classification::FilenameCollision => "Filename collision — link to file family?",
        Classification::SameTextVariant => "Same text variant — link to file family?",
        _ => "Link to file family?",
    };
    let body = format!(
        "AREAD classified this as {}.\n\nNew seal: {}\nCandidate: {} ({})\n\nThe unique bytes are already stored. Linking to the existing family requires your confirmation.",
        proposal.classification.as_str(),
        proposal.sha256,
        proposal.candidate_filename,
        proposal.candidate_sha256
    );
    let dialog = adw::AlertDialog::new(Some(heading), Some(&body));
    dialog.add_response("separate", "Keep separate");
    dialog.add_response("link", "Link family");
    dialog.set_response_appearance("link", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("separate"));
    dialog.set_close_response("separate");
    let weak = shell.downgrade();
    dialog.connect_response(None, move |_, response| {
        let Some(s) = weak.upgrade() else { return };
        let store = match store() {
            Ok(st) => st,
            Err(e) => {
                s.toast(&format!("FMS store failed: {e}"));
                return;
            }
        };
        let result = if response == "link" {
            store.confirm_family_link(&proposal.container_id, &proposal.sha256)
        } else {
            store.decline_family_link(&proposal.container_id, &proposal.sha256)
        };
        match result {
            Ok(_) if response == "link" => s.toast("Family link confirmed"),
            Ok(_) => s.toast("Kept as a separate file family"),
            Err(e) => s.toast(&format!("Family decision failed: {e}")),
        }
    });
    dialog.present(Some(shell.window()));
}

/// Compatibility ingest used by older drop helpers. Requires a Container id
/// via the active space when called from the shell; path-only callers should
/// use [`ingest_path_into_space`].
pub async fn fms_ingest(path: &Path) -> Result<FmsPayload, FmsError> {
    if !path.exists() {
        return Err(FmsError::FileNotFound(path.to_path_buf()));
    }
    let bytes = std::fs::read(path)?;
    let sha256 = sha256_hex(&bytes);
    Ok(FmsPayload {
        path: path.to_path_buf(),
        sha256,
        size_bytes: bytes.len() as u64,
        mime: "application/octet-stream".into(),
        added_at: String::new(),
    })
}

/// Extract text content from a file based on its type.
pub async fn extract_file_content(path: &Path, mime: &str) -> Result<String, FmsError> {
    let bytes = tokio::fs::read(path).await?;

    match mime {
        "application/pdf" => extract_pdf_text(&bytes),
        "text/csv" => extract_csv_text(&bytes),
        "text/plain" | "text/markdown" | "application/json" | "text/yaml" | "application/xml" => {
            Ok(String::from_utf8_lossy(&bytes).to_string())
        }
        _ => Err(FmsError::FileUnreadable(format!(
            "Cannot extract content from MIME type: {mime}"
        ))),
    }
}

fn extract_pdf_text(bytes: &[u8]) -> Result<String, FmsError> {
    if bytes.starts_with(b"%PDF") {
        let page_count = bytes.windows(10).filter(|w| w == b"/Type/Page").count();
        Ok(format!(
            "[PDF with ~{} pages - full text extraction deferred to Phase 2]",
            page_count.max(1)
        ))
    } else {
        Err(FmsError::FileUnreadable(
            "Not a valid PDF file (missing %PDF header)".to_string(),
        ))
    }
}

fn extract_csv_text(bytes: &[u8]) -> Result<String, FmsError> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_reader(bytes);

    let mut output = String::new();

    if let Ok(headers) = reader.headers() {
        output.push_str("Headers: ");
        output.push_str(&headers.iter().collect::<Vec<_>>().join(", "));
        output.push('\n');
    }

    let mut row_count = 0;
    for record in reader.records().flatten() {
        if row_count < 10 {
            output.push_str(&record.iter().collect::<Vec<_>>().join(" | "));
            output.push('\n');
        }
        row_count += 1;
    }

    output.push_str(&format!("\n[CSV with {row_count} rows]"));
    Ok(output)
}

/// Detect file type from magic bytes (not just extension).
pub fn detect_file_type(bytes: &[u8]) -> Option<String> {
    infer::get(bytes).map(|kind| kind.mime_type().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use copper_asx_fms::FmsStore;
    use tempfile::TempDir;

    #[test]
    fn face_store_creates_container_and_seals_file() {
        let dir = TempDir::new().unwrap();
        let store = FmsStore::open(dir.path()).unwrap();
        store.create_container("FACE", "ledger_face", 1000).unwrap();
        let outcome = store.ingest_bytes("FACE", "a.txt", b"face-bytes").unwrap();
        match outcome {
            IngestOutcome::Sealed { sha256, .. } => {
                assert_eq!(store.reconstruct(&sha256).unwrap(), b"face-bytes");
            }
            other => panic!("expected Sealed, got {other:?}"),
        }
        let log = std::fs::read_to_string(store.activity_path()).unwrap();
        assert!(log.contains("container_created"));
        assert!(log.contains("seal_stored"));
    }
}
