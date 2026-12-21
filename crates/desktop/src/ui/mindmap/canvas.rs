//! Draws the map. Dots and lines are render nodes, which the graphics card
//! draws. Lines are thin turned rectangles: GTK draws paths on the processor,
//! and a frame took 25 times as long with them.

use super::layout::{Map, DIM};
use crate::theme::kind_color;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, graphene, gsk, pango};
use std::cell::{Cell, RefCell};

const LABEL_WIDTH: i32 = 150;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub map: RefCell<Map>,
        pub light: Cell<bool>,
        /// Shaped labels. Shaping text for every frame is slow.
        labels: RefCell<Vec<Option<pango::Layout>>>,
        ticking: Cell<bool>,
        last: Cell<i64>,
        /// The map with notes was seen once. From then on the view is the user's.
        seen: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "OdocCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Canvas {}

    impl WidgetImpl for Canvas {
        fn unmap(&self) {
            self.parent_unmap();
            self.last.set(0);
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            self.first_look();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            draw(self, snapshot);
        }
    }

    impl Canvas {
        pub fn forget_labels(&self) {
            self.labels.borrow_mut().clear();
        }

        /// Arranges the map out of sight, so the first view is a finished one.
        pub fn first_look(&self) {
            let size = self.obj().size();
            let mut map = self.map.borrow_mut();
            if self.seen.get() || size.0 < 1.0 || map.nodes.is_empty() {
                return;
            }
            self.seen.set(map.nodes.iter().any(|n| n.is_note));
            map.arrange();
            map.fit(size);
            map.view = map.goal;
        }

        /// Runs the clock until the map is at rest. At rest it costs nothing.
        pub fn wake(&self) {
            let widget = self.obj();
            if !gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations()) {
                self.map.borrow_mut().settle();
                let crowded = self.crowded();
                self.map.borrow_mut().ease_names(&crowded, f64::MAX);
                return widget.queue_draw();
            }
            if self.ticking.replace(true) {
                return;
            }
            self.last.set(0);
            widget.add_tick_callback(|widget, clock| {
                let this = widget.imp();
                let now = clock.frame_time();
                let last = this.last.replace(now);
                let passed = if last == 0 { 1.0 / 60.0 } else { (now - last) as f64 / 1e6 };
                let mut moving = this.map.borrow_mut().advance(passed);
                let crowded = this.crowded();
                moving |= this.map.borrow_mut().ease_names(&crowded, passed);
                widget.queue_draw();
                this.ticking.set(moving);
                if moving { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
            });
        }

        /// Which names would cover one that matters more. Categories come first,
        /// then notes in their order, so the choice does not flicker.
        pub fn crowded(&self) -> Vec<bool> {
            let map = self.map.borrow();
            let size = self.obj().size();
            let scale = dot_scale(&map);
            let mut taken: Vec<graphene::Rect> = vec![];
            let mut crowded = vec![false; map.nodes.len()];
            // With the zoom this far out only categories are named.
            let shown = |i: &usize| !map.nodes[*i].is_note || map.view.zoom > 0.55;
            let (notes, hubs): (Vec<usize>, Vec<usize>) = (0..map.nodes.len()).filter(shown).partition(|i| map.nodes[*i].is_note);
            for i in hubs.into_iter().chain(notes) {
                let n = &map.nodes[i];
                let (x, y) = map.place(n, size);
                if x < 0.0 || y < 0.0 || x > size.0 || y > size.1 {
                    continue;
                }
                let (w, h) = self.label(i, &n.label, !n.is_note).pixel_size();
                let (w, h) = (w as f32, h as f32);
                let place = graphene::Rect::new(x as f32 - w / 2.0, (y + n.radius * scale + 5.0) as f32, w, h);
                crowded[i] = taken.iter().any(|t| t.intersection(&place).is_some());
                if !crowded[i] {
                    taken.push(place);
                }
            }
            crowded
        }

        fn label(&self, i: usize, text: &str, strong: bool) -> pango::Layout {
            let mut labels = self.labels.borrow_mut();
            if labels.len() <= i {
                labels.resize(i + 1, None);
            }
            labels[i]
                .get_or_insert_with(|| {
                    let layout = self.obj().create_pango_layout(Some(text));
                    let attrs = pango::AttrList::new();
                    attrs.insert(pango::AttrFloat::new_scale(if strong { 0.93 } else { 0.82 }));
                    if strong {
                        attrs.insert(pango::AttrInt::new_weight(pango::Weight::Medium));
                    }
                    layout.set_attributes(Some(&attrs));
                    layout.set_width(LABEL_WIDTH * pango::SCALE);
                    layout.set_ellipsize(pango::EllipsizeMode::End);
                    layout.set_alignment(pango::Alignment::Center);
                    layout
                })
                .clone()
        }
    }

    /// Dots grow with the zoom, but slower than the space between them.
    fn dot_scale(map: &Map) -> f64 {
        map.view.zoom.sqrt().clamp(0.7, 1.6)
    }

    pub fn draw(this: &Canvas, snapshot: &gtk::Snapshot) {
        let widget = this.obj();
        let size = widget.size();
        let (w, h) = size;
        let (map, light) = (this.map.borrow(), this.light.get());
        let ink = widget.color();
        let color = |node: usize| map.nodes[node].kind.map_or(ink, |k| gdk::RGBA::parse(kind_color(k, light)).unwrap_or(ink));
        let faded = |c: gdk::RGBA, alpha: f64| c.with_alpha(alpha as f32);
        let places: Vec<(f64, f64)> = map.nodes.iter().map(|n| map.place(n, size)).collect();
        let seen = |i: usize| map.nodes[i].light * map.nodes[i].grown();

        for &(a, b) in &map.edges {
            let ((ax, ay), (bx, by)) = (places[a], places[b]);
            let outside = ax.max(bx) < 0.0 || ay.max(by) < 0.0 || ax.min(bx) > w || ay.min(by) > h;
            // Only the lines of the node under the pointer stay lit.
            let on = map.hover.is_none_or(|h| h == a || h == b);
            let alpha = if on { seen(a).min(seen(b)) } else { seen(a).min(seen(b)).min(DIM) };
            if outside || alpha < 0.01 {
                continue;
            }
            let cross = map.nodes[a].is_note;
            let strength = if on && map.hover.is_some() { 0.8 } else if cross { 0.22 } else { 0.4 };
            snapshot.save();
            snapshot.translate(&graphene::Point::new(ax as f32, ay as f32));
            snapshot.rotate((by - ay).atan2(bx - ax).to_degrees() as f32);
            let line = graphene::Rect::new(0.0, -0.5, (bx - ax).hypot(by - ay) as f32, 1.0);
            snapshot.append_color(&faded(color(b), alpha * strength), &line);
            snapshot.restore();
        }

        let scale = dot_scale(&map);
        for (i, n) in map.nodes.iter().enumerate() {
            let (x, y) = places[i];
            let r = n.radius * scale * n.grown() * if map.hover == Some(i) { 1.35 } else { 1.0 };
            if r < 0.1 || x < -20.0 || y < -20.0 || x > w + 20.0 || y > h + 20.0 {
                continue;
            }
            let bounds = graphene::Rect::new((x - r) as f32, (y - r) as f32, 2.0 * r as f32, 2.0 * r as f32);
            snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(bounds, r as f32));
            // Under a dimmed dot the lines would show through.
            snapshot.append_color(&faded(color(i), n.light), &bounds);
            snapshot.pop();
        }

        let near = map.near();
        // Names of notes fade out when there is no room for them.
        let room = ((map.view.zoom - 0.55) / 0.2).clamp(0.0, 1.0);
        for (i, n) in map.nodes.iter().enumerate() {
            let pointed = map.hover.is_some() && near[i];
            let alpha = seen(i) * if pointed { 1.0 } else if n.is_note { room * 0.75 * n.named } else { n.named };
            let (x, y) = places[i];
            let half = f64::from(LABEL_WIDTH) / 2.0;
            if alpha < 0.02 || x < -half || y < -40.0 || x > w + half || y > h {
                continue;
            }
            let whole = map.hover == Some(i);
            let layout = this.label(i, &n.label, !n.is_note);
            let layout = if whole { layout.copy() } else { layout };
            if whole {
                layout.set_width(-1);
            }
            let (_, logical) = layout.pixel_extents();
            // On whole pixels when still, or the text looks soft.
            let left = x - f64::from(logical.width()) / 2.0 - f64::from(logical.x());
            let top = y + n.radius * scale + 5.0;
            let still = map.heat == 0.0 && map.view == map.goal;
            let (left, top) = if still { (left.round(), top.round()) } else { (left, top) };
            snapshot.save();
            snapshot.translate(&graphene::Point::new(left as f32, top as f32));
            snapshot.append_layout(&layout, &faded(ink, alpha));
            snapshot.restore();
        }
    }
}

