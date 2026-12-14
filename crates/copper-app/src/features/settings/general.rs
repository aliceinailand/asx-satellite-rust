//! Settings › General (Mac: `Settings.swift` `general`, `downloads`):
//! ASX as the default browser and its appearance, the search engine, the
//! download folder.

use super::{button, combo, group, line, segmented, switch};
use crate::shell::GtkShell;
use crate::shell::Shell;
// GtkShell::ui for omnibox placeholder refresh after search-engine changes.
use copper_core::address::ENGINES;
use copper_core::settings::{keys, Look};
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::path::PathBuf;

/// The desktop entry other apps' links go to.
pub fn desktop_id() -> String {
    format!("{}.desktop", crate::APP_ID)
}

/// Running inside a Flatpak sandbox.
pub fn flatpak() -> bool {
    std::env::var_os("FLATPAK_ID").is_some_and(|v| !v.is_empty())
}

pub fn page(shell: &Shell) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let here = group(Some("ASX on this computer"));
    let default = line("Open links from other apps", "Checking");
    let make = button("Make default", true);
    make.set_visible(false);
    let tick = gtk::Image::from_icon_name("object-select-symbolic");
    tick.set_visible(false);
    default.add_suffix(&tick);
    default.add_suffix(&make);
    here.add(&default);
    // Mac: General › ASX on this Mac › Appearance (ASX#115; was its own page).
    let look = line(
        "Appearance",
        "Light, dark, or whatever the system is doing — pages follow it too",
    );
    let at = match shell.look() {
        Look::Light => 0,
        Look::Dark => 1,
        Look::System => 2,
    };
    look.add_suffix(&segmented(
        shell,
        &["Light", "Dark", "System"],
        at,
        |s, i| {
            s.set_look(match i {
                1 => Look::Dark,
                2 => Look::System,
                _ => Look::Light,
            })
        },
    ));
    here.add(&look);
    // Launch splash: Three.js orbit by default; off → brand still image.
    let anim_on = shell.settings().bool_or(keys::SPLASH_ANIMATION, true);
    here.add(&switch(
        shell,
        "Launch animation",
        "Orbit splash on startup. Off shows a still image (also used when WebGL is unavailable).",
        anim_on,
        |s, on| {
            s.update_settings(|st| st.set(keys::SPLASH_ANIMATION, on));
        },
    ));
    // WebKit/enchant spellcheck in <input>/<textarea>/contenteditable only.
    let spell_on = shell.settings().autocorrect();
    here.add(&switch(
        shell,
        "Spell Check",
        "Underline misspellings in form fields (offline dictionary). Requires hunspell-en-us.",
        spell_on,
        |s, on| {
            s.update_settings(|st| st.set(keys::AUTOCORRECT, on));
            apply_spell_checking(s);
        },
    ));
    let voices = crate::features::asx_tts::voice_options();
    let voice_labels: Vec<String> = voices.iter().map(|v| v.label.clone()).collect();
    let voice_ids: Vec<String> = voices.iter().map(|v| v.id.clone()).collect();
    let current_voice = crate::features::asx_tts::selected_voice_id(shell);
    let voice_at = voice_ids
        .iter()
        .position(|id| id == &current_voice)
        .unwrap_or(0);
    let label_refs: Vec<&str> = voice_labels.iter().map(|s| s.as_str()).collect();
    let ids_for_cb = voice_ids.clone();
    here.add(&combo(
        shell,
        "Read to Me voice",
        "Piper neural voices. Default is Cori (British English, female). Choosing an uninstalled voice downloads it (~60 MB).",
        &label_refs,
        voice_at,
        move |s, i| {
            if let Some(id) = ids_for_cb.get(i) {
                crate::features::asx_tts::set_voice(s, id);
            }
        },
    ));
    let speed_labels: Vec<&str> = crate::features::asx_tts::SPEED_OPTIONS
        .iter()
        .map(|(_, label)| *label)
        .collect();
    let current_speed = crate::features::asx_tts::selected_speed(shell);
    let speed_at = crate::features::asx_tts::SPEED_OPTIONS
        .iter()
        .position(|(v, _)| (*v - current_speed).abs() < 0.01)
        .unwrap_or(3); // 1.25× Default
    here.add(&combo(
        shell,
        "Read to Me speed",
        "Speaking rate for Piper, espeak-ng, and Speech Dispatcher. Takes effect on the next Read to Me.",
        &speed_labels,
        speed_at,
        move |s, i| {
            if let Some((speed, _)) = crate::features::asx_tts::SPEED_OPTIONS.get(i) {
                crate::features::asx_tts::set_speed(s, *speed);
            }
        },
    ));
    let tts_resume = shell.settings().bool_or(keys::TTS_RESUME_AFTER_PAUSE, true);
    here.add(&switch(
        shell,
        "Resume after pause",
        "Read to Me: after pause, continue from where you stopped. Off always restarts from the start. Left-click toggles play/pause; right-click stops. No selection → whole page; selection → that text only.",
        tts_resume,
        |s, on| {
            s.update_settings(|st| st.set(keys::TTS_RESUME_AFTER_PAUSE, on));
        },
    ));
    let single = shell.settings().bool_or(keys::SINGLE_INSTANCE, false);
    here.add(&switch(
        shell,
        "Allow only single instance of Alison Scorpion Satellite",
        "When on, opening the app icon focuses the window that is already running instead of starting another. Takes effect the next time Satellite starts.",
        single,
        |s, on| {
            s.update_settings(|st| st.set(keys::SINGLE_INSTANCE, on));
            s.toast(if on {
                "Single instance on — restart Satellite for it to apply"
            } else {
                "Multiple instances allowed — restart Satellite for it to apply"
            });
        },
    ));
    page.add(&here);
    show_default(&default, &make, &tick);
    let weak = shell.downgrade();
    let (row, tick2) = (default.clone(), tick.clone());
    make.connect_clicked(move |b| {
        let Some(s) = weak.upgrade() else { return };
        b.set_sensitive(false);
        let (row, b, tick) = (row.clone(), b.clone(), tick2.clone());
        let weak = s.downgrade();
        glib::spawn_future_local(async move {
            let worked = become_default().await;
            b.set_sensitive(true);
            show_default(&row, &b, &tick);
            if let Some(s) = weak.upgrade() {
                s.toast(if worked && is_default().await {
                    "Links now open here"
                } else {
                    "The desktop didn’t change it"
                });
            }
        });
    });

    let search = group(Some("Search"));
    search.set_description(Some(
        "Omnibox uses this engine for words. Custom needs a URL with {q} or %s.",
    ));
    let current = shell.settings().search_engine().id;
    let at = ENGINES.iter().position(|e| e.id == current).unwrap_or(0);
    let names: Vec<&str> = ENGINES.iter().map(|e| e.name).collect();
    let custom = adw::EntryRow::new();
    custom.set_title("Custom search URL");
    custom.set_text(&shell.settings().search_custom_url());
    custom.set_show_apply_button(true);
    custom.set_sensitive(current == "custom");
    let weak = shell.downgrade();
    custom.connect_apply(move |e| {
        let Some(s) = weak.upgrade() else { return };
        let text = e.text().to_string();
        s.update_settings(|st| st.set_search_custom_url(&text));
        s.toast("Custom search URL saved");
        s.ui().header.update(&s);
    });
    let custom_row = custom.clone();
    search.add(&combo(
        shell,
        "Search with",
        "What the field asks when you type words rather than an address",
        &names,
        at,
        move |s, i| {
            if let Some(e) = ENGINES.get(i) {
                let id = e.id;
                s.update_settings(|st| st.set_search_engine(id));
                custom_row.set_sensitive(id == "custom");
                s.ui().header.update(s);
            }
        },
    ));
    search.add(&custom);
    page.add(&search);

    let downloads = group(Some("Downloads"));
    let folder = shell.downloads().folder(shell);
    let save_to = line("Save to", &pretty_path(&folder));
    let change = button("Browse…", false);
    save_to.add_suffix(&change);
    downloads.add(&save_to);
    let weak = shell.downgrade();
    let row = save_to.clone();
    change.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Save downloads to");
        dialog.set_initial_folder(Some(&gio::File::for_path(s.downloads().folder(&s))));
        let weak = s.downgrade();
        let row = row.clone();
        dialog.select_folder(Some(s.window()), gio::Cancellable::NONE, move |r| {
            let (Some(s), Ok(f)) = (weak.upgrade(), r) else {
                return;
            };
            let Some(path) = f.path() else { return };
            set_folder(&s, &path);
            row.set_subtitle(&pretty_path(&path));
        });
    });
    let ask = adw::SwitchRow::new();
    ask.set_title("Ask me where to save each file");
    ask.set_active(shell.settings().downloads_ask());
    let weak = shell.downgrade();
    ask.connect_active_notify(move |row| {
        let Some(s) = weak.upgrade() else { return };
        let on = row.is_active();
        s.update_settings(|st| st.set_downloads_ask(on));
        s.downloads().set_ask(&s, on);
    });
    downloads.add(&ask);
    page.add(&downloads);
    page
}

