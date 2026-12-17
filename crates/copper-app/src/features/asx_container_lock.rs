//! Container password lock — write guardrail (`chmod 444` analogue).
//!
//! View / open existing tabs: OK. Blocked while locked: new tabs in the
//! container, delete container, rename, move tabs in/out, FMS seals into it.
//! Password stored as argon2id hash + salt on [`Space::lock`]; hint plaintext.
//! Session unlock is in-memory only (cleared on restart).

use crate::shell::{GtkShell, Shell};
use argon2::{Algorithm, Argon2, Params, Version};
use copper_core::session::{Space, SpaceLock};
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use rand::RngCore;
use std::collections::HashSet;
use std::sync::Mutex;

static SESSION_UNLOCKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Foot / edit chrome — distinct from profile isolate (`changes-prevent-symbolic`)
/// and Incognito (`face-cool-symbolic`).
pub const ICON_LOCKED: &str = "system-lock-screen-symbolic";
/// Password set but unlocked this session.
pub const ICON_UNLOCKED_SESSION: &str = "unlock-keyhole-symbolic";

/// Icon for container password lock control.
pub fn chrome_icon_name(has_password: bool, write_locked: bool) -> &'static str {
    if has_password && !write_locked {
        ICON_UNLOCKED_SESSION
    } else {
        ICON_LOCKED
    }
}

fn unlocked_set() -> std::sync::MutexGuard<'static, Option<HashSet<String>>> {
    SESSION_UNLOCKED.lock().unwrap_or_else(|e| e.into_inner())
}

fn session_is_unlocked(id: &str) -> bool {
    unlocked_set()
        .as_ref()
        .is_some_and(|s| s.contains(id))
}

fn session_unlock(id: &str) {
    let mut g = unlocked_set();
    g.get_or_insert_with(HashSet::new).insert(id.to_string());
}

fn session_relock(id: &str) {
    if let Some(s) = unlocked_set().as_mut() {
        s.remove(id);
    }
}

/// True when the container has a password and this process has not unlocked it.
pub fn is_write_locked(shell: &Shell, space_id: &str) -> bool {
    let Some(sp) = shell.browser().space(space_id).cloned() else {
        return false;
    };
    sp.has_password_lock() && !session_is_unlocked(space_id)
}

/// Current container write-locked?
pub fn current_write_locked(shell: &Shell) -> bool {
    is_write_locked(shell, shell.browser().current_space_id())
}

/// Toast + return true when a write should be refused.
pub fn refuse_if_locked(shell: &Shell, space_id: &str, action: &str) -> bool {
    if !is_write_locked(shell, space_id) {
        return false;
    }
    let name = shell
        .browser()
        .space(space_id)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "Container".into());
    shell.toast(&format!(
        "“{name}” is locked — unlock to {action}"
    ));
    true
}

/// Refuse if the current container is locked.
pub fn refuse_current(shell: &Shell, action: &str) -> bool {
    refuse_if_locked(shell, shell.browser().current_space_id(), action)
}

fn hash_password(password: &str, salt: &[u8; 16]) -> Result<[u8; 32], String> {
    let params = Params::new(19_456, 2, 1, Some(32)).map_err(|e| e.to_string())?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = [0u8; 32];
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut out)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

fn hex_encode(bytes: &[u8]) -> String {
    hex::encode(bytes)
}

fn hex_decode_16(s: &str) -> Option<[u8; 16]> {
    let v = hex::decode(s).ok()?;
    if v.len() != 16 {
        return None;
    }
    let mut a = [0u8; 16];
    a.copy_from_slice(&v);
    Some(a)
}

fn hex_decode_32(s: &str) -> Option<[u8; 32]> {
    let v = hex::decode(s).ok()?;
    if v.len() != 32 {
        return None;
    }
    let mut a = [0u8; 32];
    a.copy_from_slice(&v);
    Some(a)
}

fn verify_password(password: &str, lock: &SpaceLock) -> bool {
    let Some(salt) = hex_decode_16(&lock.salt) else {
        return false;
    };
    let Some(expected) = hex_decode_32(&lock.hash) else {
        return false;
    };
    match hash_password(password, &salt) {
        Ok(got) => {
            // Constant-time-ish compare
            got.iter().zip(expected.iter()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
        }
        Err(_) => false,
    }
}

fn make_lock(password: &str, hint: Option<String>) -> Result<SpaceLock, String> {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let hash = hash_password(password, &salt)?;
    let hint = hint
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty());
    Ok(SpaceLock {
        salt: hex_encode(&salt),
        hash: hex_encode(&hash),
        hint,
        set_at: chrono::Utc::now().to_rfc3339(),
    })
}

fn persist_lock(shell: &Shell, space_id: &str, lock: Option<SpaceLock>) {
    shell.with_browser(|b| {
        b.update_space(space_id, |s| s.lock = lock);
    });
    refresh_chrome(shell);
}

