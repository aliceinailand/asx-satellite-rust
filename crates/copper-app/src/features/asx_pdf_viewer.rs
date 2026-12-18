//! Native Rust PDF viewer using `hayro` (pure-Rust PDF rasterizer) + `unpdf`
//! (text layer for selection, search, and screen-reader access).
//!
//! Intercepts `application/pdf` responses in `decide_policy` so WebKitGTK does
//! not fall back to PDF.js or drop the file, caches remote PDFs under
//! `~/.local/share/asx-satellite/cache/`, and opens a native GTK4 viewer window.

use crate::shell::{GtkShell, Shell};
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use webkit6::prelude::*;
use webkit6::{PolicyDecisionType, ResponsePolicyDecision};

/// Cached PDF directory: `~/.local/share/asx-satellite/cache`.
pub fn pdf_cache_dir() -> PathBuf {
    if let Some(base) = directories::BaseDirs::new() {
        return base.data_local_dir().join("asx-satellite").join("cache");
    }
    std::env::temp_dir().join("asx-satellite-pdf-cache")
}

fn cache_path_for_url(url: &str) -> PathBuf {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    let hash = h.finish();
    let name = url
        .rsplit('/')
        .next()
        .and_then(|s| s.split('?').next())
        .filter(|s| s.to_ascii_lowercase().ends_with(".pdf") && !s.is_empty())
        .map(|s| {
            s.chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
                .collect::<String>()
        })
        .unwrap_or_else(|| "document.pdf".to_string());
    pdf_cache_dir().join(format!("{hash:016x}-{name}"))
}

fn is_pdf_response(resp: &webkit6::URIResponse, main_frame: bool) -> bool {
    if let Some(mime) = resp.mime_type() {
        let m = mime.to_ascii_lowercase();
        if m == "application/pdf" || m == "application/x-pdf" {
            return true;
        }
        if main_frame
            && (m == "application/octet-stream" || m == "binary/octet-stream")
            && let Some(uri) = resp.uri()
        {
            let path = uri.split('?').next().unwrap_or("");
            if path.to_ascii_lowercase().ends_with(".pdf") {
                return true;
            }
        }
    }
    false
}

/// Intercept `application/pdf` responses on `page` and open them in the native viewer.
pub fn dress(shell: &Shell, page: &copper_engine_webkitgtk::WebKitPage) {
    let widget = page.widget();
    let Some(view) = widget.downcast_ref::<webkit6::WebView>() else {
        return;
    };
    let weak = shell.downgrade();
    view.connect_decide_policy(move |_view, decision, kind| {
        if kind != PolicyDecisionType::Response {
            return false;
        }
        let Some(resp_dec) = decision.downcast_ref::<ResponsePolicyDecision>() else {
            return false;
        };
        let Some(resp) = resp_dec.response() else {
            return false;
        };
        if !is_pdf_response(&resp, resp_dec.is_main_frame_main_resource()) {
            return false;
        }
        let Some(uri) = resp.uri().map(|u| u.to_string()) else {
            return false;
        };
        decision.ignore();
        let Some(shell) = weak.upgrade() else {
            return true;
        };
        open_pdf_url(&shell, &uri);
        true
    });
}

/// Open a `file://` or `http(s)://` PDF URL in the native GTK4 viewer.
pub fn open_pdf_url(shell: &Shell, uri: &str) {
    if uri.starts_with("file:") {
        let file = gtk::gio::File::for_uri(uri);
        if let Some(path) = file.path() {
            open_pdf_file(shell, &path);
        } else {
            shell.toast("Could not open local PDF path");
        }
        return;
    }
    let url = uri.to_string();
    let dest = cache_path_for_url(&url);
    shell.toast("Opening PDF…");
    let weak = shell.downgrade();
    let (tx, rx) = std::sync::mpsc::channel::<Result<PathBuf, String>>();
    std::thread::spawn(move || {
        let res = (|| -> Result<PathBuf, String> {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let resp = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .map_err(|e| e.to_string())?
                .get(&url)
                .send()
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            let bytes = resp.bytes().map_err(|e| e.to_string())?;
            std::fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
            Ok(dest)
        })();
        let _ = tx.send(res);
    });
    glib::spawn_future_local(async move {
        loop {
            match rx.try_recv() {
                Ok(res) => {
                    let Some(shell) = weak.upgrade() else { return };
                    match res {
                        Ok(path) => open_pdf_file(&shell, &path),
                        Err(e) => shell.toast(&format!("Could not open PDF: {e}")),
                    }
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    glib::timeout_future(std::time::Duration::from_millis(25)).await;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }
    });
}

fn rotate_rgba(bytes: &[u8], w: usize, h: usize, quarter_turns: u8) -> (Vec<u8>, usize, usize) {
    let turns = quarter_turns % 4;
    if turns == 0 || w == 0 || h == 0 {
        return (bytes.to_vec(), w, h);
    }
    let (nw, nh) = if turns % 2 == 1 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match turns {
                1 => (h - 1 - y, x),
                2 => (w - 1 - x, h - 1 - y),
                3 => (y, w - 1 - x),
                _ => (x, y),
            };
            let src = (y * w + x) * 4;
            let dst = (ny * nw + nx) * 4;
            out[dst..dst + 4].copy_from_slice(&bytes[src..src + 4]);
        }
    }
    (out, nw, nh)
}

