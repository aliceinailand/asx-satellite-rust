//! Extract Links — list internal / external / media links on the current page.

use crate::actions::{Command, register_action, register_command};
use crate::features::ui;
use crate::shell::{GtkShell, Shell};
use copper_engine::{PageView, World};
use copper_shell_core::OpenTab;
use gtk4 as gtk;
use gtk4::gdk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde::Deserialize;
use std::cell::RefCell;
use std::rc::Rc;

const MAX_SHOW: usize = 200;

const EXTRACT_JS: &str = r#"(function(){
  var links = [];
  var seen = {};
  document.querySelectorAll('a[href]').forEach(function(a){
    var href = a.href;
    if (!href || href.indexOf('javascript:') === 0 || href === '#') return;
    if (seen[href]) return;
    seen[href] = 1;
    var text = (a.innerText || a.textContent || '').trim().substring(0, 80);
    var path = href.split('?')[0];
    var ext = path.split('.').pop().toLowerCase();
    var mediaExts = ['pdf','jpg','jpeg','png','gif','svg','mp3','mp4','webm','doc','docx','xls','xlsx','csv','zip','webp','avif'];
    var isMedia = mediaExts.indexOf(ext) !== -1;
    var isInternal = false;
    try { isInternal = (new URL(href)).origin === location.origin; } catch(e) {}
    links.push({href: href, text: text, internal: isInternal, media: isMedia, ext: ext});
  });
  return JSON.stringify(links);
})()"#;

#[derive(Debug, Clone, Deserialize)]
struct LinkRow {
    href: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    internal: bool,
    #[serde(default)]
    media: bool,
    #[serde(default)]
    ext: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LinkFilter {
    All,
    MediaOnly,
    NonMedia,
}

fn extract_active(shell: &Shell) {
    let dialog = adw::AlertDialog::new(
        Some("Extract Links"),
        Some("Active tab — pick a filter."),
    );
    dialog.add_response("all", "All");
    dialog.add_response("media", "Media");
    dialog.add_response("hyper", "Hyperlinks");
    dialog.add_response("cancel", "Cancel");
    dialog.set_default_response(Some("all"));
    dialog.set_close_response("cancel");
    let weak = shell.downgrade();
    dialog.connect_response(None, move |_, response| {
        let filter = match response {
            "all" => LinkFilter::All,
            "media" => LinkFilter::MediaOnly,
            "hyper" => LinkFilter::NonMedia,
            _ => return,
        };
        let Some(s) = weak.upgrade() else { return };
        run_extract(&s, filter);
    });
    dialog.present(Some(shell.window()));
}

fn run_extract(shell: &Shell, filter: LinkFilter) {
    let Some(page) = shell.active_page() else {
        shell.toast("No active tab");
        return;
    };
    let domain = shell
        .browser()
        .active_id()
        .and_then(|id| shell.browser().tab(&id).map(|t| t.url.clone()))
        .and_then(|u| crate::features::asx_session_stats::domain_of(&u))
        .unwrap_or_else(|| "page".into());
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let raw = match page.eval(EXTRACT_JS, &World::Page).await {
            Ok(v) => v.as_str().unwrap_or("[]").to_string(),
            Err(e) => {
                if let Some(s) = weak.upgrade() {
                    s.toast(&format!("Extract failed: {e}"));
                }
                return;
            }
        };
        let mut links: Vec<LinkRow> = serde_json::from_str(&raw).unwrap_or_default();
        match filter {
            LinkFilter::All => {}
            LinkFilter::MediaOnly => links.retain(|l| l.media),
            LinkFilter::NonMedia => links.retain(|l| !l.media),
        }
        let Some(s) = weak.upgrade() else { return };
        present_links(&s, &domain, links);
    });
}

