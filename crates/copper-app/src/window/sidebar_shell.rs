//! Sidebar container with a collapsed measure override.
//!
//! GTK4 paned overflow expands the start child to its *measured* minimum even
//! when `set_position(48)` and `shrink_start_child(true)` are set. Hiding
//! labels helps; icon rows can still measure >48. This widget hardcodes
//! horizontal min = natural = [`COLLAPSED_WIDTH`] when collapsed so the paned
//! cannot push the strip open again (Brave deep-research 2026-12-17).

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use std::cell::Cell;

use super::column::COLLAPSED_WIDTH;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct SidebarShell {
        pub collapsed: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SidebarShell {
        const NAME: &'static str = "AsxSidebarShell";
        type Type = super::SidebarShell;
        type ParentType = gtk4::Box;
    }

    impl ObjectImpl for SidebarShell {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_orientation(gtk4::Orientation::Vertical);
            obj.set_hexpand(false);
            obj.add_css_class("copper-column");
        }
    }

    impl WidgetImpl for SidebarShell {
        fn measure(
            &self,
            orientation: gtk4::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            if self.collapsed.get() && orientation == gtk4::Orientation::Horizontal {
                let w = COLLAPSED_WIDTH;
                return (w, w, -1, -1);
            }
            self.parent_measure(orientation, for_size)
        }
    }

    impl BoxImpl for SidebarShell {}
}

glib::wrapper! {
    pub struct SidebarShell(ObjectSubclass<imp::SidebarShell>)
        @extends gtk4::Box, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Orientable;
}

impl SidebarShell {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn set_collapsed(&self, collapsed: bool) {
        if self.imp().collapsed.replace(collapsed) != collapsed {
            self.queue_resize();
        }
    }

    pub fn is_collapsed(&self) -> bool {
        self.imp().collapsed.get()
    }
}

impl Default for SidebarShell {
    fn default() -> Self {
        Self::new()
    }
}
