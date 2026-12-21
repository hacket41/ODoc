//! A column that stays centred and no wider than reads well.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::Cell;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ClampLayout {
        pub width: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ClampLayout {
        const NAME: &'static str = "OdocClampLayout";
        type Type = super::ClampLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for ClampLayout {}

    impl LayoutManagerImpl for ClampLayout {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, widget: &gtk::Widget, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = widget.first_child() else { return (0, 0, -1, -1) };
            let across = if orientation == gtk::Orientation::Vertical { for_size.min(self.width.get()) } else { for_size };
            let (min, natural, _, _) = child.measure(orientation, across);
            (min, natural, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _: i32) {
            let Some(child) = widget.first_child() else { return };
            let least = child.measure(gtk::Orientation::Horizontal, -1).0;
            let inner = width.min(self.width.get()).max(least);
            child.size_allocate(&gtk::Allocation::new((width - inner) / 2, 0, inner, height), -1);
        }
    }
}

glib::wrapper! {
    pub struct ClampLayout(ObjectSubclass<imp::ClampLayout>) @extends gtk::LayoutManager;
}

pub fn clamp(child: &impl IsA<gtk::Widget>, width: i32) -> gtk::Box {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let layout: ClampLayout = glib::Object::new();
    layout.imp().width.set(width);
    outer.set_layout_manager(Some(layout));
    outer.append(child);
    outer
}
