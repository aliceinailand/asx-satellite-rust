//! Tab rename feature with undo/restore and persistent custom titles.
//!
//! Users can assign a custom display title to a tab that overrides the page's
//! `<title>` element. The custom title persists across navigation, reload, and
//! hibernation. Full undo history with smart display logic.
//!
//! Schema v5: adds custom_title (Option<String>) and title_history (Vec<String>)
//! to each Tab. Migration from v4 preserves all existing data with defaults.

use serde::{Deserialize, Serialize};
use copper_core::TabId;
use gtk4::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

use crate::shell::{GtkShell, Shell};

thread_local! {
    /// Per-tab rename state (custom title + undo history). Survives page title events.
    static RENAMES: RefCell<HashMap<String, TabRename>> = RefCell::new(HashMap::new());
}

/// Custom title state for a Tab.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TabRename {
    /// User's custom title for this tab (overrides page title).
    pub custom_title: Option<String>,

    /// History of previous titles for undo (oldest first).
    pub title_history: Vec<String>,

    /// Original page title at tab creation (for restore).
    pub original_title: String,
}

impl TabRename {
    /// Create a new TabRename state from an initial page title.
    pub fn new(initial_title: &str) -> Self {
        Self {
            custom_title: None,
            title_history: Vec::new(),
            original_title: initial_title.to_string(),
        }
    }

    /// Rename the tab to a new custom title.
    ///
    /// # Rules
    /// - Empty titles are rejected
    /// - Max 255 characters
    /// - Previous title is pushed to history (unless it's the same as custom_title)
    /// - Returns Err if title is invalid
    pub fn rename(&mut self, new_title: &str) -> Result<(), String> {
        // Validate
        if new_title.is_empty() {
            return Err("Title cannot be empty".to_string());
        }

        if new_title.len() > 255 {
            return Err("Title too long (max 255 chars)".to_string());
        }

        // Store current title in history (if different from new one)
        if let Some(old) = &self.custom_title {
            if old != new_title {
                self.title_history.push(old.clone());
            }
        }

        // Set new custom title
        self.custom_title = Some(new_title.to_string());

        // TODO: Append to ops ledger:
        // { action: "tab_renamed", from: old_title, to: new_title, ts: now() }

        Ok(())
    }

    /// Undo the last rename, reverting to the previous title in history.
    pub fn undo_rename(&mut self) {
        if let Some(previous) = self.title_history.pop() {
            self.custom_title = Some(previous);
        } else {
            // No more history → revert to None (original page title)
            self.custom_title = None;
        }

        // TODO: Append to ops ledger:
        // { action: "tab_rename_undone", ts: now() }
    }

    /// Restore the tab to its original title, clearing all custom titles and history.
    pub fn restore_original(&mut self) {
        self.custom_title = None;
        self.title_history.clear();

        // TODO: Append to ops ledger:
        // { action: "tab_title_restored_to_original", ts: now() }
    }

    /// Get the display title for this tab.
    ///
    /// Returns:
    /// 1. custom_title (if set)
    /// 2. page title (if custom_title is None)
    /// 3. "Untitled" (if both are empty)
    pub fn display_title(&self, page_title: &str) -> String {
        if let Some(custom) = &self.custom_title {
            custom.clone()
        } else if !page_title.is_empty() {
            page_title.to_string()
        } else {
            "Untitled".to_string()
        }
    }

    /// Check if this tab has an active custom title.
    pub fn has_custom_title(&self) -> bool {
        self.custom_title.is_some()
    }

    /// Get the undo history (for display/debugging).
    pub fn history(&self) -> &[String] {
        &self.title_history
    }
}

/// Schema v5 migration: convert v4 Tab to v5 Tab (with new fields).
///
/// # Migration
/// - custom_title: defaults to None (user has not renamed yet)
/// - title_history: defaults to empty Vec
/// - original_title: set to the existing page title from v4
pub fn migrate_v4_to_v5(old_tab: &serde_json::Value) -> serde_json::Value {
    let mut new_tab = old_tab.clone();

    // Extract the page title from v4
    let page_title = old_tab
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled")
        .to_string();

    // Add v5 fields with defaults
    new_tab["custom_title"] = serde_json::Value::Null;
    new_tab["title_history"] = serde_json::json!([]);
    new_tab["original_title"] = serde_json::Value::String(page_title);

    new_tab
}

