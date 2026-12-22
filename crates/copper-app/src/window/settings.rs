//! Settings: product surface is **`asx://settings`** Construct (chrome:// style).
//! Lane pages still register for the Construct hub index and for rare focused
//! editors. The GTK PreferencesDialog remains as `dialog()` for vault/list
//! helpers only — Menu / Ctrl+, / Settings open Construct.

use crate::shell::GtkShell;
use crate::shell::Shell;
use copper_core::address::ENGINES;
use copper_core::settings::{Glyph, Look, TabsPosition, keys};
use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

/// Open Settings Construct (`asx://settings` / last page).
pub fn present(shell: &Shell) {
    crate::features::asx_settings_chrome::open(shell, None);
}

/// [`present`], returning the dialog (tests close it).
pub fn dialog(shell: &Shell) -> adw::PreferencesDialog {
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title("Settings");
    dialog.set_search_enabled(true);
    if !shell
        .registry()
        .borrow()
        .settings_pages
        .iter()
        .any(|p| p.id == "general")
    {
        dialog.add(&general(shell));
    }
    // The page Settings was last on; one Linux lacks opens General (Mac:
    // `SettingsPanel.Page(rawValue:) ?? .general`).
    let last = shell
        .settings()
        .string(keys::SETTINGS_PAGE)
        .map(str::to_string);
    let mut pages = shell.registry().borrow().settings_pages.clone();
    // Bottom rail / tab labels: alphabetical by visible title.
    pages.sort_by(|a, b| {
        a.title
            .to_ascii_lowercase()
            .cmp(&b.title.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    let names: Vec<&str> = pages.iter().map(|p| p.id.as_str()).collect();
    let open_at = opening(last.as_deref(), &names).to_string();
    for p in pages {
        let page = (p.build)(shell);
        page.set_title(&p.title);
        page.set_icon_name(Some(&p.icon));
        page.set_name(Some(&p.id));
        dialog.add(&page);
    }
    dialog.set_visible_page_name(&open_at);
    let weak = shell.downgrade();
    dialog.connect_visible_page_name_notify(move |d| {
        if let (Some(s), Some(name)) = (weak.upgrade(), d.visible_page_name()) {
            let name = name.to_string();
            if s.settings().string(keys::SETTINGS_PAGE) != Some(name.as_str()) {
                s.update_settings(|st| st.set(keys::SETTINGS_PAGE, name));
            }
        }
    });
    dialog.present(Some(shell.window()));
    dialog
}

/// The page to open at: the stored one if Settings has it (`names`, the
/// registered pages), else General.
fn opening<'a>(stored: Option<&'a str>, names: &[&str]) -> &'a str {
    match stored {
        Some(n) if names.contains(&n) => n,
        _ => "general",
    }
}

fn combo(title: &str, items: &[&str], selected: usize) -> adw::ComboRow {
    let row = adw::ComboRow::new();
    row.set_title(title);
    row.set_model(Some(&gtk::StringList::new(items)));
    row.set_selected(selected as u32);
    row
}

fn general(shell: &Shell) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    page.set_name(Some("general"));
    page.set_title("General");
    page.set_icon_name(Some("preferences-system-symbolic"));

    let look = adw::PreferencesGroup::new();
    let appearance = combo(
        "Appearance",
        &["Light", "Dark", "Match System"],
        match shell.look() {
            Look::Light => 0,
            Look::Dark => 1,
            Look::System => 2,
        },
    );
    let weak = shell.downgrade();
    appearance.connect_selected_notify(move |r| {
        if let Some(s) = weak.upgrade() {
            s.set_look(match r.selected() {
                1 => Look::Dark,
                2 => Look::System,
                _ => Look::Light,
            });
        }
    });
    look.add(&appearance);
    page.add(&look);

    let tabs = adw::PreferencesGroup::new();
    tabs.set_title("Tabs");
    let position = combo(
        "Position",
        &["On left", "On top", "On right", "On bottom"],
        match shell.tabs_position() {
            TabsPosition::Left => 0,
            TabsPosition::Top => 1,
            TabsPosition::Right => 2,
            TabsPosition::Bottom => 3,
        },
    );
    let weak = shell.downgrade();
    position.connect_selected_notify(move |r| {
        if let Some(s) = weak.upgrade() {
            s.set_tabs_position(match r.selected() {
                1 => TabsPosition::Top,
                2 => TabsPosition::Right,
                3 => TabsPosition::Bottom,
                _ => TabsPosition::Left,
            });
        }
    });
    tabs.add(&position);
    let icons = crate::window::tabs::shows_icons(shell);
    let glyph = combo(
        "Beside titles",
        &["Site icons", "Letters"],
        if icons { 0 } else { 1 },
    );
    let weak = shell.downgrade();
    glyph.connect_selected_notify(move |r| {
        if let Some(s) = weak.upgrade() {
            let g = if r.selected() == 1 {
                Glyph::Letters
            } else {
                Glyph::Icons
            };
            s.update_settings(|st| st.set_glyph(g));
            s.ui().refresh(&s, &crate::window::Refresh::all());
        }
    });
    tabs.add(&glyph);
    let sleep = adw::SwitchRow::new();
    sleep.set_title("Put idle tabs to sleep");
    sleep.set_subtitle(
        "Throttle mode: drop the WebView after idle (frees RAM). Click the dimmed tab to wake it. Startup Hibernation is under Settings → Features.",
    );
    sleep.set_active(shell.settings().sleeps_tabs());
    let weak = shell.downgrade();
    sleep.connect_active_notify(move |r| {
        if let Some(s) = weak.upgrade() {
            let on = r.is_active();
            s.update_settings(|st| st.set(keys::TABS_SLEEP, on));
        }
    });
    tabs.add(&sleep);
    let focus = adw::SwitchRow::new();
    focus.set_title("Give tabs focus upon open");
    focus.set_subtitle("Newly opened tabs become the active tab.");
    focus.set_active(shell.settings().focus_tabs_on_open());
    let weak = shell.downgrade();
    focus.connect_active_notify(move |r| {
        if let Some(s) = weak.upgrade() {
            let on = r.is_active();
            s.update_settings(|st| st.set_focus_tabs_on_open(on));
        }
    });
    tabs.add(&focus);
    page.add(&tabs);

    let search = adw::PreferencesGroup::new();
    search.set_title("Search");
    search.set_description(Some(
        "Omnibox uses this engine for words. Custom needs a URL with {q} or %s.",
    ));
    let names: Vec<&str> = ENGINES.iter().map(|e| e.name).collect();
    let current = shell.settings().search_engine().id;
    let at = ENGINES.iter().position(|e| e.id == current).unwrap_or(0);
    let engine = combo("Search with", &names, at);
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
    let weak = shell.downgrade();
    engine.connect_selected_notify(move |r| {
        if let Some(s) = weak.upgrade()
            && let Some(e) = ENGINES.get(r.selected() as usize)
        {
            let id = e.id;
            s.update_settings(|st| st.set_search_engine(id));
            custom_row.set_sensitive(id == "custom");
            s.ui().header.update(&s);
        }
    });
    search.add(&engine);
    search.add(&custom);
    page.add(&search);
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_at_the_last_page() {
        let names = ["general", "tabs", "cloud"];
        assert_eq!(opening(Some("cloud"), &names), "cloud");
        assert_eq!(opening(Some("spaces"), &names), "general");
        assert_eq!(opening(None, &names), "general");
    }

    #[test]
    fn pages_sort_alphabetically_by_title() {
        let mut pages = [
            ("about", "About"),
            ("cloud", "Cloud"),
            ("privacy", "Privacy"),
            ("agents", "Agents"),
            ("general", "General"),
            ("extensions", "Extensions"),
            ("features", "Features"),
            ("tabs", "Tabs"),
            ("intelligence", "Intelligence"),
        ];
        pages.sort_by(|a, b| {
            a.1.to_ascii_lowercase()
                .cmp(&b.1.to_ascii_lowercase())
                .then_with(|| a.0.cmp(b.0))
        });
        assert_eq!(
            pages.map(|(_, t)| t),
            [
                "About",
                "Agents",
                "Cloud",
                "Extensions",
                "Features",
                "General",
                "Intelligence",
                "Privacy",
                "Tabs",
            ]
        );
    }
}