fn present_links(shell: &Shell, domain: &str, mut links: Vec<LinkRow>) {
    let total = links.len();
    let truncated = total > MAX_SHOW;
    if truncated {
        links.truncate(MAX_SHOW);
    }

    let mut internal = Vec::new();
    let mut external = Vec::new();
    let mut media = Vec::new();
    for l in links {
        if l.media {
            media.push(l);
        } else if l.internal {
            internal.push(l);
        } else {
            external.push(l);
        }
    }

    let dialog = adw::Dialog::new();
    dialog.set_title(&format!("Links — {domain}"));
    dialog.set_content_width(720);
    dialog.set_content_height(520);

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    let title = gtk::Label::new(Some(&format!(
        "{} links ({} internal, {} external, {} media){}",
        total,
        internal.len(),
        external.len(),
        media.len(),
        if truncated {
            format!(" — showing first {MAX_SHOW}")
        } else {
            String::new()
        }
    )));
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    header.set_title_widget(Some(&title));
    view.add_top_bar(&header);

    let checks: Rc<RefCell<Vec<(gtk::CheckButton, String)>>> = Rc::new(RefCell::new(Vec::new()));
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);

    if total == 0 {
        list.append(&{
            let row = gtk::ListBoxRow::new();
            row.set_child(Some(&ui::empty("No links found on this page.")));
            row
        });
    } else {
        append_section(&list, &checks, "Internal", &internal);
        append_section(&list, &checks, "External", &external);
        append_section(&list, &checks, "Media", &media);
    }

    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_top(8);
    body.set_margin_bottom(8);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.append(&ui::scroller(&list));

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    foot.set_halign(gtk::Align::End);

    let copy = gtk::Button::with_label("Copy URLs");
    copy.add_css_class("pill");
    let checks_c = checks.clone();
    let weak = shell.downgrade();
    copy.connect_clicked(move |_| {
        let urls: Vec<String> = checks_c
            .borrow()
            .iter()
            .filter(|(c, _)| c.is_active())
            .map(|(_, u)| u.clone())
            .collect();
        if let Some(display) = gdk::Display::default() {
            display.clipboard().set_text(&urls.join("\n"));
        }
        if let Some(s) = weak.upgrade() {
            s.toast(&format!("Copied {} URLs", urls.len()));
        }
    });
    foot.append(&copy);

    let export = gtk::MenuButton::new();
    export.set_label("Export");
    export.add_css_class("pill");
    let pop = gtk::Popover::new();
    let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    pop_box.set_margin_top(8);
    pop_box.set_margin_bottom(8);
    pop_box.set_margin_start(8);
    pop_box.set_margin_end(8);
    for (kind, label) in [
        ("txt", "Text (.txt)"),
        ("html", "Hyperlinks (.html)"),
        ("md", "Markdown (.md)"),
        ("json", "JSON (.json)"),
        ("jsonl", "JSONL (.jsonl)"),
        ("pdf", "Print / PDF"),
    ] {
        let b = gtk::Button::with_label(label);
        b.add_css_class("flat");
        let checks_e = checks.clone();
        let weak_e = shell.downgrade();
        let pop_c = pop.clone();
        let kind = kind.to_string();
        b.connect_clicked(move |_| {
            pop_c.popdown();
            let pairs: Vec<(String, String)> = checks_e
                .borrow()
                .iter()
                .filter(|(c, _)| c.is_active())
                .map(|(_, u)| (u.clone(), u.clone()))
                .collect();
            let Some(s) = weak_e.upgrade() else { return };
            export_links(&s, &kind, &pairs);
        });
        pop_box.append(&b);
    }
    pop.set_child(Some(&pop_box));
    export.set_popover(Some(&pop));
    foot.append(&export);

    let to_construct = gtk::Button::with_label("Open in Construct");
    to_construct.add_css_class("pill");
    let checks_con = checks.clone();
    let weak = shell.downgrade();
    let d_con = dialog.clone();
    let domain_c = domain.to_string();
    to_construct.connect_clicked(move |_| {
        let pairs: Vec<(String, String)> = checks_con
            .borrow()
            .iter()
            .filter(|(c, _)| c.is_active())
            .map(|(_, u)| (u.clone(), u.clone()))
            .collect();
        let Some(s) = weak.upgrade() else { return };
        open_links_construct(&s, &domain_c, &pairs);
        d_con.close();
    });
    foot.append(&to_construct);

    let open_sel = gtk::Button::with_label("Open Selected");
    open_sel.add_css_class("pill");
    open_sel.add_css_class("suggested-action");
    let checks_o = checks.clone();
    let weak = shell.downgrade();
    let d_open = dialog.clone();
    open_sel.connect_clicked(move |_| {
        let urls: Vec<String> = checks_o
            .borrow()
            .iter()
            .filter(|(c, _)| c.is_active())
            .map(|(_, u)| u.clone())
            .collect();
        let Some(s) = weak.upgrade() else { return };
        if urls.len() > 20 {
            confirm_open_many(&s, urls, &d_open);
        } else {
            open_urls_staggered(&s, urls);
            d_open.close();
        }
    });
    foot.append(&open_sel);

    let close = gtk::Button::with_label("Close");
    close.add_css_class("pill");
    let d = dialog.clone();
    close.connect_clicked(move |_| {
        d.close();
    });
    foot.append(&close);
    body.append(&foot);

    view.set_content(Some(&body));
    dialog.set_child(Some(&view));
    dialog.present(Some(shell.window()));
}

