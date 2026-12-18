//! Reading mode: extract the article, then show it in a modal with zoom.
//! The live page is restored (reload) so Reading Mode does not leave the
//! tab stuck in `#office-reader` markup. The dialog overlays the window so
//! the tab behind stays visible but dimmed (distraction-free).

use super::util::run;
use crate::shell::{GtkShell, Shell};
use copper_core::TabId;
use copper_engine::{PageView, World};
use copper_pagejs::tab::ReaderOutcome;
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;
use webkit6::prelude::*;

/// Soft cap for cached article HTML stored in the reading list.
pub const ARTICLE_HTML_MAX: usize = 1_500_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReaderTheme {
    Sepia,
    Light,
    Dark,
    HighContrast,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReaderFont {
    Serif,
    Sans,
    Mono,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReaderWidth {
    Narrow,
    Medium,
    Wide,
}

#[derive(Clone, Copy)]
struct ReaderPrefs {
    theme: ReaderTheme,
    font: ReaderFont,
    font_size: u32,
    line_height: f64,
    width: ReaderWidth,
    show_images: bool,
}

impl Default for ReaderPrefs {
    fn default() -> Self {
        Self {
            theme: ReaderTheme::Sepia,
            font: ReaderFont::Serif,
            font_size: 18,
            line_height: 1.72,
            width: ReaderWidth::Medium,
            show_images: true,
        }
    }
}

thread_local! {
    static CURRENT: RefCell<Option<glib::WeakRef<adw::Dialog>>> = const { RefCell::new(None) };
    static PREFS: RefCell<ReaderPrefs> = RefCell::new(ReaderPrefs::default());
}

fn reader_css(p: &ReaderPrefs) -> String {
    let (bg, fg, link) = match p.theme {
        ReaderTheme::Sepia => ("#F5EDD8", "#0A0809", "#7C3AED"),
        ReaderTheme::Light => ("#FFFFFF", "#111111", "#1D4ED8"),
        ReaderTheme::Dark => ("#141416", "#E8E8EC", "#A78BFA"),
        ReaderTheme::HighContrast => ("#000000", "#FFFFFF", "#FFFF00"),
    };
    let font_fam = match p.font {
        ReaderFont::Serif => r#""Noto Serif", "Source Serif 4", Georgia, serif"#,
        ReaderFont::Sans => r#"Inter, Cantarell, system-ui, sans-serif"#,
        ReaderFont::Mono => r#""JetBrains Mono", "Fira Code", monospace"#,
    };
    let (size, lh, max_w, img_css) = if p.theme == ReaderTheme::HighContrast {
        (
            p.font_size.max(18),
            p.line_height.max(1.5),
            match p.width {
                ReaderWidth::Narrow => "52ch",
                ReaderWidth::Medium | ReaderWidth::Wide => "65ch",
            },
            if p.show_images {
                "max-width: 100%; height: auto; border-radius: 6px; margin: 1.6em 0; display: block;"
            } else {
                "display: none !important;"
            },
        )
    } else {
        (
            p.font_size,
            p.line_height,
            match p.width {
                ReaderWidth::Narrow => "52ch",
                ReaderWidth::Medium => "65ch",
                ReaderWidth::Wide => "80ch",
            },
            if p.show_images {
                "max-width: 100%; height: auto; border-radius: 6px; margin: 1.6em 0; display: block;"
            } else {
                "display: none !important;"
            },
        )
    };
    format!(
        r#"
  html, body {{
    margin: 0; padding: 0;
    background: {bg};
    color: {fg};
  }}
  #office-reader {{
    max-width: {max_w}; margin: 0 auto;
    padding: 48px 28px 96px;
    font: 400 {size}px/{lh} {font_fam};
  }}
  #office-reader h1 {{
    font: 600 30px/1.24 Inter, Cantarell, system-ui, sans-serif;
    margin: 0 0 8px; letter-spacing: -0.01em;
  }}
  #office-reader .office-from {{
    font: 400 12px/1 Inter, system-ui, sans-serif;
    color: {link}; margin: 0 0 40px;
    text-transform: uppercase; letter-spacing: .06em;
  }}
  #office-reader p {{ margin: 0 0 1.35em; }}
  #office-reader img, #office-reader video {{
    {img_css}
  }}
  #office-reader a {{ color: {link}; text-decoration: underline; }}
  #office-reader h2, #office-reader h3 {{
    font: 600 20px/1.3 Inter, system-ui, sans-serif;
    margin: 2em 0 .6em;
  }}
