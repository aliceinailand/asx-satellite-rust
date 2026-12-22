//! Page scroll controls (a11y): vertical strip on the right edge of the page.
//! Double-chevron icons → Home / End; single chevron → Page Up / Down.
//! Main-frame scroll only — cross-origin iframes use native bars.

use crate::shell::Shell;
use copper_core::TabId;
use copper_core::settings::keys;
use copper_engine::{Frames, InjectionTime, PageView, UserScript, World};
use copper_engine_webkitgtk::WebKitPage;
use gtk4 as gtk;
use gtk4::prelude::*;
use serde_json::Value as JsonValue;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub const HANDLER: &str = "asxScrollState";

pub fn scroll_strip_enabled(shell: &Shell) -> bool {
    shell.settings().bool_or(keys::A11Y_PAGE_SCROLL_STRIP, true)
}

/// Apply show/hide preference to every attached strip (live toggle; no tab reload).
pub fn refresh_tooltips(shell: &Shell) {
    let tips = crate::features::asx_tooltips::tooltips_enabled(shell);
    STRIPS.with(|m| {
        for ui in m.borrow().values() {
            for (btn, tip) in [
                (&ui.home, "Home — top of page"),
                (&ui.page_up, "Page up"),
                (&ui.page_down, "Page down"),
                (&ui.end, "End — bottom of page"),
            ] {
                btn.update_property(&[gtk::accessible::Property::Label(tip)]);
                btn.set_tooltip_text(if tips { Some(tip) } else { None });
            }
        }
    });
}

pub fn apply_global_preference(shell: &Shell) {
    let on = scroll_strip_enabled(shell);
    STRIPS.with(|m| {
        for ui in m.borrow().values() {
            if on {
                ui.strip.remove_css_class("user-disabled");
            } else {
                ui.strip.add_css_class("user-disabled");
                ui.strip.remove_css_class("visible");
            }
        }
    });
}

const MONITOR_JS: &str = r#"(function(){
  if (window.__asxScrollMonitor) return;
  window.__asxScrollMonitor = true;
  function report() {
    try {
      var doc = document.documentElement;
      var y = window.scrollY || doc.scrollTop || 0;
      var atTop = y <= 1;
      var atBottom = (y + window.innerHeight) >= (doc.scrollHeight - 1);
      var noOverflow = doc.scrollHeight <= window.innerHeight + 2;
      if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.asxScrollState) {
        window.webkit.messageHandlers.asxScrollState.postMessage(JSON.stringify({
          frame: "main", atTop: atTop, atBottom: atBottom, noOverflow: noOverflow
        }));
      }
    } catch (e) {}
  }
  window.addEventListener('scroll', report, { passive: true });
  window.addEventListener('resize', report);
  window.addEventListener('load', function(){ setTimeout(report, 100); });
  setTimeout(report, 50);
})();"#;

#[derive(Clone, Copy)]
enum ScrollKind {
    Home,
    PageUp,
    PageDown,
    End,
}

struct ArrowStrip {
    strip: gtk::Box,
    home: gtk::Button,
    page_up: gtk::Button,
    page_down: gtk::Button,
    end: gtk::Button,
}

thread_local! {
    static STRIPS: RefCell<HashMap<String, Rc<ArrowStrip>>> = RefCell::new(HashMap::new());
}

/// Inject monitor + register handler (strip attaches when the frame overlay is ready).
pub fn dress(shell: &Shell, id: &TabId, page: &WebKitPage) {
    let _ = shell;
    page.add_message_handler(HANDLER, &World::Page);
    let script = UserScript::new(MONITOR_JS)
        .at(InjectionTime::DocumentStart)
        .frames(Frames::TopOnly)
        .world(World::Page);
    let _ = page.add_user_script(&script);
    let _ = id;
}

