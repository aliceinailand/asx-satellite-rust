//! RTL tab strip — `ui.reading_direction` (Settings) + experimental flags.

use crate::shell::{GtkShell, Shell};
use crate::window::Ui;
use copper_core::settings::TabsPosition;
use copper_engine::{Frames, InjectionTime, PageView, UserScript};
use copper_engine_webkitgtk::WebKitPage;
use gtk4::prelude::*;
use gtk4 as gtk;

const FORCE_PAGE_RTL_JS: &str = r#"(function(){
  if (window.__asxForcePageRtl) return;
  window.__asxForcePageRtl = true;
  try {
    var el = document.documentElement;
    if (el) el.setAttribute('dir', 'rtl');
  } catch (e) {}
})();"#;

pub fn gtk_locale_is_rtl() -> bool {
    gtk::Widget::default_direction() == gtk::TextDirection::Rtl
}

pub fn effective(shell: &Shell) -> bool {
    shell
        .settings()
        .rtl_tabs_effective_for(gtk_locale_is_rtl())
}

pub fn dress_page_force_rtl(shell: &Shell, page: &WebKitPage) {
    if !shell.settings().flags_force_page_rtl() {
        return;
    }
    let script = UserScript::new(FORCE_PAGE_RTL_JS)
        .at(InjectionTime::DocumentStart)
        .frames(Frames::All);
    let _ = page.add_user_script(&script);
}

pub fn sync_chrome(shell: &Shell, ui: &Ui) {
    let on = effective(shell);
    let dir = if on {
        gtk::TextDirection::Rtl
    } else {
        gtk::TextDirection::Ltr
    };
    let layout = ui.layout();
    if layout.is_bar() {
        ui.topbar.set_tab_strip_direction(dir);
    }
    if layout.is_side() {
        ui.column.set_tab_strip_direction(dir);
    }
    for w in [
        ui.column.widget.upcast_ref::<gtk::Widget>(),
        ui.topbar.widget.upcast_ref::<gtk::Widget>(),
    ] {
        if on {
            w.add_css_class("asx-rtl-tabs");
        } else {
            w.remove_css_class("asx-rtl-tabs");
        }
    }
    if on && layout == TabsPosition::Left {
        tracing::debug!(
            "rtl-tabs: vertical strip on Left; Tabs Right mirrors reach for RTL leading edge"
        );
    }
    ui.column.rebuild_tabs(shell);
    if layout.is_bar() {
        ui.topbar.rebuild_tabs(shell);
    }
}

pub fn on_startup(shell: &Shell) {
    if effective(shell) {
        sync_chrome(shell, shell.ui());
    }
}

pub fn set_reading_direction(shell: &Shell, value: &str) {
    use copper_core::settings::ReadingDirection;
    let Some(dir) = ReadingDirection::parse(value) else {
        shell.toast("Invalid reading direction");
        return;
    };
    shell.update_settings(|st| st.set_reading_direction(dir));
    sync_chrome(shell, shell.ui());
    shell.toast("Reading position saved");
    if let Some(id) = shell.active_id() {
        shell.reload(&id);
    }
}