"#
    )
}

fn reader_document(article_html: &str, p: &ReaderPrefs) -> String {
    let css = reader_css(p);
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"/><style id=\"asx-reader-style\">{css}</style></head><body>{article_html}</body></html>"
    )
}

/// Whether a Reading Mode modal is open (legacy callers).
pub fn reading(_tab: &TabId) -> bool {
    CURRENT.with(|c| c.borrow().as_ref().and_then(|w| w.upgrade()).is_some())
}

/// Modal closed or tab navigated away.
pub fn forget(_tab: &TabId) {
    close_current();
}

fn close_current() {
    CURRENT.with(|c| {
        if let Some(d) = c.borrow_mut().take().and_then(|w| w.upgrade()) {
            d.close();
        }
    });
}

/// Pull `#office-reader` outerHTML from a page that already ran the reader script.
async fn grab_reader_html(page: &copper_engine_webkitgtk::WebKitPage) -> String {
    page.eval(
        r#"(function(){
          var r = document.getElementById('office-reader');
          if (!r) return '';
          return r.outerHTML;
        })()"#,
        &World::Page,
    )
    .await
    .ok()
    .and_then(|v| v.as_str().map(|s| s.to_string()))
    .unwrap_or_default()
}

fn clamp_html(html: String) -> Option<String> {
    if html.is_empty() {
        return None;
    }
    if html.len() > ARTICLE_HTML_MAX {
        tracing::warn!(
            bytes = html.len(),
            max = ARTICLE_HTML_MAX,
            "article HTML over soft cap; not caching"
        );
        return None;
    }
    Some(html)
}

/// Run the in-page reader, capture article HTML, restore the live page.
/// Returns `None` when extraction fails or the article is empty/too large.
pub async fn extract_article_html(page: &copper_engine_webkitgtk::WebKitPage) -> Option<String> {
    match run(page, &copper_pagejs::tab::reader()).await {
        Ok(ReaderOutcome::Read) => clamp_html(grab_reader_html(page).await),
        Ok(ReaderOutcome::None) => None,
        Err(e) => {
            tracing::warn!(error = %e, "reading mode extract");
            None
        }
    }
}

/// Ctrl+Alt+R: open the Reading Mode modal (or close it if already open).
pub fn toggle(shell: &Shell) {
    if CURRENT.with(|c| c.borrow().as_ref().and_then(|w| w.upgrade()).is_some()) {
        close_current();
        return;
    }
    let Some(id) = shell.active_id() else { return };
    let url = shell
        .browser()
        .tab(&id)
        .map(|t| t.url.clone())
        .unwrap_or_default();
    if url.is_empty() || url.starts_with("about:") {
        shell.toast("Nothing to read on this page");
        return;
    }
    let Some(page) = shell.ensure_page(&id) else {
        return;
    };
    let title_hint = shell
        .browser()
        .tab(&id)
        .map(|t| t.title.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Reading Mode".into());
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let html = extract_article_html(&page).await;
        let Some(shell) = weak.upgrade() else { return };
        // Restore the live page behind the modal.
        shell.reload_active();
        match html {
            Some(html) => present_html(&shell, &title_hint, &html),
            None => shell.toast("Nothing to read on this page"),
        }
    });
}

/// Show cached (or freshly extracted) article HTML in the distraction-free modal.
pub fn present_html(shell: &Shell, title: &str, article_html: &str) {
    present_modal(shell, title, article_html);
}