fn refresh_chrome(shell: &Shell) {
    shell
        .ui()
        .refresh(shell, &crate::window::Refresh::spaces());
}

/// Open the password dialog for a container (from editor or header lock).
pub fn open_password_dialog(shell: &Shell, space_id: &str) {
    let Some(space) = shell.browser().space(space_id).cloned() else {
        return;
    };
    present_password_dialog(shell, &space);
}

fn present_password_dialog(shell: &Shell, space: &Space) {
    let has_lock = space.has_password_lock();
    let unlocked = session_is_unlocked(&space.id);
    // When password set and already session-unlocked, treat as unlock flow
    // for re-lock? Spec: Unlock when locked. If session-unlocked, show Set
    // path isn't right — show Unlock/Remove still, Unlock is no-op toast.
    let dialog = adw::Dialog::new();
    dialog.set_title(&format!("Password for Container: {}", space.name));
    dialog.set_content_width(400);

    let header = adw::HeaderBar::new();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);

    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();

    let entry = adw::PasswordEntryRow::new();
    entry.set_title("Password");
    group.add(&entry);

    let hint_row = adw::ActionRow::new();
    hint_row.set_title("Hint");
    let hint_q = gtk::Button::from_icon_name("dialog-question-symbolic");
    hint_q.add_css_class("flat");
    hint_q.add_css_class("circular");
    hint_q.set_valign(gtk::Align::Center);
    if let Some(h) = space.lock.as_ref().and_then(|l| l.hint.as_deref()) {
        hint_q.set_tooltip_text(Some(h));
        hint_q.set_visible(true);
        hint_row.set_subtitle("(hover ? for hint)");
    } else {
        hint_q.set_visible(false);
        hint_row.set_visible(false);
    }
    hint_row.add_suffix(&hint_q);
    group.add(&hint_row);
    page.add(&group);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.set_margin_top(12);
    buttons.set_margin_bottom(12);
    buttons.set_margin_end(12);
    buttons.set_margin_start(12);

    let cancel = gtk::Button::with_label("Cancel");
    cancel.add_css_class("flat");
    buttons.append(&cancel);

    let remove = gtk::Button::with_label("Remove");
    remove.add_css_class("destructive-action");
    remove.set_visible(has_lock);
    buttons.append(&remove);

    let primary = gtk::Button::with_label(if has_lock { "Unlock" } else { "Set" });
    primary.add_css_class("suggested-action");
    buttons.append(&primary);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&page);
    content.append(&buttons);
    view.set_content(Some(&content));
    dialog.set_child(Some(&view));

    let weak = shell.downgrade();
    let sid = space.id.clone();
    let dlg = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(d) = dlg.upgrade() {
            d.close();
        }
    });

    let weak_r = shell.downgrade();
    let sid_r = space.id.clone();
    let dlg_r = dialog.downgrade();
    let entry_r = entry.clone();
    let lock_r = space.lock.clone();
    remove.connect_clicked(move |_| {
        let Some(s) = weak_r.upgrade() else { return };
        let pw = entry_r.text().to_string();
        let Some(lock) = lock_r.as_ref() else { return };
        if !verify_password(&pw, lock) {
            s.toast("Wrong password");
            return;
        }
        if let Some(d) = dlg_r.upgrade() {
            d.close();
        }
        confirm_remove(&s, &sid_r);
    });

    let weak_p = shell.downgrade();
    let sid_p = space.id.clone();
    let dlg_p = dialog.downgrade();
    let entry_p = entry.clone();
    let lock_p = space.lock.clone();
    let name_p = space.name.clone();
    primary.connect_clicked(move |_| {
        let Some(s) = weak_p.upgrade() else { return };
        let pw = entry_p.text().to_string();
        if pw.is_empty() {
            s.toast("Enter a password");
            return;
        }
        if let Some(lock) = lock_p.as_ref() {
            // Unlock path
            if !verify_password(&pw, lock) {
                s.toast("Wrong password");
                return;
            }
            if let Some(d) = dlg_p.upgrade() {
                d.close();
            }
            if session_is_unlocked(&sid_p) {
                s.toast(&format!("“{name_p}” is already unlocked"));
            } else {
                session_unlock(&sid_p);
                s.toast(&format!("“{name_p}” unlocked for this session"));
                refresh_chrome(&s);
            }
            return;
        }
        // Set path — confirm first
        if let Some(d) = dlg_p.upgrade() {
            d.close();
        }
        confirm_set(&s, &sid_p, &name_p, &pw);
    });

    // Enter in password field activates primary.
    let primary_act = primary.clone();
    entry.connect_entry_activated(move |_| {
        primary_act.emit_clicked();
    });

    // If already unlocked and has lock, still show dialog (Remove / re-check).
    let _ = unlocked;
    let _ = weak;
    let _ = sid;

    dialog.present(Some(shell.window()));
}

