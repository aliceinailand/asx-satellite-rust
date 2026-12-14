# Wave 2: Hibernation, DnD, Wiring Integration Spec

**Status:** Ready for Agent C (single writer, after Wave 1 merges)

---

## 1. Power State Machine (src/features/power_state.rs)

### TabPowerState Enum

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabPowerState {
    Active,
    Throttled,
    Hibernated,
}

pub struct TabPowerMachine {
    tab_index: usize,
    state: TabPowerState,
    last_activity: SystemTime,
    idle_timer: Option<glib::source::SourceId>,
    pinned: bool,
}
```

### State Transitions

| From | To | Trigger | Action | Delay |
|------|----|---------|---------|-|
| Active | Throttled | 60s inactivity | Reduce background work, delay timers | 60s |
| Throttled | Hibernated | 300s total inactivity + no audio | Save WebView state → destroy WebView | 300s (from Active) |
| Hibernated | Active | User clicks tab | Restore WebView from saved state | Immediate |

### Implementation: Per-Tab Idle Timer

```rust
impl TabPowerMachine {
    pub fn on_activity(&mut self) {
        self.last_activity = SystemTime::now();
        // Restart the idle timer
        if let Some(source) = self.idle_timer.take() {
            glib::source::source_remove(source);
        }
        self.arm_timer_60s();
    }

    fn arm_timer_60s(&mut self) {
        let tab_index = self.tab_index;
        self.idle_timer = Some(glib::timeout_add_local_once(Duration::from_secs(60), move || {
            on_60s_idle(tab_index);
        }));
    }

    fn arm_timer_300s(&mut self) {
        let tab_index = self.tab_index;
        self.idle_timer = Some(glib::timeout_add_local_once(Duration::from_secs(300), move || {
            on_300s_idle(tab_index);
        }));
    }

    fn on_60s_idle(&mut self) {
        // Transition: Active → Throttled
        self.state = TabPowerState::Throttled;
        self.set_backgrounded(true);  // Hint to WebKit: reduce background work
        self.arm_timer_300s();  // Arm for the 300s hibernate transition
        self.ops_ledger.append(Op {
            ts: SystemTime::now(),
            action: "power_state_changed",
            details: json!({"from": "Active", "to": "Throttled"}),
            actor: "system",
        });
    }

    fn on_300s_idle(&mut self) {
        // Transition: Throttled/Active → Hibernated
        // But first: check exclusions

        if self.should_hibernate() {
            self.state = TabPowerState::Hibernated;
            self.hibernate_tab();
            self.ops_ledger.append(Op {
                ts: SystemTime::now(),
                action: "power_state_changed",
                details: json!({"from": "Throttled", "to": "Hibernated"}),
                actor: "system",
            });
        } else {
            // Audio playing, loading, or pinned: snooze for another 60s
            self.arm_timer_60s();
        }
    }