fn render_page_texture(
    pdf: &hayro::hayro_syntax::Pdf,
    page_idx: usize,
    scale: f32,
    rotation_turns: u8,
) -> Option<gdk4::MemoryTexture> {
    let page = pdf.pages().get(page_idx)?;
    let cache = hayro::RenderCache::new();
    let pixmap = hayro::render(
        page,
        &cache,
        &hayro::hayro_interpret::InterpreterSettings::default(),
        &hayro::RenderSettings::default(),
        &hayro::PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        },
    );
    let w = pixmap.width() as usize;
    let h = pixmap.height() as usize;
    let raw = pixmap.data_as_u8_slice();
    let (buf, rw, rh) = rotate_rgba(raw, w, h, rotation_turns);
    if rw == 0 || rh == 0 {
        return None;
    }
    let gbytes = glib::Bytes::from_owned(buf);
    Some(gdk4::MemoryTexture::new(
        rw as i32,
        rh as i32,
        gdk4::MemoryFormat::R8g8b8a8Premultiplied,
        &gbytes,
        rw * 4,
    ))
}

fn extract_document_text(bytes: &[u8]) -> String {
    let Ok(doc) = unpdf::parse_bytes(bytes) else {
        return String::new();
    };
    unpdf::render::to_text(&doc, &unpdf::RenderOptions::default()).unwrap_or_default()
}

/// Open a local PDF file in a native GTK4 viewer window.
pub fn open_pdf_file(shell: &Shell, path: &Path) {
    if let Ok(executable) = std::env::current_exe() {
        let reader = executable.with_file_name("asx-pdf");
        if reader.is_file() {
            match std::process::Command::new(&reader).arg(path).spawn() {
                Ok(_) => return,
                Err(error) => shell.toast(&format!("Could not start PDF reader: {error}")),
            }
        }
    }
    match present_pdf_file(path, Some(shell.window())) {
        Ok(window) => window.present(),
        Err(error) => shell.toast(&error),
    }
}

