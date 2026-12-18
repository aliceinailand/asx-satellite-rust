//! Conditional page scroll arrows (a11y): fixed 36px targets for Page Up/Down
//! and Home/End. Main-frame scroll only — cross-origin iframes use native bars.

use crate::shell::Shell;
use copper_core::TabId;
use copper_engine::{Frames, InjectionTime, PageView, UserScript, World};
use copper_engine_webkitgtk::WebKitPage;
use gtk4 as gtk;
use gtk4::prelude::*;
use serde_json::Value as JsonValue;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub const HANDLER: &str = "asxScrollState";

const MONITOR_JS: &str = r#"(function(){
  if (window.__asxScrollMonitor) return;
  window.__asxScrollMonitor = true;
  function report() {
    try {
      var doc = document.documentElement;
      var atTop = window.scrollY <= 1;
      var atBottom = (window.scrollY + window.innerHeight) >= (doc.scrollHeight - 1);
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

struct ArrowPair {
    up: gtk::Button,
    down: gtk::Button,
}

thread_local! {
    static ARROWS: RefCell<HashMap<String, Rc<ArrowPair>>> = RefCell::new(HashMap::new());
}

/// Inject monitor + register handler (arrows attach when the frame overlay is ready).
pub fn dress(shell: &Shell, id: &TabId, page: &WebKitPage) {
    let _ = shell;
    page.add_message_handler(HANDLER, &World::Page);
    let script = UserScript::new(MONITOR_JS)
        .at(InjectionTime::DocumentStart)
        .frames(Frames::TopOnly)
        .world(World::Page);
    let _ = page.add_user_script(&script);
    // Overlay widgets are added from page_added once GtkFrame exists.
    let _ = id;
}

/// Attach up/down overlays on the tab's page frame.
pub fn attach(shell: &Shell, tab: &TabId, overlay: &gtk::Overlay) {
    if ARROWS.with(|m| m.borrow().contains_key(&tab.0)) {
        return;
    }
    let up = make_arrow("go-up-symbolic", "scroll-arrow-up", "Page up (double-click: top)");
    let down = make_arrow(
        "go-down-symbolic",
        "scroll-arrow-down",
        "Page down (double-click: bottom)",
    );
    up.set_valign(gtk::Align::Start);
    up.set_halign(gtk::Align::End);
    up.set_margin_top(12);
    up.set_margin_end(12);
    down.set_valign(gtk::Align::End);
    down.set_halign(gtk::Align::End);
    down.set_margin_bottom(12);
    down.set_margin_end(12);

    wire_click(shell, tab, &up, -1);
    wire_click(shell, tab, &down, 1);

    overlay.add_overlay(&up);
    overlay.add_overlay(&down);

    let pair = Rc::new(ArrowPair { up, down });
    ARROWS.with(|m| {
        m.borrow_mut().insert(tab.0.clone(), pair);
    });
}

pub fn detach(tab: &TabId) {
    ARROWS.with(|m| {
        m.borrow_mut().remove(&tab.0);
    });
}

pub fn on_message(shell: &Shell, tab: &TabId, body: &JsonValue) {
    let _ = shell;
    let parsed = parse_body(body);
    let Some((at_top, at_bottom, no_overflow)) = parsed else {
        return;
    };
    ARROWS.with(|m| {
        let Some(pair) = m.borrow().get(&tab.0).cloned() else {
            return;
        };
        if no_overflow {
            set_visible_class(&pair.up, false);
            set_visible_class(&pair.down, false);
            return;
        }
        set_visible_class(&pair.up, !at_top);
        set_visible_class(&pair.down, !at_bottom);
    });
}

fn parse_body(body: &JsonValue) -> Option<(bool, bool, bool)> {
    // Handler may deliver a JSON string or an object.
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

fn make_arrow(icon: &str, extra_class: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("scroll-arrow");
    b.add_css_class(extra_class);
    b.add_css_class("flat");
    b.set_tooltip_text(Some(tip));
    b.update_property(&[gtk::accessible::Property::Label(tip)]);
    b.set_focus_on_click(true);
    // Hidden until first scroll report (opacity via CSS; not clickable).
    b.remove_css_class("visible");
    b.set_can_target(false);
    b
}

fn set_visible_class(btn: &gtk::Button, on: bool) {
    if on {
        btn.add_css_class("visible");
        btn.set_can_target(true);
    } else {
        btn.remove_css_class("visible");
        btn.set_can_target(false);
    }
}

fn wire_click(shell: &Shell, tab: &TabId, btn: &gtk::Button, direction: i32) {
    let click = gtk::GestureClick::new();
    click.set_button(1);
    let weak = shell.downgrade();
    let tid = tab.clone();
    click.connect_released(move |_g, n_presses, _x, _y| {
        let Some(s) = weak.upgrade() else { return };
        let Some(page) = s.slot(&tid).map(|slot| slot.page.clone()) else {
            return;
        };
        let js = if n_presses >= 2 {
            if direction < 0 {
                "window.scrollTo({top:0,behavior:'smooth'})"
            } else {
                "window.scrollTo({top:document.documentElement.scrollHeight,behavior:'smooth'})"
            }
        } else if direction < 0 {
            "window.scrollBy({top:-(window.innerHeight*0.9),behavior:'smooth'})"
        } else {
            "window.scrollBy({top:(window.innerHeight*0.9),behavior:'smooth'})"
        };
        glib::spawn_future_local(async move {
            let _ = PageView::eval(&page, js, &World::Page).await;
        });
    });
    btn.add_controller(click);
}