    fn should_hibernate(&self) -> bool {
        // Don't hibernate if:
        if self.pinned {
            return false;  // User pinned this tab
        }
        if self.is_loading {
            return false;  // Page is still loading
        }
        if let Some(webview) = &self.webview {
            if webview.is_playing_audio() {
                return false;  // Audio or TTS active
            }
        }
        true  // Safe to hibernate
    }
}
```

### WebView Persistence: Save Before Destroy

```rust
fn hibernate_tab(&mut self) {
    let webview = match self.webview.take() {
        Some(wv) => wv,
        None => return,  // Already destroyed
    };

    // 1. Save session state
    if let Some(session_state) = webview.session_state() {
        let bytes = session_state.serialize();
        let path = self.session_state_path();  // ~/.local/share/asx-satellite/tab_{index}.state
        if let Err(e) = std::fs::write(&path, bytes.as_slice()) {
            eprintln!("[Hibernation] Cannot save session: {e}");
            // Fallback: at least we have the URL in the ops ledger
        }
    }

    // 2. Destroy the WebView (frees WebProcess, GL context, DMA buffers)
    webview.dispose();

    // 3. Replace with placeholder in UI
    let placeholder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    placeholder.set_size_request(100, 100);
    // Optional: show cached thumbnail or spinner
    replace_tab_content(&placeholder);

    self.state = TabPowerState::Hibernated;
}
```

### WebView Restore: Load From Saved State

```rust
fn wake_tab(&mut self) {
    let url = self.url.clone();
    let path = self.session_state_path();

    // 1. Create new WebView
    let webview = webkit::WebView::new();

    // 2. Try to restore session state
    match std::fs::read(&path) {
        Ok(bytes) => {
            let gbytes = glib::Bytes::from_owned(bytes);
            if let Some(state) = WebViewSessionState::new(&gbytes) {
                webview.restore_session_state(&state);
                // Cleaned up: remove the state file (it's been restored)
                let _ = std::fs::remove_file(&path);
            } else {
                // Format mismatch (WebKit version changed): fallback to URL
                eprintln!("[Hibernation] Session state format mismatch. Loading from URL.");
                webview.load_uri(&url);
            }
        }
        Err(_) => {
            // File not found (first time, or deleted): load from URL
            webview.load_uri(&url);
        }
    }

    // 3. Replace placeholder with new WebView
    replace_tab_content(&webview);

    // 4. Update state and restart idle timer
    self.webview = Some(webview);
    self.state = TabPowerState::Active;
    self.last_activity = SystemTime::now();
    self.on_activity();  // Arm 60s timer

    self.ops_ledger.append(Op {
        ts: SystemTime::now(),
        action: "power_state_changed",
        details: json!({"from": "Hibernated", "to": "Active"}),
        actor: "user",
    });
}
```

---

## 2. Drop Targets (src/features/dnd.rs)

Three `DropTarget` instances, each with different handlers.

### DropTarget 1: WebView (Existing — Pass-Through)

```rust
// From asx_file_drop.rs — no changes needed
// Files drop on the WebView → inject via __asxFileDrop bridge
```

### DropTarget 2: File Panel (Container Ingest)

```rust
fn setup_file_panel_drop(file_panel: &gtk::Box, fms: &Arc<Mutex<Fms>>) {
    let drop = gtk::DropTarget::new(
        gdk::FileList::static_type(),
        gdk::DragAction::COPY | gdk::DragAction::LINK,
    );

    let fms_clone = fms.clone();
    drop.connect_drop(move |_target, value, _x, _y| {
        let Ok(list) = value.get::<gdk::FileList>() else {
            return false;
        };

        let files = list.files();
        if files.is_empty() {
            return false;
        }

        for file in files {
            let Some(path) = file.path() else { continue; };

            // Validate: extension whitelist
            if !is_accepted_extension(&path) {
                shell.toast(&format!("Not accepted: {}", path.display()));
                continue;
            }

            // FMS ingest (async)
            let fms_clone2 = fms_clone.clone();
            glib::spawn_future_local(async move {
                match fms_ingest(&path).await {
                    Ok(payload) => {
                        let mut fms = fms_clone2.lock().unwrap();
                        fms.index.insert(payload.sha256.clone(), payload);
                        // Refresh file panel UI
                    }
                    Err(e) => {
                        eprintln!("[FMS] Ingest failed: {e}");
                    }
                }
            });
        }
        true
    });

    file_panel.add_controller(drop);
}

fn is_accepted_extension(path: &Path) -> bool {
    const ACCEPTED: &[&str] = &[
        "jpg", "jpeg", "png", "gif", "svg", "webp", "bmp", "tiff",
        "pdf", "docx", "doc", "odt", "rtf",
        "txt", "md", "rst", "org", "json", "jsonl", "yaml", "yml",
        "toml", "xml", "csv", "tsv",
        "xlsx", "xls", "ods",
        "zip", "tar", "gz",
        "html", "htm",
    ];

    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .map(|e| ACCEPTED.contains(&e.as_str()))
        .unwrap_or(false)
}
```

### DropTarget 3: Fallback (Other Surfaces)

```rust
// If user drags to empty area or other non-interactive zone:
// Route to WebView (inject via __asxFileDrop) or File Panel (FMS ingest)
// depending on where the pointer is
```

---

## 3. column.rs Integration

### Wiring Order

1. **On tab creation:** instantiate `TabPowerMachine`, arm idle timer
2. **On tab activity:** call `power_machine.on_activity()` (reset timer)
3. **On tab click (hibernated):** call `power_machine.wake_tab()`
4. **On tab close:** cleanup timer (`glib::source_remove`)
5. **On tab rename:** call `tab.rename()`, refresh UI label
6. **On right-click:** show AdwDialog for rename + undo + restore buttons
7. **On file drop:** DropTarget handlers (already wired via `add_controller()`)

### Pseudo-Code for column.rs Changes

```rust
// In TabColumnItem::new()
let power_machine = TabPowerMachine::new(tab_index, Shell::default());
let power_machine_clone = power_machine.clone();