glib::wrapper! {
    pub struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Canvas {
    pub fn new() -> Self {
        glib::Object::builder()
            .property("hexpand", true)
            .property("vexpand", true)
            .property("overflow", gtk::Overflow::Hidden)
            .build()
    }

    pub fn map(&self) -> &RefCell<Map> {
        &self.imp().map
    }

    pub fn size(&self) -> (f64, f64) {
        (f64::from(self.width()), f64::from(self.height()))
    }

    pub fn wake(&self) {
        self.imp().wake();
    }

    pub fn set_light(&self, light: bool) {
        self.imp().light.set(light);
        self.queue_draw();
    }

    pub fn fonts_changed(&self) {
        self.imp().forget_labels();
        self.queue_draw();
    }

    pub fn rebuild(&self, notes: &[agent_core::note::Note]) {
        self.map().borrow_mut().rebuild(notes);
        self.imp().forget_labels();
        self.imp().first_look();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_core::note::{Note, NoteKind};
    use std::time::Instant;

    /// Needs a display for its graphics card, but opens no window.
    #[test]
    #[ignore = "a measurement, for a real display"]
    fn time_of_a_frame() {
        gtk::init().unwrap();
        let notes: Vec<Note> = (0..500)
            .map(|i| {
                let mut note = Note::new(NoteKind::ALL[i % 4], &format!("A note about topic {i}"), "x");
                note.links = vec![format!("A note about topic {}", (i * 7 + 3) % 500), format!("A note about topic {}", (i + 40) % 500)];
                note
            })
            .collect();
        let canvas = Canvas::new();
        canvas.measure(gtk::Orientation::Horizontal, -1);
        canvas.allocate(1920, 1080, -1, None);
        canvas.rebuild(&notes);
        canvas.map().borrow_mut().heat = 1.0;
        canvas.map().borrow_mut().goal.zoom = 0.8;

        let surface = gdk::Surface::new_toplevel(&gdk::Display::default().unwrap());
        let renderer = gsk::Renderer::for_surface(&surface).unwrap();
        let area = graphene::Rect::new(0.0, 0.0, 1920.0, 1080.0);
        // Downloading waits until the card is done.
        let draw = |node: &gsk::RenderNode| {
            let t = Instant::now();
            let mut pixels = vec![0; 1920 * 1080 * 4];
            renderer.render_texture(node, Some(&area)).download(&mut pixels, 1920 * 4);
            t.elapsed().as_secs_f64() * 1000.0
        };
        let nothing = gsk::ColorNode::new(&gdk::RGBA::BLACK, &area);
        let (mut move_ms, mut build_ms, mut draw_ms, mut empty_ms) = (vec![], vec![], vec![], vec![]);
        for _ in 0..120 {
            let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            canvas.map().borrow_mut().advance(1.0 / 60.0);
            let crowded = canvas.imp().crowded();
            canvas.map().borrow_mut().ease_names(&crowded, 1.0 / 60.0);
            move_ms.push(ms(t));
            let t = Instant::now();
            let snapshot = gtk::Snapshot::new();
            imp::draw(canvas.imp(), &snapshot);
            let node = snapshot.to_node().unwrap();
            build_ms.push(ms(t));
            draw_ms.push(draw(&node));
            empty_ms.push(draw(nothing.as_ref()));
        }
        for (name, mut times) in [("move", move_ms), ("build", build_ms), ("draw and copy", draw_ms), ("empty frame and copy", empty_ms)] {
            times.sort_by(f64::total_cmp);
            println!("{name}: median {:.2} ms, slowest {:.2} ms", times[60], times[119]);
        }
        println!("{}", renderer.type_());
        renderer.unrealize();
        surface.destroy();
    }
}
