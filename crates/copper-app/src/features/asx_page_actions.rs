//! Tab-context verbs: Save Page (HTML / MHTML / PDF modal); eyedropper stays
//! on the page right-click action only (not the menu panel).
//!
//! Eyedropper reads the rendered bitmap via [`PageView::snapshot_bitmap`]
//! (WebKitGTK 6 / GTK4 `GdkTexture` → RGBA8). No JS `getComputedStyle`.

use crate::actions::{Command, register_action, register_command};
use crate::shell::{GtkShell, Shell};
use copper_engine::PageView;
use gtk4 as gtk;
use gtk4::gdk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

fn save_page(shell: &Shell) {
    if shell.active_id().is_none() {
        shell.toast("No active tab");
        return;
    }
    let d = adw::AlertDialog::new(
        Some("Save Page"),
        Some("Choose a format for this tab."),
    );
    d.add_responses(&[
        ("cancel", "Cancel"),
        ("html", "HTML"),
        ("mhtml", "MHTML"),
        ("pdf", "PDF"),
    ]);
    d.set_default_response(Some("html"));
    d.set_close_response("cancel");
    let weak = shell.downgrade();
    d.connect_response(None, move |_, r| {
        let Some(s) = weak.upgrade() else { return };
        use crate::features::asx_content::{ExportFmt, export_active};
        match r {
            "html" => export_active(&s, ExportFmt::Html),
            "mhtml" => export_active(&s, ExportFmt::Mhtml),
            "pdf" => export_active(&s, ExportFmt::Pdf),
            _ => {}
        }
    });
    let parent = shell
        .window()
        .visible_dialog()
        .map(|dlg| dlg.upcast::<gtk::Widget>())
        .unwrap_or_else(|| shell.window().clone().upcast());
    d.present(Some(&parent));
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (u16, u8, u8) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f64::EPSILON {
        return (0, 0, (l * 100.0).round() as u8);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rf).abs() < f64::EPSILON {
        ((gf - bf) / d) + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < f64::EPSILON {
        ((bf - rf) / d) + 2.0
    } else {
        ((rf - gf) / d) + 4.0
    } / 6.0;
    (
        (h * 360.0).round() as u16,
        (s * 100.0).round() as u8,
        (l * 100.0).round() as u8,
    )
}

fn show_color_popover(shell: &Shell, x: f64, y: f64, r: u8, g: u8, b: u8) {
    let hex = format!("#{r:02x}{g:02x}{b:02x}");
    let rgb = format!("rgb({r}, {g}, {b})");
    let (h, s, l) = rgb_to_hsl(r, g, b);
    let hsl = format!("hsl({h}, {s}%, {l}%)");

    if let Some(display) = gdk::Display::default() {
        display.clipboard().set_text(&hex);
    }

    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
    box_.set_margin_top(10);
    box_.set_margin_bottom(10);
    box_.set_margin_start(12);
    box_.set_margin_end(12);

    let swatch = gtk::DrawingArea::new();
    swatch.set_content_width(28);
    swatch.set_content_height(28);
    let (cr, cg, cb) = (r, g, b);
    swatch.set_draw_func(move |_, cr_ctx, w, h| {
        cr_ctx.set_source_rgb(cr as f64 / 255.0, cg as f64 / 255.0, cb as f64 / 255.0);
        cr_ctx.rectangle(0.0, 0.0, w as f64, h as f64);
        let _ = cr_ctx.fill();
    });

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.append(&swatch);
    let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let hex_l = gtk::Label::new(Some(&hex));
    hex_l.add_css_class("monospace");
    hex_l.set_xalign(0.0);
    let rgb_l = gtk::Label::new(Some(&rgb));
    rgb_l.add_css_class("dim-label");
    rgb_l.set_xalign(0.0);
    let hsl_l = gtk::Label::new(Some(&hsl));
    hsl_l.add_css_class("dim-label");
    hsl_l.set_xalign(0.0);
    labels.append(&hex_l);
    labels.append(&rgb_l);
    labels.append(&hsl_l);
    row.append(&labels);
    box_.append(&row);

    let btns = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let copy_hex = gtk::Button::with_label("Copy HEX");
    let copy_rgb = gtk::Button::with_label("Copy RGB");
    btns.append(&copy_hex);
    btns.append(&copy_rgb);
    box_.append(&btns);

    let pop = gtk::Popover::new();
    pop.set_child(Some(&box_));
    pop.set_autohide(true);
    pop.set_has_arrow(true);
    pop.set_parent(shell.window().upcast_ref::<gtk::Widget>());
    // Position near click in window coords when possible; fall back to pointing.
    let rect = gdk::Rectangle::new(x.round() as i32, y.round() as i32, 1, 1);
    pop.set_pointing_to(Some(&rect));

    let hex_c = hex.clone();
    let rgb_c = rgb.clone();
    let pop_hex = pop.clone();
    let pop_rgb = pop.clone();
    let weak_hex = shell.downgrade();
    let weak_rgb = shell.downgrade();
    copy_hex.connect_clicked(move |_| {
        if let Some(d) = gdk::Display::default() {
            d.clipboard().set_text(&hex_c);
        }
        pop_hex.popdown();
        if let Some(s) = weak_hex.upgrade() {
            flash_copied(&s);
        }
    });
    copy_rgb.connect_clicked(move |_| {
        if let Some(d) = gdk::Display::default() {
            d.clipboard().set_text(&rgb_c);
        }
        pop_rgb.popdown();
        if let Some(s) = weak_rgb.upgrade() {
            flash_copied(&s);
        }
    });

    pop.popup();
}

fn flash_copied(shell: &Shell) {
    let t = adw::Toast::new("Copied to clipboard");
    t.set_timeout(2);
    shell.ui().toasts.add_toast(t);
}

fn eyedropper(shell: &Shell) {
    let Some(page) = shell.active_page() else {
        shell.toast("No active tab");
        return;
    };
    let widget = page.widget();
    let Some(view) = widget.downcast_ref::<webkit6::WebView>() else {
        shell.toast("Eyedropper: no WebView");
        return;
    };

    shell.toast("Eyedropper: click a pixel (Esc cancels)");

    let crosshair = gdk::Cursor::from_name("crosshair", None);
    view.set_cursor(crosshair.as_ref());

    let click = gtk::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);

    let armed = Rc::new(Cell::new(true));
    let weak = shell.downgrade();
    let page_clone = page.clone();
    let view_for_restore = view.clone();
    let click_ctrl = click.clone();

    // Esc cancels via a one-shot key controller on the window.
    let esc = gtk::EventControllerKey::new();
    esc.set_propagation_phase(gtk::PropagationPhase::Capture);
    let esc_ctrl = esc.clone();

    {
        let armed = armed.clone();
        let view_esc = view.clone();
        let click_esc = click.clone();
        let weak_esc = shell.downgrade();
        let esc_ctrl = esc_ctrl.clone();
        esc.connect_key_pressed(move |_, key, _, _| {
            if key != gdk::Key::Escape || !armed.get() {
                return glib::Propagation::Proceed;
            }
            armed.set(false);
            view_esc.set_cursor(None);
            view_esc.remove_controller(&click_esc);
            if let Some(s) = weak_esc.upgrade() {
                s.window().remove_controller(&esc_ctrl);
                s.toast("Eyedropper cancelled");
            }
            glib::Propagation::Stop
        });
    }

    click.connect_pressed(move |gesture, _n, x, y| {
        if !armed.get() {
            return;
        }
        armed.set(false);
        gesture.set_state(gtk::EventSequenceState::Claimed);
        view_for_restore.set_cursor(None);
        view_for_restore.remove_controller(&click_ctrl);
        if let Some(s) = weak.upgrade() {
            s.window().remove_controller(&esc_ctrl);
        }

        let weak = weak.clone();
        let page = page_clone.clone();
        // Logical click → device pixels via view_size vs bitmap size.
        let (vx, vy) = (x, y);
        glib::spawn_future_local(async move {
            let bitmap = match PageView::snapshot_bitmap(&page).await {
                Ok(b) => b,
                Err(e) => {
                    if let Some(s) = weak.upgrade() {
                        s.toast(&format!("Eyedropper snapshot failed: {e}"));
                    }
                    return;
                }
            };
            let (vw, vh) = page.view_size();
            if vw == 0 || vh == 0 || bitmap.width == 0 || bitmap.height == 0 {
                if let Some(s) = weak.upgrade() {
                    s.toast("Eyedropper: empty viewport");
                }
                return;
            }
            let scale_x = bitmap.width as f64 / vw as f64;
            let scale_y = bitmap.height as f64 / vh as f64;
            let px = (vx * scale_x).floor() as u32;
            let py = (vy * scale_y).floor() as u32;
            if px >= bitmap.width || py >= bitmap.height {
                if let Some(s) = weak.upgrade() {
                    s.toast("Eyedropper: click outside viewport");
                }
                return;
            }
            let Some(row) = bitmap.row(py) else {
                if let Some(s) = weak.upgrade() {
                    s.toast("Eyedropper: row missing");
                }
                return;
            };
            let i = (px as usize) * 4;
            if i + 2 >= row.len() {
                if let Some(s) = weak.upgrade() {
                    s.toast("Eyedropper: pixel OOB");
                }
                return;
            }
            let (r, g, b) = (row[i], row[i + 1], row[i + 2]);
            let Some(s) = weak.upgrade() else { return };
            // Approximate window-local point for popover (widget origin + click).
            let (ox, oy) = page
                .widget()
                .translate_coordinates(s.window().upcast_ref::<gtk::Widget>(), vx, vy)
                .unwrap_or((vx, vy));
            show_color_popover(&s, ox, oy, r, g, b);
        });
    });

    view.add_controller(click);
    shell.window().add_controller(esc);
}

pub fn register(shell: &Shell) {
    register_action(shell, "save-page", &["<Control><Shift>s"], save_page);
    // Eyedropper: action kept for page right-click only — no chrome / palette.
    register_action(shell, "eyedropper", &[], eyedropper);
    register_command(
        shell,
        Command::new("save-page", "Save Page", "document-save-symbolic", save_page)
            .shortcut("Ctrl+Shift+S"),
    );
}

#[allow(dead_code)]
fn _default_dir() -> PathBuf {
    copper_core::platform::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Downloads")
}
