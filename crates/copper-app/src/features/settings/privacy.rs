//! Settings › Privacy (Mac: `Settings.swift` `privacy`,
//! `Fork/PrivacySettings.swift`): the ad blocker (everywhere, and for the
//! site in front), the camera and microphone answers sites were given, and
//! clearing browsing data — history and sign-ins ask
//! first; the cache is harmless and goes at once. Cookies and caches go
//! from every jar: the shared one and each space profile's.

use super::{button, confirm, group, line, switch};
use crate::features::{
    asx_crash_report, asx_privacy_net, asx_safety, asx_warp, curtain, shield,
};
use crate::platform::Gtk;
use crate::shell::Shell;
use crate::shell::pages::profile_id;
use copper_core::settings::keys;
use copper_engine::{Engine, Profile, WebsiteDataKinds};
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn page(shell: &Shell) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let vpn = group(Some("VPN"));
    let warp_on = asx_safety::feature_on(shell, keys::FEATURE_WARP);
    let provider_row = adw::ComboRow::new();
    provider_row.set_title("Provider");
    provider_row.set_subtitle(
        "Cloudflare WARP (per-container SOCKS) · Proton VPN (whole device) · GuardWire (custom SOCKS)",
    );
    let labels: Vec<&str> = asx_warp::Provider::ALL
        .iter()
        .map(|p| p.label())
        .collect();
    provider_row.set_model(Some(&gtk::StringList::new(&labels)));
    let current = asx_warp::provider(shell);
    let idx = asx_warp::Provider::ALL
        .iter()
        .position(|p| *p == current)
        .unwrap_or(0) as u32;
    provider_row.set_selected(idx);
    provider_row.set_sensitive(warp_on);
    let weak = shell.downgrade();
    provider_row.connect_selected_notify(move |row| {
        let Some(s) = weak.upgrade() else { return };
        let Some(p) = asx_warp::Provider::ALL.get(row.selected() as usize).copied() else {
            return;
        };
        if asx_warp::provider(&s) != p {
            asx_warp::set_provider(&s, p);
        }
    });
    vpn.add(&provider_row);

    let custom = adw::EntryRow::new();
    custom.set_title("GuardWire SOCKS URI");
    custom.set_text(&asx_warp::custom_proxy_uri(shell));
    custom.set_show_apply_button(true);
    custom.set_sensitive(warp_on);
    let weak = shell.downgrade();
    custom.connect_apply(move |row| {
        if let Some(s) = weak.upgrade() {
            asx_warp::set_custom_proxy(&s, &row.text());
            s.toast("GuardWire proxy saved");
        }
    });
    vpn.add(&custom);
    if !warp_on {
        let off = line(
            "VPN feature is off",
            "Turn on VPN (WARP / Proton / GuardWire) in Settings → Features",
        );
        vpn.add(&off);
    }
    page.add(&vpn);

    let blocker = group(Some("Ad blocker"));
    let trouble = shield::trouble::<Gtk>();
    blocker.add(&switch(
        shell,
        "Block ads and trackers",
        trouble
            .as_deref()
            .unwrap_or("Third parties whose only job is to watch"),
        shield::enabled(shell),
        shield::set_enabled,
    ));
    if let Some(t) = &trouble {
        let r = line(
            t,
            "Nothing is being blocked until this clears — try again, or restart ASX",
        );
        let again = button("Try again", false);
        let weak = shell.downgrade();
        again.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                shield::retry(&s);
            }
        });
        r.add_suffix(&again);
        blocker.add(&r);
    }
    if let Some(site) = curtain::here(shell)
        && shield::enabled(shell)
        && trouble.is_none()
    {
        let s2 = site.clone();
        blocker.add(&switch(
            shell,
            &format!("Block on {site}"),
            "Turn off here if the site breaks — the page reloads",
            !shield::paused_on(shell, &site),
            move |s, on| shield::set_paused(s, &s2, !on),
        ));
    }
    let paused = shell.settings().shield_paused();
    if !paused.is_empty() {
        let r = line("Off for", &paused.join(", "));
        blocker.add(&r);
    }
    page.add(&blocker);

    // Automated lookups (RDAP / sitemap) — never blocks your own navigation.
    let net = group(Some("Automated website data"));
    let cfg = Rc::new(RefCell::new(asx_privacy_net::load()));
    let master = adw::SwitchRow::new();
    master.set_title("Do not retrieve external website data");
    master.set_subtitle("Disables RDAP and sitemap checks. Your browsing is unaffected.");
    master.set_active(cfg.borrow().block_external_website_data);
    let cfg_m = cfg.clone();
    master.connect_active_notify(move |row| {
        let mut c = cfg_m.borrow_mut();
        c.block_external_website_data = row.is_active();
        asx_privacy_net::save(&c);
    });
    net.add(&master);

    let rdap = adw::SwitchRow::new();
    rdap.set_title("Retrieve domain registration info (RDAP)");
    rdap.set_active(cfg.borrow().allow_rdap);
    let cfg_r = cfg.clone();
    rdap.connect_active_notify(move |row| {
        let mut c = cfg_r.borrow_mut();
        c.allow_rdap = row.is_active();
        asx_privacy_net::save(&c);
    });
    net.add(&rdap);

    let sm = adw::SwitchRow::new();
    sm.set_title("Check for sitemap on visited pages");
    sm.set_active(cfg.borrow().allow_sitemap_check);
    let cfg_s = cfg.clone();
    sm.connect_active_notify(move |row| {
        let mut c = cfg_s.borrow_mut();
        c.allow_sitemap_check = row.is_active();
        asx_privacy_net::save(&c);
    });
    net.add(&sm);

    let robots = adw::SwitchRow::new();
    robots.set_title("Respect robots.txt for automated requests");
    robots.set_subtitle("Batch saves and background checks. Does not affect your navigation.");
    robots.set_active(cfg.borrow().respect_robots_txt);
    let cfg_b = cfg.clone();
    robots.connect_active_notify(move |row| {
        let mut c = cfg_b.borrow_mut();
        c.respect_robots_txt = row.is_active();
        asx_privacy_net::save(&c);
    });
    net.add(&robots);

    let noref = adw::SwitchRow::new();
    noref.set_title("Do not send referrer headers on automated requests");
    noref.set_active(cfg.borrow().strip_referrer_on_automated);
    let cfg_n = cfg.clone();
    noref.connect_active_notify(move |row| {
        let mut c = cfg_n.borrow_mut();
        c.strip_referrer_on_automated = row.is_active();
        asx_privacy_net::save(&c);
    });
    net.add(&noref);

    let patterns = adw::EntryRow::new();
    patterns.set_title("Blocked patterns (one per line, e.g. *.gov)");
    patterns.set_text(&cfg.borrow().blocked_patterns.join("\n"));
    patterns.set_show_apply_button(true);
    let cfg_p = cfg.clone();
    patterns.connect_apply(move |row| {
        let mut c = cfg_p.borrow_mut();
        c.blocked_patterns = row
            .text()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        asx_privacy_net::save(&c);
    });
    net.add(&patterns);

    let allowed = adw::EntryRow::new();
    allowed.set_title("Allowed patterns (override blocked)");
    allowed.set_text(&cfg.borrow().allowed_patterns.join("\n"));
    allowed.set_show_apply_button(true);
    let cfg_a = cfg;
    allowed.connect_apply(move |row| {
        let mut c = cfg_a.borrow_mut();
        c.allowed_patterns = row
            .text()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        asx_privacy_net::save(&c);
    });
    net.add(&allowed);
    page.add(&net);

    // Panic crash reports: local capture always; submit only with consent (or auto).
    let crash = group(Some("Crash reports"));
    let mode_row = adw::ComboRow::new();
    mode_row.set_title("Crash debug reports");
    mode_row.set_subtitle(
        "Logged on this computer. Submit appends a line to bugreports/crashes.jsonl in the Satellite repo — not GitHub Issues.",
    );
    let mode_labels: Vec<&str> = asx_crash_report::Mode::ALL
        .iter()
        .map(|m| m.label())
        .collect();
    mode_row.set_model(Some(&gtk::StringList::new(&mode_labels)));
    let current_mode = asx_crash_report::mode(shell);
    let mode_idx = asx_crash_report::Mode::ALL
        .iter()
        .position(|m| *m == current_mode)
        .unwrap_or(0) as u32;
    mode_row.set_selected(mode_idx);
    let weak = shell.downgrade();
    mode_row.connect_selected_notify(move |row| {
        let Some(s) = weak.upgrade() else { return };
        let Some(m) = asx_crash_report::Mode::ALL
            .get(row.selected() as usize)
            .copied()
        else {
            return;
        };
        if asx_crash_report::mode(&s) != m {
            asx_crash_report::set_mode(&s, m);
        }
    });
    crash.add(&mode_row);

    let submit_note = if let Some(path) = asx_crash_report::repo_bugreports_path() {
        line(
            "Submit ready",
            &format!("Writes {}", path.display()),
        )
    } else {
        line(
            "Checkout not found",
            "Set ASX_SATELLITE_REPO to the asx-satellite-rust tree. Crashes still log locally.",
        )
    };
    crash.add(&submit_note);

    let pending_n = asx_crash_report::list_pending_reports().len();
    let del = line(
        "Delete all crash reports",
        &format!("{pending_n} report(s) on disk"),
    );
    let del_btn = button("Delete", false);
    let weak = shell.downgrade();
    del_btn.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            confirm(
                &s,
                "Delete all crash reports?",
                "Removes every local panic report and outbox item from this computer. This can’t be undone.",
                "Delete Crash Reports",
                |shell| match asx_crash_report::delete_all_reports() {
                    Ok(n) => shell.toast(&format!("Deleted {n} crash report(s)")),
                    Err(e) => shell.toast(&format!("Could not delete: {e}")),
                },
            );
        }
    });
    del.add_suffix(&del_btn);
    crash.add(&del);
    page.add(&crash);

    let permissions = group(Some("Permissions"));
    let capture = line(
        "Camera and microphone",
        "What each site was allowed or refused",
    );
    let b = button("Forget choices", false);
    let weak = shell.downgrade();
    b.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            ask_forget_capture(&s);
        }
    });
    capture.add_suffix(&b);
    permissions.add(&capture);
    page.add(&permissions);

    let clear = group(Some("Clear browsing data"));
    let history = line("History", "Every address you have been to");
    let b = button("Clear", false);
    b.update_property(&[gtk4::accessible::Property::Label("Clear history")]);
    let weak = shell.downgrade();
    b.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            ask_clear_history(&s);
        }
    });
    history.add_suffix(&b);
    clear.add(&history);

    let cookies = line(
        "Cookies and sign-ins",
        "Signs you out of every site, in every container",
    );
    let b = button("Sign out of everything", false);
    let weak = shell.downgrade();
    b.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            ask_clear_sites(&s);
        }
    });
    cookies.add_suffix(&b);
    clear.add(&cookies);

    let cache = line("Cache", "Only what was fetched to draw pages");
    let b = button("Clear", false);
    b.update_property(&[gtk4::accessible::Property::Label("Clear cache")]);
    let weak = shell.downgrade();
    b.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            ask_clear_cache(&s);
        }
    });
    cache.add_suffix(&b);
    clear.add(&cache);
    page.add(&clear);
    page
}