fn confirm_set(shell: &Shell, space_id: &str, name: &str, password: &str) {
    let dialog = adw::AlertDialog::new(
        Some("Are you sure you want to set this password?"),
        Some(&format!(
            "“{name}” will be write-locked: no new tabs, rename, move, or remove until unlocked."
        )),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("yes", "Yes");
    dialog.set_response_appearance("yes", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("yes"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    let sid = space_id.to_string();
    let name = name.to_string();
    let pw = password.to_string();
    dialog.connect_response(None, move |_, r| {
        let Some(s) = weak.upgrade() else { return };
        if r == "cancel" {
            // Back to password screen
            open_password_dialog(&s, &sid);
            return;
        }
        if r != "yes" {
            return;
        }
        ask_hint(&s, &sid, &name, &pw);
    });
    dialog.present(Some(shell.window()));
}

fn ask_hint(shell: &Shell, space_id: &str, name: &str, password: &str) {
    let dialog = adw::AlertDialog::new(
        Some("Do you want to set a hint?"),
        Some("A hint helps you remember this Container's password. It is stored in plain text on this machine."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("ok", "OK");
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    let sid = space_id.to_string();
    let name = name.to_string();
    let pw = password.to_string();
    dialog.connect_response(None, move |_, r| {
        let Some(s) = weak.upgrade() else { return };
        if r == "ok" {
            hint_entry_dialog(&s, &sid, &name, &pw);
            return;
        }
        // Cancel: save password without hint and close
        match make_lock(&pw, None) {
            Ok(lock) => {
                persist_lock(&s, &sid, Some(lock));
                session_relock(&sid);
                s.toast(&format!("“{name}” is locked"));
            }
            Err(e) => s.toast(&format!("Could not set password: {e}")),
        }
    });
    dialog.present(Some(shell.window()));
}

fn hint_entry_dialog(shell: &Shell, space_id: &str, name: &str, password: &str) {
    let dialog = adw::AlertDialog::new(
        Some("Set a hint"),
        Some("Set a hint to help you remind you of your password for this Container."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("save", "Save");
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");

    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Hint (optional)"));
    entry.set_hexpand(true);
    dialog.set_extra_child(Some(&entry));

    let weak = shell.downgrade();
    let sid = space_id.to_string();
    let name = name.to_string();
    let pw = password.to_string();
    dialog.connect_response(None, move |_, r| {
        let Some(s) = weak.upgrade() else { return };
        let hint = if r == "save" {
            Some(entry.text().to_string())
        } else {
            None
        };
        match make_lock(&pw, hint) {
            Ok(lock) => {
                persist_lock(&s, &sid, Some(lock));
                session_relock(&sid);
                s.toast(&format!("“{name}” is locked"));
            }
            Err(e) => s.toast(&format!("Could not set password: {e}")),
        }
    });
    dialog.present(Some(shell.window()));
}

fn confirm_remove(shell: &Shell, space_id: &str) {
    let name = shell
        .browser()
        .space(space_id)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "Container".into());
    let dialog = adw::AlertDialog::new(
        Some("Remove password lock?"),
        Some(&format!(
            "“{name}” will no longer be write-protected."
        )),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("remove", "Remove");
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    let sid = space_id.to_string();
    dialog.connect_response(None, move |_, r| {
        if r != "remove" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        persist_lock(&s, &sid, None);
        session_relock(&sid);
        s.toast("Password lock removed");
    });
    dialog.present(Some(shell.window()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_round_trip() {
        let lock = make_lock("correct horse battery", Some("four words".into())).unwrap();
        assert!(verify_password("correct horse battery", &lock));
        assert!(!verify_password("wrong", &lock));
        assert_eq!(lock.hint.as_deref(), Some("four words"));
        assert!(!lock.salt.is_empty());
        assert!(!lock.hash.is_empty());
        assert!(!lock.set_at.is_empty());
    }

    #[test]
    fn empty_hint_stripped() {
        let lock = make_lock("pw", Some("   ".into())).unwrap();
        assert!(lock.hint.is_none());
    }

    #[test]
    fn lock_chrome_icons_are_distinct_from_profile_isolate() {
        assert_eq!(ICON_LOCKED, "system-lock-screen-symbolic");
        assert_eq!(ICON_UNLOCKED_SESSION, "unlock-keyhole-symbolic");
        assert_ne!(ICON_LOCKED, "changes-prevent-symbolic");
        assert_eq!(chrome_icon_name(false, false), ICON_LOCKED);
        assert_eq!(chrome_icon_name(true, true), ICON_LOCKED);
        assert_eq!(chrome_icon_name(true, false), ICON_UNLOCKED_SESSION);
    }
}
