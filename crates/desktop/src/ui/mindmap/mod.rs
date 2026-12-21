mod canvas;
mod layout;

use super::widgets::{label, row, small_button, swatch, when_seen};
use crate::app::{App, Event};
use agent_core::note::NoteKind;
use canvas::Canvas;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let canvas = Canvas::new();
    canvas.update_property(&[gtk::accessible::Property::Label("Mind map of your notes. The Library lists the same notes.")]);
    canvas.set_light(app.config.borrow().is_light());
    pointer_input(app, &canvas);

    // Filters double as the legend.
    let legend = row(2);
    legend.add_css_class("map-bar");
    legend.set_halign(gtk::Align::Start);
    legend.set_valign(gtk::Align::Start);
    for kind in NoteKind::ALL {
        let inner = row(7);
        inner.append(&swatch(kind));
        inner.append(&label(kind.folder(), "chip-label"));
        let toggle = gtk::ToggleButton::builder().child(&inner).active(true).css_classes(["chip", "filter"]).build();
        toggle.set_tooltip_text(Some(&format!("Show or hide {}", kind.folder().to_lowercase())));
        let (app, canvas) = (app.clone(), canvas.clone());
        toggle.connect_toggled(move |t| {
            {
                let mut map = canvas.map().borrow_mut();
                if t.is_active() { map.hidden.remove(&kind) } else { map.hidden.insert(kind) };
            }
            canvas.rebuild(&app.notes.borrow());
            canvas.wake();
        });
        legend.append(&toggle);
    }

    let tools = row(2);
    tools.add_css_class("map-bar");
    tools.set_halign(gtk::Align::End);
    tools.set_valign(gtk::Align::End);
    for (name, factor) in [("Zoom out", 1.0 / 1.4), ("Zoom in", 1.4)] {
        let zoom = small_button(name, name);
        let canvas = canvas.clone();
        zoom.connect_clicked(move |_| {
            let (w, h) = canvas.size();
            canvas.map().borrow_mut().zoom_at(factor, w / 2.0, h / 2.0, (w, h));
            canvas.wake();
        });
        tools.append(&zoom);
    }
    let fit = small_button("Fit", "Show everything");
    {
        let canvas = canvas.clone();
        fit.connect_clicked(move |_| {
            canvas.map().borrow_mut().fit(canvas.size());
            canvas.wake();
        });
    }
    tools.append(&fit);
    let open = small_button("Open in Obsidian", "Open the same map as an Obsidian canvas");
    {
        let app = app.clone();
        open.connect_clicked(move |_| app.open_in_obsidian(Path::new(obsidian_store::canvas::FILE)));
    }
    tools.append(&open);

    {
        let canvas = canvas.clone();
        when_seen(app, &canvas.clone(), Event::Notes, move |app| {
            canvas.rebuild(&app.notes.borrow());
            canvas.wake();
        });
    }
    {
        let canvas = canvas.clone();
        app.listen(move |app, event| match event {
            Event::Theme => canvas.set_light(app.config.borrow().is_light()),
            Event::Fonts => canvas.fonts_changed(),
            _ => {}
        });
    }

    let page = gtk::Overlay::builder().child(&canvas).build();
    page.add_overlay(&legend);
    page.add_overlay(&tools);
    page.upcast()
}

fn pointer_input(app: &Rc<App>, canvas: &Canvas) {
    let pointer = Rc::new(Cell::new((0.0, 0.0)));

    let motion = gtk::EventControllerMotion::new();
    {
        let (canvas, pointer) = (canvas.clone(), pointer.clone());
        motion.connect_motion(move |_, x, y| {
            pointer.set((x, y));
            let mut map = canvas.map().borrow_mut();
            let hover = if map.grabbed.is_some() { map.grabbed } else { map.at(x, y, canvas.size()) };
            if hover != map.hover {
                map.hover = hover;
                drop(map);
                canvas.set_cursor_from_name(hover.map(|_| "pointer"));
                canvas.wake();
            }
        });
    }
    {
        let canvas = canvas.clone();
        motion.connect_leave(move |_| {
            // Without this the map stays dimmed around the last node.
            let left = canvas.map().borrow_mut().hover.take().is_some();
            if left {
                canvas.set_cursor_from_name(None);
                canvas.wake();
            }
        });
    }
    canvas.add_controller(motion);

    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let canvas = canvas.clone();
        scroll.connect_scroll(move |scroll, _, dy| {
            // A wheel counts in clicks, a touchpad in pixels.
            let dy = if scroll.unit() == gdk::ScrollUnit::Surface { dy / 40.0 } else { dy };
            let (x, y) = pointer.get();
            canvas.map().borrow_mut().zoom_at(0.85_f64.powf(dy), x, y, canvas.size());
            canvas.wake();
            glib::Propagation::Stop
        });
    }
    canvas.add_controller(scroll);

    // Where the node or the view was when a drag began.
    let origin = Rc::new(Cell::new((0.0, 0.0)));
    let drag = gtk::GestureDrag::builder().button(gdk::BUTTON_PRIMARY).build();
    {
        let (canvas, origin) = (canvas.clone(), origin.clone());
        drag.connect_drag_begin(move |_, x, y| {
            let mut map = canvas.map().borrow_mut();
            map.grabbed = map.at(x, y, canvas.size()).filter(|i| *i != 0);
            origin.set(match map.grabbed {
                Some(i) => (map.nodes[i].x, map.nodes[i].y),
                None => map.view.pan,
            });
        });
    }
    {
        let canvas = canvas.clone();
        drag.connect_drag_update(move |_, dx, dy| {
            let (x, y) = origin.get();
            let mut map = canvas.map().borrow_mut();
            match map.grabbed {
                // A click is rarely perfectly still.
                Some(_) if dx.hypot(dy) < 4.0 => return,
                Some(i) => {
                    let zoom = map.view.zoom;
                    map.drag_to(i, x + dx / zoom, y + dy / zoom);
                }
                None => map.pan_to(x + dx, y + dy),
            }
            drop(map);
            canvas.wake();
        });
    }
    {
        let (canvas, app) = (canvas.clone(), app.clone());
        drag.connect_drag_end(move |_, dx, dy| {
            let mut map = canvas.map().borrow_mut();
            let node = map.grabbed.take().filter(|_| dx.hypot(dy) < 4.0);
            let clicked = node.map(|i| &map.nodes[i]).filter(|n| n.is_note).map(|n| n.label.clone());
            drop(map);
            if let Some(title) = clicked {
                app.open_note(&title);
            }
        });
    }
    canvas.add_controller(drag);
}