/// History syncs to ASX Cloud now: clearing it here clears it there.
fn history_syncs() -> bool {
    crate::cloud::get().is_some_and(|c| c.sync.active(copper_cloud::Domain::History))
}

/// Confirm, then clear history. Every Clear History entry point must use this.
pub fn ask_clear_history(shell: &Shell) {
    confirm(
        shell,
        "Clear all history?",
        if history_syncs() {
            "Deletes every visited address from this computer and from ASX Cloud (every device signed in as you). Tabs, bookmarks, and passwords stay. This can’t be undone."
        } else {
            "Deletes every visited address from this computer. Tabs, bookmarks, and passwords stay. This can’t be undone."
        },
        "Clear History",
        clear_history,
    );
}

/// Confirm, then clear cookies / site data.
pub fn ask_clear_sites(shell: &Shell) {
    let spaces = if shell.browser().profiles().is_empty() {
        String::new()
    } else {
        " — in every container and profile".into()
    };
    confirm(
        shell,
        "Sign out of every site?",
        &format!(
            "Deletes cookies and site data{spaces}, so every site asks you to sign in again. Saved passwords stay. This can’t be undone."
        ),
        "Sign Out of Everything",
        clear_sites,
    );
}

/// Confirm, then clear HTTP caches.
pub fn ask_clear_cache(shell: &Shell) {
    confirm(
        shell,
        "Clear cache?",
        "Deletes temporary page files used to draw sites faster. History, cookies, passwords, and bookmarks stay. Pages may load a bit slower until they are fetched again.",
        "Clear Cache",
        clear_cache,
    );
}

