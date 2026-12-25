//! Settings pages (Mac: `Settings.swift`, `Fork/SettingsFork.swift`,
//! `Fork/PrivacySettings.swift`): General (with Appearance and Downloads),
//! Tabs (with Layout and the Calendar pin's calendars), Intelligence (model
//! keys and Jev's), Privacy, Extensions (Addons), About (Updates). Every key is the Mac's (copper-core `settings`).
//! The shell skips its own General page because this lane registers one.

pub mod calendar;
pub mod features;
pub mod general;
pub mod intelligence;
pub mod privacy;

use crate::actions::{SettingsPage, register_settings_page};
use crate::shell::GtkShell;
use crate::shell::Shell;
use copper_core::auto_group::split_ignore_patterns;
use copper_core::settings::{ArchiveAfter, Glyph, TabSwitching, TabsPosition, keys};
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn register(shell: &Shell) {
    // WebKit spellcheck (process-wide) before pages load; Settings › General toggles it.
    general::apply_spell_checking(shell);
    page(
        shell,
        "general",
        "General",
        "preferences-system-symbolic",
        general::page,
    );
    page(shell, "tabs", "Tabs", "view-dual-symbolic", tabs);
    page(
        shell,
        intelligence::ID,
        "Intelligence",
        "starred-symbolic",
        intelligence::page,
    );
    page(
        shell,
        "privacy",
        "Privacy",
        "security-high-symbolic",
        privacy::page,
    );
    page(
        shell,
        "features",
        "Features",
        "application-x-addon-symbolic",
        features::page,
    );
    page(
        shell,
        "about",
        "About", // Mac: About, with Updates on it (Copper#115)
        "help-about-symbolic",
        super::updates::page,
    );
}

fn page(
    shell: &Shell,
    id: &str,
    title: &str,
    icon: &str,
    build: fn(&Shell) -> adw::PreferencesPage,
) {
    register_settings_page(
        shell,
        SettingsPage {
            id: id.into(),
            title: title.into(),
            icon: icon.into(),
            build: Rc::new(build),
        },
    );
}

/// A group with an optional title.
pub fn group(title: Option<&str>) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    if let Some(t) = title {
        g.set_title(t);
    }
    g
}

/// A plain line: what it is, a sentence, a control at the end.
pub fn line(title: &str, subtitle: &str) -> adw::ActionRow {
    let r = adw::ActionRow::new();
    r.set_title(title);
    if !subtitle.is_empty() {
        r.set_subtitle(subtitle);
    }
    r.set_subtitle_lines(3);
    r
}

/// A switch line.
pub fn switch(
    shell: &Shell,
    title: &str,
    subtitle: &str,
    on: bool,
    f: impl Fn(&Shell, bool) + 'static,
) -> adw::SwitchRow {
    let r = adw::SwitchRow::new();
    r.set_title(title);
    if !subtitle.is_empty() {
        r.set_subtitle(subtitle);
    }
    r.set_active(on);
    let weak = shell.downgrade();
    r.connect_active_notify(move |r| {
        if let Some(s) = weak.upgrade() {
            f(&s, r.is_active());
        }
    });
    r
}

/// A choice from a short list.
pub fn combo(
    shell: &Shell,
    title: &str,
    subtitle: &str,
    items: &[&str],
    selected: usize,
    f: impl Fn(&Shell, usize) + 'static,
) -> adw::ComboRow {
    let r = adw::ComboRow::new();
    r.set_title(title);
    if !subtitle.is_empty() {
        r.set_subtitle(subtitle);
    }
    r.set_model(Some(&gtk::StringList::new(items)));
    r.set_selected(selected as u32);
    let weak = shell.downgrade();
    r.connect_selected_notify(move |r| {
        let i = r.selected();
        if i == gtk::INVALID_LIST_POSITION {
            return;
        }
        if let Some(s) = weak.upgrade() {
            f(&s, i as usize);
        }
    });
    r
}

/// Two or three linked toggles at the end of a line (one is always on).
pub fn segmented(
    shell: &Shell,
    options: &[&str],
    selected: usize,
    f: impl Fn(&Shell, usize) + 'static,
) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("linked");
    b.set_valign(gtk::Align::Center);
    let f = Rc::new(f);
    let mut first: Option<gtk::ToggleButton> = None;
    for (i, o) in options.iter().enumerate() {
        let t = gtk::ToggleButton::with_label(o);
        if let Some(g) = &first {
            t.set_group(Some(g));
        } else {
            first = Some(t.clone());
        }
        t.set_active(i == selected);
        let weak = shell.downgrade();
        let f = f.clone();
        t.connect_toggled(move |t| {
            if t.is_active()
                && let Some(s) = weak.upgrade()
            {
                f(&s, i);
            }
        });
        b.append(&t);
    }
    b
}