pub fn present_pdf_file(path: &Path, parent: Option<&adw::ApplicationWindow>) -> Result<adw::Window, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("Could not read PDF: {error}"))?;
    let text_full = extract_document_text(&bytes);
    let arc_bytes = Arc::new(bytes);
    let pdf = Rc::new(hayro::hayro_syntax::Pdf::new(arc_bytes)
        .map_err(|error| format!("Could not parse PDF: {error:?}"))?);
    let total_pages = pdf.pages().len();
    if total_pages == 0 {
        return Err("PDF has no pages".into());
    }

    let title = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("PDF Document");

    let win = adw::Window::new();
    win.set_title(Some(title));
    win.set_default_size(900, 960);
    if let Some(parent) = parent {
        win.set_transient_for(Some(parent));
    }

    let toolbar_view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();

    let prev_btn = gtk::Button::from_icon_name("go-previous-symbolic");
    prev_btn.set_tooltip_text(Some("Previous page"));
    prev_btn.add_css_class("flat");
    prev_btn.update_property(&[gtk::accessible::Property::Label("Previous page")]);

    let page_lab = gtk::Label::new(Some(&format!("1 / {total_pages}")));
    page_lab.add_css_class("numeric");
    page_lab.set_width_chars(9);
    page_lab.update_property(&[gtk::accessible::Property::Label(&format!(
        "Page 1 of {total_pages}"
    ))]);

    let next_btn = gtk::Button::from_icon_name("go-next-symbolic");
    next_btn.set_tooltip_text(Some("Next page"));
    next_btn.add_css_class("flat");
    next_btn.update_property(&[gtk::accessible::Property::Label("Next page")]);

    let nav_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    nav_box.append(&prev_btn);
    nav_box.append(&page_lab);
    nav_box.append(&next_btn);
    header.pack_start(&nav_box);

    let zoom_out = gtk::Button::from_icon_name("zoom-out-symbolic");
    zoom_out.set_tooltip_text(Some("Zoom out"));
    zoom_out.add_css_class("flat");
    zoom_out.update_property(&[gtk::accessible::Property::Label("Zoom out")]);

    let zoom_lab = gtk::Label::new(Some("150%"));
    zoom_lab.add_css_class("numeric");
    zoom_lab.set_width_chars(5);
    zoom_lab.update_property(&[gtk::accessible::Property::Label("Zoom 150 percent")]);

    let zoom_in = gtk::Button::from_icon_name("zoom-in-symbolic");
    zoom_in.set_tooltip_text(Some("Zoom in"));
    zoom_in.add_css_class("flat");
    zoom_in.update_property(&[gtk::accessible::Property::Label("Zoom in")]);

    let rotate_btn = gtk::Button::from_icon_name("object-rotate-right-symbolic");
    rotate_btn.set_tooltip_text(Some("Rotate 90 degrees"));
    rotate_btn.add_css_class("flat");
    rotate_btn.update_property(&[gtk::accessible::Property::Label("Rotate 90 degrees")]);

    let search_toggle = gtk::ToggleButton::new();
    search_toggle.set_icon_name("system-search-symbolic");
    search_toggle.set_tooltip_text(Some("Search text (Ctrl+F)"));
    search_toggle.add_css_class("flat");
    search_toggle.update_property(&[gtk::accessible::Property::Label("Search PDF text")]);

    let text_toggle = gtk::ToggleButton::new();
    text_toggle.set_icon_name("text-x-generic-symbolic");
    text_toggle.set_tooltip_text(Some("Show selectable text layer"));
    text_toggle.add_css_class("flat");
    text_toggle.update_property(&[gtk::accessible::Property::Label("Show selectable text layer")]);

    let render_toggle = gtk::Button::with_label("Compare WebKit rendering");
    render_toggle.add_css_class("flat");
    render_toggle.add_css_class("link");
    render_toggle.set_tooltip_text(Some("Switch to WebKit PDF.js renderer"));
    render_toggle.update_property(&[gtk::accessible::Property::Label(
        "Compare WebKit rendering",
    )]);

    let tools_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    tools_box.append(&zoom_out);
    tools_box.append(&zoom_lab);
    tools_box.append(&zoom_in);
    tools_box.append(&rotate_btn);
    tools_box.append(&search_toggle);
    tools_box.append(&text_toggle);
    tools_box.append(&render_toggle);
    header.pack_end(&tools_box);

    toolbar_view.add_top_bar(&header);

    // Search bar
    let search_bar = gtk::SearchBar::new();
    let search_entry = gtk::SearchEntry::new();
    search_entry.set_placeholder_text(Some("Search document text…"));
    search_entry.update_property(&[gtk::accessible::Property::Label("Search PDF text")]);
    let search_count = gtk::Label::new(Some(""));
    search_count.add_css_class("dim-label");
    let search_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    search_box.append(&search_entry);
    search_box.append(&search_count);
    search_bar.set_child(Some(&search_box));
    search_bar.connect_entry(&search_entry);
    search_toggle
        .bind_property("active", &search_bar, "search-mode-enabled")
        .bidirectional()
        .sync_create()
        .build();
    toolbar_view.add_top_bar(&search_bar);

    // Content: ScrolledWindow + GtkOverlay (rendered page Picture + selectable TextView layer)
    let picture = gtk::Picture::new();
    picture.set_can_shrink(false);
    picture.set_halign(gtk::Align::Center);
    picture.set_valign(gtk::Align::Start);

    let text_view = gtk::TextView::new();
    text_view.set_editable(false);
    text_view.set_wrap_mode(gtk::WrapMode::WordChar);
    text_view.set_margin_top(24);
    text_view.set_margin_bottom(24);
    text_view.set_margin_start(32);
    text_view.set_margin_end(32);
    text_view.buffer().set_text(&text_full);
    text_view.update_property(&[gtk::accessible::Property::Label("PDF selectable text")]);
    text_view.set_visible(false);

    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&picture));
    overlay.add_overlay(&text_view);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&overlay));

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.add_named(&scroll, Some("hayro"));
    stack.set_visible_child_name("hayro");

    let upgraded_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    upgraded_box.set_hexpand(true);
    upgraded_box.set_vexpand(true);
    let upgraded_view: Rc<RefCell<Option<webkit6::WebView>>> = Rc::new(RefCell::new(None));
    stack.add_named(&upgraded_box, Some("upgraded"));

    let file_uri = format!("file://{}", path.display());
    {
        let stack = stack.clone();
        let upgraded_box = upgraded_box.clone();
        let upgraded_view = upgraded_view.clone();
        let nav_box = nav_box.clone();
        let zoom_out = zoom_out.clone();
        let zoom_lab = zoom_lab.clone();
        let zoom_in = zoom_in.clone();
        let rotate_btn = rotate_btn.clone();
        let search_toggle = search_toggle.clone();
        let text_toggle = text_toggle.clone();
        let is_upgraded = Rc::new(Cell::new(false));
        render_toggle.connect_clicked(move |btn| {
            let next = !is_upgraded.get();
            is_upgraded.set(next);
            if next {
                if upgraded_view.borrow().is_none() {
                    let wv = webkit6::WebView::new();
                    wv.set_hexpand(true);
                    wv.set_vexpand(true);
                    wv.load_uri(&file_uri);
                    upgraded_box.append(&wv);
                    *upgraded_view.borrow_mut() = Some(wv);
                }
                stack.set_visible_child_name("upgraded");
                btn.set_label("Return to native rendering");
                btn.set_tooltip_text(Some("Return to native Rust PDF viewer"));
                btn.update_property(&[gtk::accessible::Property::Label(
                    "Return to native rendering",
                )]);
            } else {
                stack.set_visible_child_name("hayro");
                btn.set_label("Compare WebKit rendering");
                btn.set_tooltip_text(Some("Switch to WebKit PDF.js renderer"));
                btn.update_property(&[gtk::accessible::Property::Label(
                    "Compare WebKit rendering",
                )]);
            }
            let show_native = !next;
            nav_box.set_visible(show_native);
            zoom_out.set_visible(show_native);
            zoom_lab.set_visible(show_native);
            zoom_in.set_visible(show_native);
            rotate_btn.set_visible(show_native);
            search_toggle.set_visible(show_native);
            text_toggle.set_visible(show_native);
        });
    }

    toolbar_view.set_content(Some(&stack));
    win.set_content(Some(&toolbar_view));

    let cur_page = Rc::new(Cell::new(0usize));
    let scale = Rc::new(Cell::new(1.5_f32));
    let rotation = Rc::new(Cell::new(0u8));

    let redraw: Rc<dyn Fn()> = {
        let pdf = pdf.clone();
        let picture = picture.clone();
        let page_lab = page_lab.clone();
        let zoom_lab = zoom_lab.clone();
        let cur_page = cur_page.clone();
        let scale = scale.clone();
        let rotation = rotation.clone();
        let prev_btn = prev_btn.clone();
        let next_btn = next_btn.clone();
        Rc::new(move || {
            let idx = cur_page.get().min(total_pages - 1);
            let sc = scale.get();
            let rot = rotation.get();
            if let Some(tex) = render_page_texture(&pdf, idx, sc, rot) {
                picture.set_paintable(Some(&tex));
            }
            page_lab.set_text(&format!("{} / {total_pages}", idx + 1));
            page_lab.update_property(&[gtk::accessible::Property::Label(&format!(
                "Page {} of {total_pages}",
                idx + 1
            ))]);
            let pct = (sc * 100.0).round() as i32;
            zoom_lab.set_text(&format!("{pct}%"));
            zoom_lab.update_property(&[gtk::accessible::Property::Label(&format!(
                "Zoom {pct} percent"
            ))]);
            prev_btn.set_sensitive(idx > 0);
            next_btn.set_sensitive(idx + 1 < total_pages);
        })
    };

    redraw();

    {
        let cur_page = cur_page.clone();
        let redraw = redraw.clone();
        prev_btn.connect_clicked(move |_| {
            let idx = cur_page.get();
            if idx > 0 {
                cur_page.set(idx - 1);
                redraw();
            }
        });
    }
    {
        let cur_page = cur_page.clone();
        let redraw = redraw.clone();
        next_btn.connect_clicked(move |_| {
            let idx = cur_page.get();
            if idx + 1 < total_pages {
                cur_page.set(idx + 1);
                redraw();
            }
        });
    }
    {
        let scale = scale.clone();
        let redraw = redraw.clone();
        zoom_out.connect_clicked(move |_| {
            scale.set((scale.get() - 0.25).clamp(0.5, 4.0));
            redraw();
        });
    }
    {
        let scale = scale.clone();
        let redraw = redraw.clone();
        zoom_in.connect_clicked(move |_| {
            scale.set((scale.get() + 0.25).clamp(0.5, 4.0));
            redraw();
        });
    }
    {
        let rotation = rotation.clone();
        let redraw = redraw.clone();
        rotate_btn.connect_clicked(move |_| {
            rotation.set((rotation.get() + 1) % 4);
            redraw();
        });
    }
    {
        let text_view = text_view.clone();
        let picture = picture.clone();
        text_toggle.connect_toggled(move |b| {
            let show = b.is_active();
            text_view.set_visible(show);
            picture.set_visible(!show);
        });
    }
    {
        let text_view = text_view.clone();
        let text_toggle = text_toggle.clone();
        let search_count = search_count.clone();
        let text_lower = Rc::new(text_full.to_ascii_lowercase());
        let last_idx = Rc::new(RefCell::new(0usize));
        search_entry.connect_search_changed(move |entry| {
            let q = entry.text().to_string().to_ascii_lowercase();
            if q.is_empty() {
                search_count.set_text("");
                *last_idx.borrow_mut() = 0;
                return;
            }
            let matches = text_lower.match_indices(&q).count();
            search_count.set_text(&format!("{matches} matches"));
            if matches > 0
                && let Some(pos) = text_lower.find(&q)
            {
                *last_idx.borrow_mut() = pos;
                if !text_toggle.is_active() {
                    text_toggle.set_active(true);
                }
                let buf = text_view.buffer();
                let char_start = text_lower[..pos].chars().count() as i32;
                let char_end = char_start + q.chars().count() as i32;
                let start_it = buf.iter_at_offset(char_start);
                let mut end_it = buf.iter_at_offset(char_end);
                buf.select_range(&start_it, &end_it);
                text_view.scroll_to_iter(&mut end_it, 0.15, false, 0.0, 0.0);
            }
        });
    }

    let keys = gtk::EventControllerKey::new();
    {
        let cur_page = cur_page.clone();
        let scale = scale.clone();
        let redraw = redraw.clone();
        let search_toggle = search_toggle.clone();
        let win_weak = win.downgrade();
        keys.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gdk4::ModifierType::CONTROL_MASK);
            match key {
                gdk4::Key::Left | gdk4::Key::Page_Up => {
                    let idx = cur_page.get();
                    if idx > 0 {
                        cur_page.set(idx - 1);
                        redraw();
                    }
                    glib::Propagation::Stop
                }
                gdk4::Key::Right | gdk4::Key::Page_Down => {
                    let idx = cur_page.get();
                    if idx + 1 < total_pages {
                        cur_page.set(idx + 1);
                        redraw();
                    }
                    glib::Propagation::Stop
                }
                gdk4::Key::plus | gdk4::Key::equal if ctrl => {
                    scale.set((scale.get() + 0.25).clamp(0.5, 4.0));
                    redraw();
                    glib::Propagation::Stop
                }
                gdk4::Key::minus if ctrl => {
                    scale.set((scale.get() - 0.25).clamp(0.5, 4.0));
                    redraw();
                    glib::Propagation::Stop
                }
                gdk4::Key::f if ctrl => {
                    search_toggle.set_active(!search_toggle.is_active());
                    glib::Propagation::Stop
                }
                gdk4::Key::Escape => {
                    if search_toggle.is_active() {
                        search_toggle.set_active(false);
                    } else if let Some(w) = win_weak.upgrade() {
                        w.close();
                    }
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
    }
    win.add_controller(keys);
    Ok(win)
}