/// Open `url` in a foreground tab, wait for load, extract, then present Reading Mode.
/// Calls `on_html` with the captured article when extraction succeeds (for caching).
pub fn open_url_then_read(
    shell: &Shell,
    url: &str,
    title_hint: &str,
    on_html: impl Fn(&Shell, String) + 'static,
) {
    let title_hint = title_hint.to_string();
    let tab = shell.open(
        url,
        crate::shell::OpenTab {
            foreground: true,
            ..Default::default()
        },
    );
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        // Wait until the new tab finishes loading (or 15s).
        let start = std::time::Instant::now();
        loop {
            glib::timeout_future(Duration::from_millis(80)).await;
            let Some(shell) = weak.upgrade() else { return };
            let ready = shell
                .slot(&tab)
                .map(|s| !s.loading.get() && !s.page.is_loading() && s.page.url().is_some())
                .unwrap_or(false);
            if ready || start.elapsed() > Duration::from_secs(15) {
                break;
            }
        }
        let Some(shell) = weak.upgrade() else { return };
        let Some(page) = shell.ensure_page(&tab) else {
            shell.toast("Could not open page for Reading Mode");
            return;
        };
        let html = extract_article_html(&page).await;
        let Some(shell) = weak.upgrade() else { return };
        shell.reload(&tab);
        match html {
            Some(html) => {
                on_html(&shell, html.clone());
                let title = shell
                    .browser()
                    .tab(&tab)
                    .map(|t| t.title.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or(title_hint);
                present_html(&shell, &title, &html);
            }
            None => shell.toast("Nothing to read on this page"),
        }
    });
}