/// A button at the end of a line.
pub fn button(label: &str, suggested: bool) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.set_valign(gtk::Align::Center);
    if suggested {
        b.add_css_class("suggested-action");
    }
    b
}

/// Ask before something that cannot be undone.
pub fn confirm(shell: &Shell, heading: &str, body: &str, act: &str, f: impl Fn(&Shell) + 'static) {
    let d = adw::AlertDialog::new(Some(heading), Some(body));
    d.add_responses(&[("cancel", "Cancel"), ("go", act)]);
    d.set_response_appearance("go", adw::ResponseAppearance::Destructive);
    d.set_default_response(Some("cancel"));
    d.set_close_response("cancel");
    let weak = shell.downgrade();
    d.connect_response(None, move |_, r| {
        if r == "go"
            && let Some(s) = weak.upgrade()
        {
            f(&s);
        }
    });
    let parent = shell
        .window()
        .visible_dialog()
        .map(|d| d.upcast::<gtk::Widget>())
        .unwrap_or_else(|| shell.window().clone().upcast());
    d.present(Some(&parent));
}

fn persist_ignore(shell: &Shell, patterns: Vec<String>) {
    shell.update_settings(|st| st.set_autogroup_ignore_domains(patterns));
    crate::agents::auto_group::replan_all(shell);
}

fn fill_ignore_chips(
    chips: &gtk::FlowBox,
    patterns: &Rc<RefCell<Vec<String>>>,
    shell: &Shell,
) {
    while let Some(child) = chips.first_child() {
        chips.remove(&child);
    }
    for (i, p) in patterns.borrow().iter().cloned().enumerate() {
        let chip = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        chip.add_css_class("ignore-tag");
        chip.set_valign(gtk::Align::Center);
        let label = gtk::Label::new(Some(&p));
        let rm = gtk::Button::from_icon_name("window-close-symbolic");
        rm.set_has_frame(false);
        rm.set_tooltip_text(Some("Remove"));
        rm.add_css_class("flat");
        rm.add_css_class("ignore-tag-remove");
        let weak = shell.downgrade();
        let patterns = patterns.clone();
        let chips_w = chips.clone();
        rm.connect_clicked(move |_| {
            let Some(s) = weak.upgrade() else { return };
            {
                let mut list = patterns.borrow_mut();
                if i < list.len() {
                    list.remove(i);
                }
            }
            persist_ignore(&s, patterns.borrow().clone());
            fill_ignore_chips(&chips_w, &patterns, &s);
        });
        chip.append(&label);
        chip.append(&rm);
        chips.append(&chip);
    }
}

fn ignore_patterns_editor(shell: &Shell) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.add_css_class("ignore-autogroup");
    root.set_margin_top(6);
    root.set_margin_bottom(8);
    let title = gtk::Label::new(Some("Ignore Auto-Grouping Patterns:"));
    title.set_xalign(0.0);
    title.add_css_class("heading");
    let sub = gtk::Label::new(Some(
        "Blacklist only — exact domain, *.example.com, asx://, or host:port. Not regex. “Only group listed domains” is not yet (0.9.x). Global, not per-container.",
    ));
    sub.set_wrap(true);
    sub.set_xalign(0.0);
    sub.add_css_class("dim-label");
    let chips = gtk::FlowBox::new();
    chips.set_selection_mode(gtk::SelectionMode::None);
    chips.set_max_children_per_line(6);
    chips.set_min_children_per_line(1);
    chips.set_column_spacing(6);
    chips.set_row_spacing(6);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("e.g., reddit.com, localhost, asx://"));
    let patterns = Rc::new(RefCell::new(shell.settings().autogroup_ignore_domains()));
    fill_ignore_chips(&chips, &patterns, shell);
    let weak = shell.downgrade();
    let patterns_c = patterns.clone();
    let chips_c = chips.clone();
    entry.connect_activate(move |e| {
        let Some(s) = weak.upgrade() else { return };
        let added = split_ignore_patterns(&e.text());
        if added.is_empty() {
            return;
        }
        {
            let mut list = patterns_c.borrow_mut();
            for p in added {
                if !list.iter().any(|x| x == &p) {
                    list.push(p);
                }
            }
        }
        e.set_text("");
        persist_ignore(&s, patterns_c.borrow().clone());
        fill_ignore_chips(&chips_c, &patterns_c, &s);
    });
    root.append(&title);
    root.append(&sub);
    root.append(&chips);
    root.append(&entry);
    root
}