/// Confirm, then forget camera/mic allow/deny choices.
pub fn ask_forget_capture(shell: &Shell) {
    confirm(
        shell,
        "Forget camera and microphone choices?",
        "Removes every site’s saved allow or refuse answer for camera and microphone. Sites will ask again the next time they need access. History and passwords stay.",
        "Forget Choices",
        |s| {
            s.forget_capture_choices();
            s.toast("Camera and microphone choices forgotten");
        },
    );
}

/// Every address, here and — while history syncs — on ASX Cloud.
pub fn clear_history(shell: &Shell) {
    shell.history_mut().clear();
    shell.history_changed();
    crate::cloud::history_cleared();
    shell.toast("History cleared");
    crate::features::panels::refresh(shell, "history");
}

/// Cookies and site data, in every jar.
pub fn clear_sites(shell: &Shell) {
    remove(shell, WebsiteDataKinds::ALL, "Signed out of everything");
}

/// Only what was fetched to draw pages.
pub fn clear_cache(shell: &Shell) {
    let kinds = WebsiteDataKinds::CACHES | WebsiteDataKinds::OFFLINE_APP_CACHE;
    remove(shell, kinds, "Cache cleared");
}

/// The shared jar and each space profile's.
fn remove(shell: &Shell, kinds: WebsiteDataKinds, said: &'static str) {
    let mut names: Vec<Option<String>> = vec![None];
    names.extend(shell.browser().profiles().into_iter().map(Some));
    let engine = shell.engine().clone();
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let mut failed = false;
        for n in names {
            let Ok(p) = engine.profile(&profile_id(n.as_deref()), false) else {
                continue;
            };
            if let Err(e) = p.clear_website_data(None, kinds).await {
                tracing::warn!(error = %e, "clear website data");
                failed = true;
            }
        }
        if let Some(s) = weak.upgrade() {
            s.toast(if failed {
                "Some of it couldn’t be cleared"
            } else {
                said
            });
        }
    });
}