fn present_modal(shell: &Shell, title: &str, article_html: &str) {
    close_current();

    let dialog = adw::Dialog::new();
    dialog.set_title("Reading Mode");
    dialog.set_content_width(720);
    dialog.set_content_height(820);

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    let title_lab = gtk::Label::new(Some(title));
    title_lab.add_css_class("heading");
    title_lab.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_lab.set_max_width_chars(42);
    header.set_title_widget(Some(&title_lab));

    let zoom = Rc::new(Cell::new(1.0_f64));
    let web = webkit6::WebView::builder()
        .hexpand(true)
        .vexpand(true)
        .build();
    web.set_zoom_level(1.0);

    let zoom_out = gtk::Button::from_icon_name("zoom-out-symbolic");
    zoom_out.set_tooltip_text(Some("Zoom out"));
    zoom_out.add_css_class("flat");
    let zoom_in = gtk::Button::from_icon_name("zoom-in-symbolic");
    zoom_in.set_tooltip_text(Some("Zoom in"));
    zoom_in.add_css_class("flat");
    let zoom_lab = gtk::Label::new(Some("100%"));
    zoom_lab.add_css_class("dim-label");
    zoom_lab.set_width_chars(4);

    {
        let web = web.clone();
        let zoom = zoom.clone();
        let zoom_lab = zoom_lab.clone();
        zoom_out.connect_clicked(move |_| {
            let z = (zoom.get() - 0.1).clamp(0.7, 2.5);
            zoom.set(z);
            web.set_zoom_level(z);
            zoom_lab.set_text(&format!("{}%", (z * 100.0).round() as i32));
        });
    }
    {
        let web = web.clone();
        let zoom = zoom.clone();
        let zoom_lab = zoom_lab.clone();
        zoom_in.connect_clicked(move |_| {
            let z = (zoom.get() + 0.1).clamp(0.7, 2.5);
            zoom.set(z);
            web.set_zoom_level(z);
            zoom_lab.set_text(&format!("{}%", (z * 100.0).round() as i32));
        });
    }

    let zoom_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    zoom_box.append(&zoom_out);
    zoom_box.append(&zoom_lab);
    zoom_box.append(&zoom_in);
    header.pack_start(&zoom_box);

    // Reader appearance controls (Theme, Font, Size, Line height, Width, Images).
    let style_btn = gtk::MenuButton::new();
    style_btn.set_icon_name("font-x-generic-symbolic");
    style_btn.set_tooltip_text(Some("Reading appearance"));
    style_btn.add_css_class("flat");
    style_btn.update_property(&[gtk::accessible::Property::Label("Reading appearance")]);

    let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    pop_box.set_margin_top(10);
    pop_box.set_margin_bottom(10);
    pop_box.set_margin_start(10);
    pop_box.set_margin_end(10);

    let apply_prefs = {
        let web = web.clone();
        move |p: ReaderPrefs| {
            let css = reader_css(&p);
            let js = format!(
                "(function(){{ var s = document.getElementById('asx-reader-style'); if(s) s.textContent = {}; }})()",
                serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".into())
            );
            web.evaluate_javascript(&js, None, None, None::<&gio::Cancellable>, |_| {});
        }
    };

    let theme_dd = gtk::DropDown::from_strings(&["Sepia", "Light", "Dark", "High Contrast"]);
    theme_dd.set_selected(PREFS.with(|p| match p.borrow().theme {
        ReaderTheme::Sepia => 0,
        ReaderTheme::Light => 1,
        ReaderTheme::Dark => 2,
        ReaderTheme::HighContrast => 3,
    }));
    theme_dd.update_property(&[gtk::accessible::Property::Label("Reader theme")]);
    {
        let apply = apply_prefs.clone();
        theme_dd.connect_selected_notify(move |dd| {
            let theme = match dd.selected() {
                1 => ReaderTheme::Light,
                2 => ReaderTheme::Dark,
                3 => ReaderTheme::HighContrast,
                _ => ReaderTheme::Sepia,
            };
            let p = PREFS.with(|c| {
                let mut b = c.borrow_mut();
                b.theme = theme;
                if theme == ReaderTheme::HighContrast {
                    b.show_images = false;
                }
                *b
            });
            apply(p);
        });
    }
    pop_box.append(&gtk::Label::new(Some("Theme")));
    pop_box.append(&theme_dd);

    let font_dd = gtk::DropDown::from_strings(&["Serif", "Sans", "Mono"]);
    font_dd.set_selected(PREFS.with(|p| match p.borrow().font {
        ReaderFont::Serif => 0,
        ReaderFont::Sans => 1,
        ReaderFont::Mono => 2,
    }));
    font_dd.update_property(&[gtk::accessible::Property::Label("Reader font")]);
    {
        let apply = apply_prefs.clone();
        font_dd.connect_selected_notify(move |dd| {
            let font = match dd.selected() {
                1 => ReaderFont::Sans,
                2 => ReaderFont::Mono,
                _ => ReaderFont::Serif,
            };
            let p = PREFS.with(|c| {
                let mut b = c.borrow_mut();
                b.font = font;
                *b
            });
            apply(p);
        });
    }
    pop_box.append(&gtk::Label::new(Some("Font")));
    pop_box.append(&font_dd);

    let sizes: [u32; 8] = [14, 16, 18, 20, 22, 24, 28, 30];
    let size_dd =
        gtk::DropDown::from_strings(&["14px", "16px", "18px", "20px", "22px", "24px", "28px", "30px"]);
    size_dd.set_selected(PREFS.with(|p| {
        sizes
            .iter()
            .position(|v| *v == p.borrow().font_size)
            .unwrap_or(2) as u32
    }));
    size_dd.update_property(&[gtk::accessible::Property::Label("Reader font size")]);
    {
        let apply = apply_prefs.clone();
        size_dd.connect_selected_notify(move |dd| {
            let sz = sizes.get(dd.selected() as usize).copied().unwrap_or(18);
            let p = PREFS.with(|c| {
                let mut b = c.borrow_mut();
                b.font_size = sz;
                *b
            });
            apply(p);
        });
    }
    pop_box.append(&gtk::Label::new(Some("Size")));
    pop_box.append(&size_dd);

    let lhs: [f64; 4] = [1.2, 1.5, 1.8, 2.0];
    let lh_dd = gtk::DropDown::from_strings(&["1.2", "1.5", "1.8", "2.0"]);
    lh_dd.set_selected(PREFS.with(|p| {
        let cur = p.borrow().line_height;
        lhs.iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| ((*a - cur).abs()).total_cmp(&((*b - cur).abs())))
            .map(|(i, _)| i as u32)
            .unwrap_or(1)
    }));
    lh_dd.update_property(&[gtk::accessible::Property::Label("Reader line height")]);
    {
        let apply = apply_prefs.clone();
        lh_dd.connect_selected_notify(move |dd| {
            let lh = lhs.get(dd.selected() as usize).copied().unwrap_or(1.5);
            let p = PREFS.with(|c| {
                let mut b = c.borrow_mut();
                b.line_height = lh;
                *b
            });
            apply(p);
        });
    }
    pop_box.append(&gtk::Label::new(Some("Line height")));
    pop_box.append(&lh_dd);

    let width_dd = gtk::DropDown::from_strings(&["Narrow", "Medium", "Wide"]);
    width_dd.set_selected(PREFS.with(|p| match p.borrow().width {
        ReaderWidth::Narrow => 0,
        ReaderWidth::Medium => 1,
        ReaderWidth::Wide => 2,
    }));
    width_dd.update_property(&[gtk::accessible::Property::Label("Reader column width")]);
    {
        let apply = apply_prefs.clone();
        width_dd.connect_selected_notify(move |dd| {
            let w = match dd.selected() {
                0 => ReaderWidth::Narrow,
                2 => ReaderWidth::Wide,
                _ => ReaderWidth::Medium,
            };
            let p = PREFS.with(|c| {
                let mut b = c.borrow_mut();
                b.width = w;
                *b
            });
            apply(p);
        });
    }
    pop_box.append(&gtk::Label::new(Some("Column width")));
    pop_box.append(&width_dd);

    let img_chk = gtk::CheckButton::with_label("Show images");
    img_chk.set_active(PREFS.with(|p| p.borrow().show_images));
    img_chk.update_property(&[gtk::accessible::Property::Label("Show images in reader")]);
    {
        let apply = apply_prefs.clone();
        img_chk.connect_toggled(move |c| {
            let on = c.is_active();
            let p = PREFS.with(|cell| {
                let mut b = cell.borrow_mut();
                b.show_images = on;
                *b
            });
            apply(p);
        });
    }
    pop_box.append(&img_chk);

    let pop = gtk::Popover::new();
    pop.set_child(Some(&pop_box));
    style_btn.set_popover(Some(&pop));
    header.pack_start(&style_btn);

    // Reading-level badge (Flesch-Kincaid / Fog) — unique vs other browsers.
    if let Some(lvl) =
        crate::features::reading_level::analyze(&crate::features::reading_level::plain_from_html(
            article_html,
        ))
    {
        let badge = gtk::Label::new(Some(&lvl.badge_label()));
        badge.add_css_class("dim-label");
        badge.set_tooltip_text(Some(&lvl.summary_lines()));
        badge.update_property(&[gtk::accessible::Property::Label(&format!(
            "Reading level: {}",
            lvl.badge_label()
        ))]);
        header.pack_end(&badge);
    }

    view.add_top_bar(&header);

    let doc = PREFS.with(|p| reader_document(article_html, &p.borrow()));
    web.load_html(&doc, None);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_child(Some(&web));
    view.set_content(Some(&scroll));
    dialog.set_child(Some(&view));

    CURRENT.with(|c| *c.borrow_mut() = Some(glib::object::ObjectExt::downgrade(&dialog)));
    dialog.connect_closed(|_| {
        CURRENT.with(|c| *c.borrow_mut() = None);
    });
    dialog.present(Some(shell.window()));
}