/// Apply WebKit spell checking from Settings (`autocorrect`, default ON).
/// Process-wide; no restart. One-time toast if enabled but no en_US dict.
pub fn apply_spell_checking(shell: &Shell) {
    let on = shell.settings().autocorrect();
    copper_engine_webkitgtk::set_spell_checking(on);
    if !on {
        return;
    }
    if copper_engine_webkitgtk::spell_dictionary_available() {
        return;
    }
    let already = shell
        .settings()
        .bool_or(keys::SPELL_DICT_TOAST_SHOWN, false);
    if already {
        return;
    }
    shell.update_settings(|st| st.set(keys::SPELL_DICT_TOAST_SHOWN, true));
    shell.toast(
        "Spell check needs a dictionary. Install “hunspell-en-us” (or hunspell + en_US) to enable.",
    );
}

/// Downloads go to `dir` from now on (setting `downloads`, every profile).
pub fn set_folder(shell: &Shell, dir: &std::path::Path) {
    let p = dir.to_string_lossy().to_string();
    shell.update_settings(|st| st.set_downloads_dir(&p));
    shell.downloads().set_folder(shell, dir);
}

/// `~/Downloads` rather than `/home/me/Downloads`.
pub fn pretty_path(p: &std::path::Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && let Ok(rest) = p.strip_prefix(&home)
    {
        return if rest.as_os_str().is_empty() {
            "~".into()
        } else {
            format!("~/{}", rest.display())
        };
    }
    p.display().to_string()
}