fn tabs(shell: &Shell) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    // Mac: Tabs › Layout (Copper#115) — where tabs go was Settings › Appearance.
    let layout = group(Some("Layout"));
    let position = line(
        "Where tabs go",
        "Left column, top row, right column, or bottom row",
    );
    let at = match shell.tabs_position() {
        TabsPosition::Left => 0,
        TabsPosition::Top => 1,
        TabsPosition::Right => 2,
        TabsPosition::Bottom => 3,
    };
    position.add_suffix(&segmented(shell, &["Left", "Top", "Right", "Bottom"], at, |s, i| {
        s.set_tabs_position(match i {
            1 => TabsPosition::Top,
            2 => TabsPosition::Right,
            3 => TabsPosition::Bottom,
            _ => TabsPosition::Left,
        })
    }));
    layout.add(&position);
    let icons = crate::window::tabs::shows_icons(shell);
    layout.add(&combo(
        shell,
        "Tabs show",
        "Beside the title, and on a pinned square",
        &["Site icons", "Letters"],
        if icons { 0 } else { 1 },
        |s, i| {
            let g = if i == 1 { Glyph::Letters } else { Glyph::Icons };
            s.update_settings(|st| st.set_glyph(g));
            s.ui().refresh(s, &crate::window::Refresh::all());
        },
    ));
    page.add(&layout);

    let switching = group(Some("Switching"));
    let current = shell.settings().tab_switching();
    switching.add(&combo(
        shell,
        "Ctrl+Tab switches to",
        "The next tab in the row, or the one you used last",
        &["The next tab in the row", "The tab you were on before"],
        if current == TabSwitching::Recent {
            1
        } else {
            0
        },
        |s, i| {
            let v = if i == 1 {
                TabSwitching::Recent
            } else {
                TabSwitching::Row
            };
            s.update_settings(|st| st.set_tab_switching(v));
        },
    ));
    page.add(&switching);

    let grouping = group(Some("Grouping"));
    let auto_on = crate::features::asx_safety::feature_on(shell, keys::FEATURE_AUTO_GROUP_BY_DOMAIN);
    let auto_title = if auto_on {
        "Automatically group tabs by domain"
    } else {
        "Do not automatically group tabs"
    };
    let auto_row = switch(
        shell,
        auto_title,
        "Same registrable domain (eTLD+1) in this container. The second tab from a domain starts the group. Off leaves existing auto-created groups.",
        auto_on,
        |s, on| {
            crate::features::asx_safety::set_feature(s, keys::FEATURE_AUTO_GROUP_BY_DOMAIN, on);
        },
    );
    auto_row.connect_active_notify(|r| {
        r.set_title(if r.is_active() {
            "Automatically group tabs by domain"
        } else {
            "Do not automatically group tabs"
        });
    });
    grouping.add(&auto_row);
    grouping.add(&ignore_patterns_editor(shell));
    page.add(&grouping);

    let leave = group(Some("Tabs you leave"));
    leave.add(&switch(
        shell,
        "Sleep tabs you aren’t using",
        "After half an hour away they come back where you left them. Pinned tabs, sound, calls and anything typed stay awake.",
        shell.settings().sleeps_tabs(),
        |s, on| s.update_settings(|st| st.set(keys::TABS_SLEEP, on)),
    ));
    // Mac `ArchiveLine` (Fork/Sections.swift); the sweep is shell-core's.
    let archive = line(
        "Archive Today after",
        "Untouched rows below the New Tab line close themselves, and wait in Reopen Closed Tab.",
    );
    const ARCHIVE: [ArchiveAfter; 4] = [
        ArchiveAfter::H12,
        ArchiveAfter::H24,
        ArchiveAfter::H48,
        ArchiveAfter::Never,
    ];
    let now = shell.settings().archive_after();
    let at = ARCHIVE.iter().position(|a| *a == now).unwrap_or(1);
    archive.add_suffix(&segmented(
        shell,
        &["12h", "24h", "48h", "Never"],
        at,
        |s, i| s.update_settings(|st| st.set_archive_after(ARCHIVE[i])),
    ));
    leave.add(&archive);
    page.add(&leave);
    page.add(&calendar::group(shell));
    page
}