// Arm on creation
power_machine.on_activity();

// Connect signals for activity
webview.connect_load_started(move |_| {
    power_machine_clone.on_activity();
});
webview.connect_notify_uri(move |_| {
    power_machine_clone.on_activity();
});
webview.connect_key_press_event(move |_| {
    power_machine_clone.on_activity();
    gtk::Inhibit(false)
});

// On tab click (if hibernated, wake)
row.connect_activate(move |_| {
    if power_machine.state() == TabPowerState::Hibernated {
        power_machine.wake_tab();
    }
    power_machine.on_activity();
});

// On right-click: show rename dialog
row.connect_button_press_event(move |_, event| {
    if event.button() == gtk::gdk::BUTTON_SECONDARY {
        show_rename_dialog(&tab, &shell);
    }
    gtk::Inhibit(false)
});

// Setup drop targets (from dnd.rs)
setup_file_panel_drop(&file_panel, &fms);
setup_webview_drop(webview);  // Already done by asx_file_drop.rs

// Update tab label to show custom title
let label = gtk::Label::new(Some(&tab.display_title()));
row.set_title_widget(Some(&label));
```

### Rename Dialog (AdwDialog, in column.rs or separate module)

```rust
fn show_rename_dialog(tab: &mut Tab, shell: &Shell) {
    let dialog = adw::AlertDialog::new();
    dialog.set_heading(Some("Rename Tab"));

    let entry = gtk::Entry::new();
    entry.set_text(&tab.display_title());
    entry.connect_activate(move |_| {
        // User pressed Enter
    });

    dialog.set_body(&entry);
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("restore", "Restore Original");
    dialog.add_response("undo", "Undo");
    dialog.add_response("ok", "Rename");
    dialog.set_default_response(Some("ok"));

    dialog.connect_response(move |_dialog, response| {
        match response {
            "ok" => {
                let new_title = entry.text().to_string();
                tab.rename(&new_title).ok();
                shell.ops_ledger.append(/* ... */);
                // Refresh UI
            }
            "restore" => {
                tab.restore_original();
                // Refresh UI
            }
            "undo" => {
                tab.undo_rename();
                // Refresh UI
            }
            _ => {}  // Cancel
        }
    });

    dialog.present(Some(shell.window));
}
```

---

## 4. Cargo.toml Changes

After Wave 1 passes `cargo check`:

```toml
[dependencies]
sha2 = "0.10"       # For FMS SHA-256
hex = "0.4"         # For hex encoding
# ... rest unchanged
```

---

## 5. Validation Checklist

- [ ] All Wave 1 agents finish and merge
- [ ] `cargo check` passes
- [ ] Add `sha2`, `hex` to Cargo.toml
- [ ] `cargo build --release` succeeds
- [ ] `cargo test` — all tests pass (72 existing + new tests from Wave 1 + 2)
- [ ] Binary size < 30 MB
- [ ] Manual testing: 60s idle → Throttled, 300s idle → Hibernated
- [ ] Manual testing: Hibernate tab, click to wake → page restores
- [ ] Manual testing: Drag file to FMS panel → ingest works
- [ ] Manual testing: Right-click tab → rename dialog appears
- [ ] All ops ledger entries appear
- [ ] Commit: "Phase 4: hibernation + FMS + tab rename + wiring"

---

**Ready for Agent C.** No dependencies on each other. Pure integration work.