/// Migrate entire snapshot from v4 to v5.
pub fn migrate_snapshot_v4_to_v5(snapshot: &serde_json::Value) -> serde_json::Value {
    let mut new_snapshot = snapshot.clone();

    // Update schema version
    new_snapshot["schema_version"] = serde_json::Value::Number(5.into());

    // Migrate all tabs
    if let Some(tabs) = snapshot
        .get("tabs")
        .and_then(|t| t.as_array())
    {
        let migrated_tabs: Vec<_> = tabs
            .iter()
            .map(migrate_v4_to_v5)
            .collect();
        new_snapshot["tabs"] = serde_json::json!(migrated_tabs);
    }

    new_snapshot
}

/// Show GTK4 rename dialog for a tab.
///
/// Called from the tab context menu → "Edit Title…"
pub fn show_rename_dialog(shell: &Shell, tab_id: &TabId) {
    let current = shell
        .browser()
        .tab(tab_id)
        .map(|t| t.title.clone())
        .unwrap_or_default();
    let prefill = RENAMES.with(|m| {
        m.borrow()
            .get(&tab_id.0)
            .and_then(|r| r.custom_title.clone())
            .unwrap_or(current.clone())
    });

    let dialog = adw::AlertDialog::new(
        Some("Edit Title"),
        Some("Custom title stays until you restore the page title."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("restore", "Restore Original");
    dialog.add_response("rename", "Rename");
    dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("rename"));
    dialog.set_close_response("cancel");

    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Tab title"));
    entry.set_text(&prefill);
    entry.select_region(0, -1);
    entry.set_activates_default(true);
    dialog.set_extra_child(Some(&entry));

    let weak = shell.downgrade();
    let tid = tab_id.clone();
    let page_title = current;
    dialog.connect_response(None, move |_, response| {
        let Some(s) = weak.upgrade() else { return };
        match response {
            "rename" => {
                let text = entry.text().trim().to_string();
                if text.is_empty() {
                    s.toast("Title cannot be empty");
                    return;
                }
                let ok = RENAMES.with(|m| {
                    let mut map = m.borrow_mut();
                    let state = map.entry(tid.0.clone()).or_insert_with(|| {
                        TabRename::new(&page_title)
                    });
                    if state.original_title.is_empty() {
                        state.original_title = page_title.clone();
                    }
                    state.rename(&text)
                });
                match ok {
                    Ok(()) => {
                        s.browser_mut().set_title(&tid, &text);
                        s.flush();
                        s.toast("Title updated");
                    }
                    Err(e) => s.toast(&e),
                }
            }
            "restore" => {
                RENAMES.with(|m| {
                    if let Some(state) = m.borrow_mut().get_mut(&tid.0) {
                        state.restore_original();
                    } else {
                        m.borrow_mut().remove(&tid.0);
                    }
                });
                let restore_to = if page_title.is_empty() {
                    "Untitled".to_string()
                } else {
                    page_title.clone()
                };
                s.browser_mut().set_title(&tid, &restore_to);
                s.flush();
                s.toast("Title restored");
            }
            _ => {}
        }
    });
    dialog.present(Some(shell.window()));
}

/// Re-apply a custom title after the page emits its own `<title>` (keeps rename sticky).
pub fn reapply_if_custom(shell: &Shell, tab_id: &TabId) {
    let custom = RENAMES.with(|m| {
        m.borrow()
            .get(&tab_id.0)
            .and_then(|r| r.custom_title.clone())
    });
    if let Some(title) = custom {
        let current = shell
            .browser()
            .tab(tab_id)
            .map(|t| t.title.clone())
            .unwrap_or_default();
        if current != title {
            shell.browser_mut().set_title(tab_id, &title);
            shell.flush();
        }
    }
}

/// Ctrl+Z on a tab row: revert to the previous custom title.
pub fn undo_title(shell: &Shell, tab_id: &TabId) {
    let page_title = shell
        .browser()
        .tab(tab_id)
        .map(|t| t.title.clone())
        .unwrap_or_default();
    let next = RENAMES.with(|m| {
        let mut map = m.borrow_mut();
        let state = map.get_mut(&tab_id.0)?;
        if !state.has_custom_title() && state.title_history.is_empty() {
            return None;
        }
        state.undo_rename();
        Some(if let Some(custom) = &state.custom_title {
            custom.clone()
        } else if !state.original_title.is_empty() {
            state.original_title.clone()
        } else {
            state.display_title(&page_title)
        })
    });
    let Some(title) = next else { return };
    shell.browser_mut().set_title(tab_id, &title);
    shell.flush();
    shell.toast("Title undone");
}

/// Drop rename state when a tab is closed.
pub fn forget(tab_id: &TabId) {
    RENAMES.with(|m| {
        m.borrow_mut().remove(&tab_id.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rename_basic() {
        let mut rename = TabRename::new("Original Page Title");
        assert!(rename.custom_title.is_none());

        let result = rename.rename("My Custom Title");
        assert!(result.is_ok());
        assert_eq!(rename.custom_title, Some("My Custom Title".to_string()));
    }

    #[test]
    fn test_rename_empty_title() {
        let mut rename = TabRename::new("Original");
        let result = rename.rename("");
        assert!(result.is_err());
        assert!(rename.custom_title.is_none());
    }

    #[test]
    fn test_rename_too_long() {
        let mut rename = TabRename::new("Original");
        let long_title = "a".repeat(300);
        let result = rename.rename(&long_title);
        assert!(result.is_err());
        assert!(rename.custom_title.is_none());
    }

    #[test]
    fn test_rename_max_length() {
        let mut rename = TabRename::new("Original");
        let max_title = "a".repeat(255);
        let result = rename.rename(&max_title);
        assert!(result.is_ok());
        assert_eq!(rename.custom_title, Some(max_title));
    }

    #[test]
    fn test_undo_rename_pops_history() {
        let mut rename = TabRename::new("Original");

        rename.rename("Title 1").unwrap();
        assert_eq!(rename.title_history.len(), 0); // First rename, no history

        rename.rename("Title 2").unwrap();
        assert_eq!(rename.title_history.len(), 1); // Second rename, one in history
        assert_eq!(rename.title_history[0], "Title 1");

        rename.undo_rename();
        assert_eq!(rename.custom_title, Some("Title 1".to_string()));
        assert_eq!(rename.title_history.len(), 0); // History was popped
    }

    #[test]
    fn test_undo_rename_empty_history() {
        let mut rename = TabRename::new("Original");
        rename.rename("Title 1").unwrap();

        rename.undo_rename();
        assert_eq!(rename.custom_title, None); // Reverts to None when history is empty
    }

    #[test]
    fn test_restore_original() {
        let mut rename = TabRename::new("Original");
        rename.rename("Title 1").unwrap();
        rename.rename("Title 2").unwrap();

        assert_eq!(rename.title_history.len(), 1);
        assert_eq!(rename.custom_title, Some("Title 2".to_string()));

        rename.restore_original();
        assert_eq!(rename.custom_title, None);
        assert_eq!(rename.title_history.len(), 0);
    }

    #[test]
    fn test_display_title_with_custom() {
        let mut rename = TabRename::new("Original Page");
        rename.rename("Custom Title").unwrap();

        let display = rename.display_title("New Page Title");
        assert_eq!(display, "Custom Title"); // Custom takes precedence
    }

    #[test]
    fn test_display_title_without_custom() {
        let rename = TabRename::new("Original Page");
        let display = rename.display_title("New Page Title");
        assert_eq!(display, "New Page Title"); // Falls back to page title
    }

    #[test]
    fn test_display_title_both_empty() {
        let rename = TabRename::new("");
        let display = rename.display_title("");
        assert_eq!(display, "Untitled"); // Final fallback
    }

    #[test]
    fn test_display_title_page_empty() {
        let rename = TabRename::new("Original");
        let display = rename.display_title("");
        // page_title is empty, custom_title is None, so falls back to "Untitled"
        assert_eq!(display, "Untitled");
    }

    #[test]
    fn test_has_custom_title() {
        let mut rename = TabRename::new("Original");
        assert!(!rename.has_custom_title());

        rename.rename("Custom").unwrap();
        assert!(rename.has_custom_title());

        rename.restore_original();
        assert!(!rename.has_custom_title());
    }

    #[test]
    fn test_history_access() {
        let mut rename = TabRename::new("Original");
        rename.rename("Title 1").unwrap();
        rename.rename("Title 2").unwrap();
        rename.rename("Title 3").unwrap();

        let history = rename.history();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0], "Title 1");
        assert_eq!(history[1], "Title 2");
    }

    #[test]
    fn test_migrate_v4_to_v5_single_tab() {
        let old_tab = serde_json::json!({
            "url": "https://example.com",
            "title": "Example Page"
        });

        let new_tab = migrate_v4_to_v5(&old_tab);

        assert_eq!(new_tab.get("url"), old_tab.get("url"));
        assert_eq!(new_tab.get("title"), old_tab.get("title"));
        assert_eq!(new_tab.get("custom_title"), Some(&serde_json::Value::Null));
        assert_eq!(new_tab.get("title_history"), Some(&serde_json::json!([])));
        assert_eq!(
            new_tab.get("original_title"),
            Some(&serde_json::Value::String("Example Page".to_string()))
        );
    }

    #[test]
    fn test_migrate_v4_to_v5_snapshot() {
        let old_snapshot = serde_json::json!({
            "schema_version": 4,
            "tabs": [
                {"url": "https://example.com", "title": "Example"},
                {"url": "https://github.com", "title": "GitHub"}
            ]
        });

        let new_snapshot = migrate_snapshot_v4_to_v5(&old_snapshot);

        assert_eq!(
            new_snapshot.get("schema_version"),
            Some(&serde_json::Value::Number(5.into()))
        );

        let tabs = new_snapshot
            .get("tabs")
            .and_then(|t| t.as_array())
            .expect("tabs array");

        assert_eq!(tabs.len(), 2);
        for tab in tabs {
            assert_eq!(tab.get("custom_title"), Some(&serde_json::Value::Null));
            assert_eq!(tab.get("title_history"), Some(&serde_json::json!([])));
            assert!(tab.get("original_title").is_some());
        }
    }

    #[test]
    fn test_rename_same_title() {
        let mut rename = TabRename::new("Original");
        rename.rename("Title 1").unwrap();

        // Rename to the same title again
        rename.rename("Title 1").unwrap();

        // History should NOT contain duplicate "Title 1"
        // (we check if old == new_title before pushing)
        assert_eq!(rename.title_history.len(), 0); // No duplicate pushed
    }

    #[test]
    fn test_rename_multiple_times_builds_history() {
        let mut rename = TabRename::new("Original");

        rename.rename("Title 1").unwrap();
        assert_eq!(rename.title_history.len(), 0); // First rename

        rename.rename("Title 2").unwrap();
        assert_eq!(rename.title_history.len(), 1); // "Title 1" pushed

        rename.rename("Title 3").unwrap();
        assert_eq!(rename.title_history.len(), 2); // "Title 2" pushed

        assert_eq!(rename.title_history, vec!["Title 1", "Title 2"]);
    }

    #[test]
    fn test_undo_all_the_way_back() {
        let mut rename = TabRename::new("Original");
        rename.rename("Title 1").unwrap();
        rename.rename("Title 2").unwrap();
        rename.rename("Title 3").unwrap();

        rename.undo_rename(); // → Title 2
        assert_eq!(rename.custom_title, Some("Title 2".to_string()));

        rename.undo_rename(); // → Title 1
        assert_eq!(rename.custom_title, Some("Title 1".to_string()));

        rename.undo_rename(); // → None (no more history)
        assert_eq!(rename.custom_title, None);

        rename.undo_rename(); // → still None (can't undo further)
        assert_eq!(rename.custom_title, None);
    }
}