fn export_links(shell: &Shell, kind: &str, pairs: &[(String, String)]) {
    if kind == "pdf" {
        // Build a temporary HTML and open print via asx:// data is hard —
        // write temp HTML and open it, then user prints.
        let html = links_as_html(pairs);
        let path = std::env::temp_dir().join("asx-links-export.html");
        if std::fs::write(&path, html).is_ok() {
            let uri = format!("file://{}", path.display());
            shell.open(&uri, OpenTab::default());
            shell.toast("Opened export — use Print (Ctrl+P) for PDF");
        }
        return;
    }
    let body = match kind {
        "html" => links_as_html(pairs),
        "md" => pairs
            .iter()
            .map(|(t, u)| format!("- [{t}]({u})"))
            .collect::<Vec<_>>()
            .join("\n"),
        "json" => serde_json::to_string_pretty(
            &pairs
                .iter()
                .map(|(t, u)| serde_json::json!({"text": t, "href": u}))
                .collect::<Vec<_>>(),
        )
        .unwrap_or_else(|_| "[]".into()),
        "jsonl" => pairs
            .iter()
            .map(|(t, u)| {
                serde_json::json!({"text": t, "href": u}).to_string()
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => pairs.iter().map(|(_, u)| u.clone()).collect::<Vec<_>>().join("\n"),
    };
    let ext = match kind {
        "html" => "html",
        "md" => "md",
        "json" => "json",
        "jsonl" => "jsonl",
        _ => "txt",
    };
    let dialog = gtk::FileDialog::builder()
        .title("Export links")
        .initial_name(format!("asx-links.{ext}"))
        .build();
    let win = shell.window().clone();
    let weak = shell.downgrade();
    dialog.save(Some(&win), None::<&gtk::gio::Cancellable>, move |res| {
        let Ok(file) = res else { return };
        let Some(path) = file.path() else { return };
        if let Err(e) = std::fs::write(&path, body.as_bytes()) {
            if let Some(s) = weak.upgrade() {
                s.toast(&format!("Export failed: {e}"));
            }
            return;
        }
        if let Some(s) = weak.upgrade() {
            s.toast(&format!("Exported {}", path.display()));
        }
    });
}

fn links_as_html(pairs: &[(String, String)]) -> String {
    let mut out = String::from(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>ASX Links</title></head><body><h1>Extracted links</h1><ul>\n",
    );
    for (t, u) in pairs {
        let label = if t.is_empty() { u.as_str() } else { t.as_str() };
        out.push_str(&format!(
            "<li><a href=\"{}\">{}</a></li>\n",
            html_esc(u),
            html_esc(label)
        ));
    }
    out.push_str("</ul></body></html>");
    out
}

fn html_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn open_links_construct(shell: &Shell, domain: &str, pairs: &[(String, String)]) {
    let mut md = format!("# Links — {domain}\n\n");
    for (t, u) in pairs {
        let label = if t.is_empty() { u.as_str() } else { t.as_str() };
        md.push_str(&format!("- [{label}]({u})\n"));
    }
    crate::features::asx_construct::show_artifact(
        shell,
        &format!("Construct — Links ({domain})"),
        &format!("{} links", pairs.len()),
        &md,
        None,
        "Extracted links · read-only",
    );
}

fn append_section(
    list: &gtk::ListBox,
    checks: &Rc<RefCell<Vec<(gtk::CheckButton, String)>>>,
    title: &str,
    rows: &[LinkRow],
) {
    if rows.is_empty() {
        return;
    }
    let cap = gtk::Label::new(Some(&format!("{title} ({})", rows.len())));
    cap.add_css_class("heading");
    cap.set_xalign(0.0);
    cap.set_margin_start(8);
    cap.set_margin_top(8);
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    row.set_child(Some(&cap));
    list.append(&row);

    for l in rows {
        let cb = gtk::CheckButton::new();
        cb.set_active(true);
        let label = if l.text.is_empty() {
            l.href.clone()
        } else {
            format!("{}\n{}", l.text, l.href)
        };
        let lab = gtk::Label::new(Some(&label));
        lab.set_xalign(0.0);
        lab.set_ellipsize(gtk::pango::EllipsizeMode::End);
        lab.set_wrap(true);
        lab.set_max_width_chars(64);
        lab.set_hexpand(true);
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        h.set_margin_start(8);
        h.set_margin_end(8);
        h.set_margin_top(2);
        h.set_margin_bottom(2);
        h.append(&cb);
        h.append(&lab);
        if l.media && !l.ext.is_empty() {
            let badge = gtk::Label::new(Some(&l.ext.to_ascii_uppercase()));
            badge.add_css_class("dim-label");
            h.append(&badge);
        }
        let row = gtk::ListBoxRow::new();
        row.set_activatable(false);
        row.set_child(Some(&h));
        list.append(&row);
        checks.borrow_mut().push((cb, l.href.clone()));
    }
}

fn confirm_open_many(shell: &Shell, urls: Vec<String>, parent: &adw::Dialog) {
    let n = urls.len();
    let alert = adw::AlertDialog::new(
        Some(&format!("Open {n} tabs?")),
        Some("This may take a moment."),
    );
    alert.add_response("cancel", "Cancel");
    alert.add_response("open", "Open");
    alert.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    alert.set_default_response(Some("cancel"));
    let weak = shell.downgrade();
    let parent = parent.clone();
    alert.connect_response(None, move |_, r| {
        if r != "open" {
            return;
        }
        if let Some(s) = weak.upgrade() {
            open_urls_staggered(&s, urls.clone());
        }
        parent.close();
    });
    alert.present(Some(shell.window()));
}

fn open_urls_staggered(shell: &Shell, urls: Vec<String>) {
    let weak = shell.downgrade();
    let n = urls.len();
    glib::spawn_future_local(async move {
        for (i, url) in urls.into_iter().enumerate() {
            let Some(s) = weak.upgrade() else { return };
            s.open(&url, OpenTab::default());
            if i + 1 < n {
                glib::timeout_future(std::time::Duration::from_millis(200)).await;
            }
        }
        if let Some(s) = weak.upgrade() {
            s.toast(&format!("Opened {n} tabs"));
        }
    });
}

/// Open sitemap in Construct (read-only side panel) when known.
pub fn view_sitemap(shell: &Shell) {
    crate::features::asx_construct::open_sitemap(shell);
}

pub fn register(shell: &Shell) {
    register_action(shell, "extract-links", &["<Control><Alt>l"], extract_active);
    register_action(shell, "view-sitemap", &[], view_sitemap);
    register_command(
        shell,
        Command::new(
            "extract-links",
            "Extract Links",
            crate::icons::LINK_BROKEN,
            extract_active,
        )
        .shortcut("Ctrl+Alt+L"),
    );
    register_command(
        shell,
        Command::new(
            "view-sitemap",
            "View Sitemap",
            "view-list-symbolic",
            view_sitemap,
        ),
    );
}