/// Right-edge scroll strip on the tab's page frame.
pub fn attach(shell: &Shell, tab: &TabId, overlay: &gtk::Overlay) {
    if STRIPS.with(|m| m.borrow().contains_key(&tab.0)) {
        return;
    }
    let strip = gtk::Box::new(gtk::Orientation::Vertical, 4);
    strip.add_css_class("scroll-control-strip");

    let home = make_btn(
        shell,
        "go-top-symbolic",
        "scroll-arrow-home",
        "Home — top of page",
    );
    let page_up = make_btn(
        shell,
        "go-up-symbolic",
        "scroll-arrow-up",
        "Page up",
    );
    let page_down = make_btn(
        shell,
        "go-down-symbolic",
        "scroll-arrow-down",
        "Page down",
    );
    let end = make_btn(
        shell,
        "go-bottom-symbolic",
        "scroll-arrow-end",
        "End — bottom of page",
    );

    for b in [&home, &page_up, &page_down, &end] {
        strip.append(b);
    }

    wire_scroll(shell, tab, &home, ScrollKind::Home);
    wire_scroll(shell, tab, &page_up, ScrollKind::PageUp);
    wire_scroll(shell, tab, &page_down, ScrollKind::PageDown);
    wire_scroll(shell, tab, &end, ScrollKind::End);

    strip.set_halign(gtk::Align::End);
    strip.set_valign(gtk::Align::Center);
    strip.set_margin_end(8);
    strip.set_can_target(false);
    if !scroll_strip_enabled(shell) {
        strip.add_css_class("user-disabled");
    }
    overlay.add_overlay(&strip);

    let ui = Rc::new(ArrowStrip {
        strip,
        home,
        page_up,
        page_down,
        end,
    });

    STRIPS.with(|m| {
        m.borrow_mut().insert(tab.0.clone(), ui);
    });
}

pub fn detach(tab: &TabId) {
    STRIPS.with(|m| {
        m.borrow_mut().remove(&tab.0);
    });
}

pub fn on_message(shell: &Shell, tab: &TabId, body: &JsonValue) {
    if !scroll_strip_enabled(shell) {
        return;
    }
    let Some((at_top, at_bottom, no_overflow)) = parse_body(body) else {
        return;
    };
    STRIPS.with(|m| {
        let Some(ui) = m.borrow().get(&tab.0).cloned() else {
            return;
        };
        if no_overflow {
            set_strip_visible(&ui, false);
            return;
        }
        set_strip_visible(&ui, true);
        ui.home.set_sensitive(!at_top);
        ui.page_up.set_sensitive(!at_top);
        ui.page_down.set_sensitive(!at_bottom);
        ui.end.set_sensitive(!at_bottom);
    });
}

fn parse_body(body: &JsonValue) -> Option<(bool, bool, bool)> {
    let obj = if let Some(s) = body.as_str() {
        serde_json::from_str::<JsonValue>(s).ok()?
    } else {
        body.clone()
    };
    let at_top = obj.get("atTop")?.as_bool()?;
    let at_bottom = obj.get("atBottom")?.as_bool()?;
    let no_overflow = obj
        .get("noOverflow")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Some((at_top, at_bottom, no_overflow))
}

fn make_btn(shell: &Shell, icon: &str, extra_class: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("scroll-arrow");
    b.add_css_class(extra_class);
    b.add_css_class("flat");
    crate::features::asx_tooltips::wire_control(shell, &b, tip, tip);
    b.set_focus_on_click(true);
    b.set_can_target(true);
    b.set_sensitive(true);
    b
}

fn set_strip_visible(ui: &ArrowStrip, on: bool) {
    if on {
        ui.strip.add_css_class("visible");
        ui.strip.set_can_target(true);
        for b in [&ui.home, &ui.page_up, &ui.page_down, &ui.end] {
            b.set_can_target(true);
        }
    } else {
        ui.strip.remove_css_class("visible");
        ui.strip.set_can_target(false);
        for b in [&ui.home, &ui.page_up, &ui.page_down, &ui.end] {
            b.set_can_target(false);
        }
    }
}

fn wire_scroll(shell: &Shell, tab: &TabId, btn: &gtk::Button, kind: ScrollKind) {
    let weak = shell.downgrade();
    let tid = tab.clone();
    btn.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        let Some(page) = s.slot(&tid).map(|slot| slot.page.clone()) else {
            return;
        };
        let js = scroll_js(kind);
        glib::spawn_future_local(async move {
            let _ = PageView::eval(&page, js, &World::Page).await;
        });
    });
}

fn scroll_js(kind: ScrollKind) -> &'static str {
    match kind {
        ScrollKind::Home => "window.scrollTo({top:0,left:0,behavior:'instant'})",
        ScrollKind::End => {
            "var d=document.documentElement;window.scrollTo({top:d.scrollHeight,left:0,behavior:'instant'})"
        }
        ScrollKind::PageUp => {
            "window.scrollBy({top:-(window.innerHeight*0.9),left:0,behavior:'instant'})"
        }
        ScrollKind::PageDown => {
            "window.scrollBy({top:(window.innerHeight*0.9),left:0,behavior:'instant'})"
        }
    }
}