fn show_default(row: &adw::ActionRow, make: &gtk::Button, tick: &gtk::Image) {
    let (row, make, tick) = (row.clone(), make.clone(), tick.clone());
    glib::spawn_future_local(async move {
        let yes = is_default().await;
        tick.set_visible(yes);
        make.set_visible(!yes && !flatpak());
        row.set_subtitle(if yes {
            "ASX is the default browser on this computer"
        } else if flatpak() {
            "Choose ASX under Default Applications in your system settings"
        } else {
            "Mail, chat and the rest still send links elsewhere"
        });
    });
}

/// Run a command, its standard output when it worked.
async fn output(argv: &[&str]) -> Option<String> {
    let args: Vec<&std::ffi::OsStr> = argv.iter().map(std::ffi::OsStr::new).collect();
    let p = gio::Subprocess::newv(
        &args,
        gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
    )
    .ok()?;
    let (out, _) = p.communicate_utf8_future(None).await.ok()?;
    if !p.is_successful() {
        return None;
    }
    Some(out.map(|s| s.to_string()).unwrap_or_default())
}

/// ASX is the desktop's web browser (`xdg-settings`, or GIO's handler
/// for `http` when `xdg-settings` is missing).
pub async fn is_default() -> bool {
    if let Some(out) = output(&["xdg-settings", "get", "default-web-browser"]).await {
        return out.trim() == desktop_id();
    }
    gio::AppInfo::default_for_uri_scheme("http")
        .and_then(|a| a.id())
        .is_some_and(|id| id == desktop_id())
}

/// Ask the desktop to send links here.
async fn become_default() -> bool {
    if output(&["xdg-settings", "set", "default-web-browser", &desktop_id()])
        .await
        .is_some()
    {
        return true;
    }
    // No xdg-utils: tell GIO directly (mimeapps.list).
    let Some(app) = gio::AppInfo::all()
        .into_iter()
        .find(|a| a.id().is_some_and(|id| id == desktop_id()))
    else {
        return false;
    };
    [
        "x-scheme-handler/http",
        "x-scheme-handler/https",
        "text/html",
    ]
    .iter()
    .all(|t| app.set_as_default_for_type(t).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_read_short() {
        let home = std::env::var("HOME").unwrap_or_default();
        if home.is_empty() {
            return;
        }
        assert_eq!(
            pretty_path(&PathBuf::from(&home).join("Downloads")),
            "~/Downloads"
        );
        assert_eq!(pretty_path(std::path::Path::new("/tmp/x")), "/tmp/x");
        assert_eq!(desktop_id(), "com.alison.ASX.desktop");
    }
}
