use super::widgets::{button, icon_button, label, row, swatch};
use crate::app::{App, Event};
use crate::theme::rgb;
use agent_core::note::{Note, NoteKind};
use gtk::cairo::Context;
use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::path::Path;
use std::rc::Rc;

struct Node {
    id: String,
    label: String,
    /// None for the node in the middle.
    kind: Option<NoteKind>,
    is_note: bool,
    radius: f64,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
}

struct Map {
    nodes: Vec<Node>,
    edges: Vec<(usize, usize)>,
    hidden: HashSet<NoteKind>,
    /// How lively the layout still is. It rests at zero.
    heat: f64,
    ticking: bool,
    zoom: f64,
    pan: (f64, f64),
    hover: Option<usize>,
    grabbed: Option<usize>,
    /// Node position or pan when a drag began.
    origin: (f64, f64),
    pointer: (f64, f64),
}

impl Map {
    fn rebuild(&mut self, notes: &[Note]) {
        let old: HashMap<String, (f64, f64)> = self.nodes.drain(..).map(|n| (n.id, (n.x, n.y))).collect();
        self.hover = None;
        self.grabbed = None;
        self.edges.clear();

        let mut add = |id: String, label: &str, kind, is_note, radius, start: (f64, f64)| {
            let (x, y) = old.get(&id).copied().unwrap_or(start);
            self.nodes.push(Node { id, label: label.into(), kind, is_note, radius, x, y, vx: 0.0, vy: 0.0 });
            self.nodes.len() - 1
        };
        let mut edges = vec![];
        add("home".into(), "ODoc", None, false, 26.0, (0.0, 0.0));
        let mut by_title = HashMap::new();
        for (k, kind) in NoteKind::ALL.into_iter().enumerate() {
            if self.hidden.contains(&kind) {
                continue;
            }
            let angle = TAU * (k as f64 + 0.5) / 4.0;
            let hub = add(format!("hub/{}", kind.slug()), kind.folder(), Some(kind), false, 17.0, (angle.cos() * 190.0, angle.sin() * 190.0));
            edges.push((0, hub));
            for (i, note) in notes.iter().filter(|n| n.kind == kind).enumerate() {
                // Fan out around the category, in rings of eight.
                let a = angle + ((i % 8) as f64 - 3.5) * 0.18;
                let r = 330.0 + 80.0 * (i / 8) as f64;
                let radius = 8.0 + 3.0 * f64::from(note.occurrences.min(6) - 1);
                let id = format!("{}/{}", kind.slug(), note.title);
                let at = add(id, &note.title, Some(kind), true, radius, (a.cos() * r, a.sin() * r));
                by_title.insert(note.title.to_lowercase(), at);
                edges.push((hub, at));
            }
        }
        let mut seen = HashSet::new();
        for note in notes {
            let Some(&a) = by_title.get(&note.title.to_lowercase()) else { continue };
            for &b in note.links.iter().filter_map(|l| by_title.get(&l.to_lowercase())) {
                if a != b && seen.insert((a.min(b), a.max(b))) {
                    edges.push((a, b));
                }
            }
        }
        self.edges = edges;
        self.heat = 1.0;
    }

    fn step(&mut self) {
        for i in 0..self.nodes.len() {
            for j in i + 1..self.nodes.len() {
                let (dx, dy) = (self.nodes[i].x - self.nodes[j].x, self.nodes[i].y - self.nodes[j].y);
                let d2 = (dx * dx + dy * dy).max(100.0);
                let f = 5200.0 / d2 / d2.sqrt();
                self.nodes[i].vx += dx * f;
                self.nodes[i].vy += dy * f;
                self.nodes[j].vx -= dx * f;
                self.nodes[j].vy -= dy * f;
            }
        }
        for &(a, b) in &self.edges {
            let (dx, dy) = (self.nodes[b].x - self.nodes[a].x, self.nodes[b].y - self.nodes[a].y);
            let d = dx.hypot(dy).max(1.0);
            // Branches hold the shape; links between notes only lean on it.
            let cross = self.nodes[a].is_note && self.nodes[b].is_note;
            let (rest, pull) = if a == 0 { (190.0, 0.05) } else if cross { (220.0, 0.001) } else { (125.0, 0.03) };
            let f = (d - rest) / d * pull;
            self.nodes[a].vx += dx * f;
            self.nodes[a].vy += dy * f;
            self.nodes[b].vx -= dx * f;
            self.nodes[b].vy -= dy * f;
        }
        for (i, n) in self.nodes.iter_mut().enumerate() {
            n.vx *= 0.8;
            n.vy *= 0.8;
            if i != 0 && Some(i) != self.grabbed {
                n.x += n.vx * self.heat;
                n.y += n.vy * self.heat;
            }
        }
        self.heat *= 0.985;
        if self.heat < 0.02 && self.grabbed.is_none() {
            self.heat = 0.0;
        }
    }

    fn to_map(&self, x: f64, y: f64, w: f64, h: f64) -> (f64, f64) {
        ((x - w / 2.0 - self.pan.0) / self.zoom, (y - h / 2.0 - self.pan.1) / self.zoom)
    }

    fn at(&self, x: f64, y: f64, w: f64, h: f64) -> Option<usize> {
        let (x, y) = self.to_map(x, y, w, h);
        self.nodes.iter().rposition(|n| (n.x - x).hypot(n.y - y) <= n.radius + 6.0)
    }

    fn fit(&mut self, w: f64, h: f64) {
        let reach = |f: fn(&Node) -> f64| self.nodes.iter().map(|n| f(n).abs()).fold(200.0, f64::max);
        let (rx, ry) = (reach(|n| n.x) + 110.0, reach(|n| n.y) + 60.0);
        self.zoom = (w / 2.0 / rx).min(h / 2.0 / ry).clamp(0.2, 1.4);
        self.pan = (0.0, 0.0);
    }
}

impl Default for Map {
    fn default() -> Self {
        Self {
            nodes: vec![],
            edges: vec![],
            hidden: HashSet::new(),
            heat: 0.0,
            ticking: false,
            zoom: 1.0,
            pan: (0.0, 0.0),
            hover: None,
            grabbed: None,
            origin: (0.0, 0.0),
            pointer: (0.0, 0.0),
        }
    }
}

type Shared = Rc<RefCell<Map>>;

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let map: Shared = Rc::new(RefCell::new(Map::default()));
    let area = gtk::DrawingArea::builder().hexpand(true).vexpand(true).build();
    area.update_property(&[gtk::accessible::Property::Label("Mind map of your notes. The Library lists the same notes.")]);
    {
        let (map, app) = (map.clone(), app.clone());
        area.set_draw_func(move |area, cr, w, h| {
            draw(area, cr, &map.borrow(), f64::from(w), f64::from(h), app.config.borrow().is_light());
        });
    }
    pointer_input(app, &area, &map);

    // Filters double as the legend.
    let legend = row(8);
    legend.add_css_class("map-bar");
    legend.set_halign(gtk::Align::Start);
    legend.set_valign(gtk::Align::Start);
    for kind in NoteKind::ALL {
        let inner = row(8);
        inner.append(&swatch(kind));
        inner.append(&label(kind.folder(), "chip-label"));
        let toggle = gtk::ToggleButton::builder().child(&inner).active(true).css_classes(["chip", "filter"]).build();
        toggle.set_tooltip_text(Some(&format!("Show or hide {}", kind.folder().to_lowercase())));
        let (app, map, area) = (app.clone(), map.clone(), area.clone());
        toggle.connect_toggled(move |t| {
            if t.is_active() {
                map.borrow_mut().hidden.remove(&kind);
            } else {
                map.borrow_mut().hidden.insert(kind);
            }
            map.borrow_mut().rebuild(&app.notes.borrow());
            animate(&area, &map);
        });
        legend.append(&toggle);
    }

    let tools = row(8);
    tools.add_css_class("map-bar");
    tools.set_halign(gtk::Align::End);
    tools.set_valign(gtk::Align::End);
    let zoom_by = |factor: f64| {
        let (map, area) = (map.clone(), area.clone());
        move |_: &gtk::Button| {
            {
                let mut m = map.borrow_mut();
                let zoom = (m.zoom * factor).clamp(0.2, 4.0);
                let k = zoom / m.zoom;
                m.pan = (m.pan.0 * k, m.pan.1 * k);
                m.zoom = zoom;
            }
            area.queue_draw();
        }
    };
    let out = icon_button("zoom-out-symbolic", "Zoom out");
    out.connect_clicked(zoom_by(1.0 / 1.25));
    let inn = icon_button("zoom-in-symbolic", "Zoom in");
    inn.connect_clicked(zoom_by(1.25));
    let fit = icon_button("zoom-fit-best-symbolic", "Show everything");
    {
        let (map, area) = (map.clone(), area.clone());
        fit.connect_clicked(move |_| {
            map.borrow_mut().fit(f64::from(area.width()), f64::from(area.height()));
            area.queue_draw();
        });
    }
    let canvas = button("Open canvas in Obsidian", "secondary");
    {
        let app = app.clone();
        canvas.connect_clicked(move |_| app.open_in_obsidian(Path::new(obsidian_store::canvas::FILE)));
    }
    for w in [&out, &inn, &fit, &canvas] {
        tools.append(w);
    }

    map.borrow_mut().rebuild(&app.notes.borrow());
    {
        let (map, area) = (map.clone(), area.clone());
        app.listen(move |app, event| match event {
            Event::Notes => {
                map.borrow_mut().rebuild(&app.notes.borrow());
                animate(&area, &map);
            }
            Event::Theme => area.queue_draw(),
            _ => {}
        });
    }
    {
        let map = map.clone();
        let fitted = std::cell::Cell::new(false);
        area.connect_resize(move |area, w, h| {
            if !fitted.replace(true) {
                // Settle out of sight, so the first view is a finished map.
                let mut m = map.borrow_mut();
                for _ in 0..200 {
                    m.step();
                }
                m.fit(f64::from(w), f64::from(h));
                drop(m);
                animate(area, &map);
            }
        });
    }

    let page = gtk::Overlay::builder().child(&area).build();
    page.add_overlay(&legend);
    page.add_overlay(&tools);
    page.upcast()
}

/// Moves the layout until it rests.
fn animate(area: &gtk::DrawingArea, map: &Shared) {
    if !gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations()) {
        let mut m = map.borrow_mut();
        for _ in 0..300 {
            m.step();
        }
        drop(m);
        area.queue_draw();
        return;
    }
    if std::mem::replace(&mut map.borrow_mut().ticking, true) {
        return;
    }
    let map = map.clone();
    area.add_tick_callback(move |area, _| {
        let mut m = map.borrow_mut();
        m.step();
        area.queue_draw();
        if m.heat == 0.0 {
            m.ticking = false;
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

fn pointer_input(app: &Rc<App>, area: &gtk::DrawingArea, map: &Shared) {
    let size = |a: &gtk::DrawingArea| (f64::from(a.width()), f64::from(a.height()));

    let motion = gtk::EventControllerMotion::new();
    {
        let (map, area) = (map.clone(), area.clone());
        motion.connect_motion(move |_, x, y| {
            let (w, h) = size(&area);
            let mut m = map.borrow_mut();
            m.pointer = (x, y);
            let hover = m.at(x, y, w, h);
            if hover != m.hover {
                m.hover = hover;
                area.set_cursor_from_name(hover.map(|_| "pointer"));
                area.queue_draw();
            }
        });
    }
    {
        let (map, area) = (map.clone(), area.clone());
        motion.connect_leave(move |_| {
            // Without this the map stays dimmed around the last node.
            if map.borrow_mut().hover.take().is_some() {
                area.set_cursor_from_name(None);
                area.queue_draw();
            }
        });
    }
    area.add_controller(motion);

    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let (map, area) = (map.clone(), area.clone());
        scroll.connect_scroll(move |_, _, dy| {
            let (w, h) = size(&area);
            let mut m = map.borrow_mut();
            let (px, py) = m.pointer;
            let (mx, my) = m.to_map(px, py, w, h);
            m.zoom = (m.zoom * 0.9_f64.powf(dy)).clamp(0.2, 4.0);
            // Keep the spot under the pointer where it is.
            m.pan = (px - w / 2.0 - mx * m.zoom, py - h / 2.0 - my * m.zoom);
            area.queue_draw();
            glib::Propagation::Stop
        });
    }
    area.add_controller(scroll);

    let drag = gtk::GestureDrag::builder().button(gdk::BUTTON_PRIMARY).build();
    {
        let (map, area) = (map.clone(), area.clone());
        drag.connect_drag_begin(move |_, x, y| {
            let (w, h) = size(&area);
            let mut m = map.borrow_mut();
            m.grabbed = m.at(x, y, w, h).filter(|i| *i != 0);
            m.origin = m.grabbed.map_or(m.pan, |i| (m.nodes[i].x, m.nodes[i].y));
        });
    }
    {
        let (map, area) = (map.clone(), area.clone());
        drag.connect_drag_update(move |_, dx, dy| {
            {
                let mut m = map.borrow_mut();
                let (ox, oy) = m.origin;
                match m.grabbed {
                    Some(i) => {
                        let zoom = m.zoom;
                        m.nodes[i].x = ox + dx / zoom;
                        m.nodes[i].y = oy + dy / zoom;
                        m.heat = m.heat.max(0.4);
                    }
                    None => m.pan = (ox + dx, oy + dy),
                }
            }
            if map.borrow().grabbed.is_some() {
                animate(&area, &map);
            }
            area.queue_draw();
        });
    }
    {
        let (map, app) = (map.clone(), app.clone());
        drag.connect_drag_end(move |_, dx, dy| {
            let clicked = {
                let mut m = map.borrow_mut();
                let node = m.grabbed.take();
                node.filter(|_| dx.hypot(dy) < 5.0).map(|i| &m.nodes[i]).filter(|n| n.is_note).map(|n| n.label.clone())
            };
            if let Some(title) = clicked {
                app.open_note(&title);
            }
        });
    }
    area.add_controller(drag);
}

fn draw(area: &gtk::DrawingArea, cr: &Context, m: &Map, w: f64, h: f64, light: bool) {
    let ink = rgb(if light { "#2a1a10" } else { "#f3e7d3" });
    let paper = rgb(if light { "#fffaf0" } else { "#21160f" });
    let color = |n: &Node| n.kind.map_or(rgb(if light { "#8c4a1c" } else { "#e09a55" }), |k| rgb(k.color()));
    let near = |i: usize| {
        m.hover.is_none_or(|h| h == i || m.edges.iter().any(|&(a, b)| (a, b) == (h, i) || (b, a) == (h, i)))
    };

    let _ = cr.save();
    cr.translate(w / 2.0 + m.pan.0, h / 2.0 + m.pan.1);
    cr.scale(m.zoom, m.zoom);

    for &(a, b) in &m.edges {
        let (from, to) = (&m.nodes[a], &m.nodes[b]);
        let (r, g, bl) = color(to);
        let lit = m.hover.is_none_or(|h| h == a || h == b);
        let cross = from.is_note && to.is_note;
        cr.set_source_rgba(r, g, bl, if !lit { 0.08 } else if cross { 0.38 } else { 0.75 });
        cr.set_line_width(if a == 0 { 3.0 } else if cross { 1.1 } else { 1.8 });
        // A slight bow reads as a branch rather than a wire.
        let (mx, my) = ((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
        let (bx, by) = ((to.y - from.y) * 0.12, (from.x - to.x) * 0.12);
        cr.move_to(from.x, from.y);
        cr.curve_to(mx + bx, my + by, mx + bx, my + by, to.x, to.y);
        let _ = cr.stroke();
    }

    for (i, n) in m.nodes.iter().enumerate() {
        let (r, g, b) = color(n);
        let alpha = if near(i) { 1.0 } else { 0.2 };
        cr.new_path();
        cr.arc(n.x, n.y, n.radius + 5.0, 0.0, TAU);
        cr.set_source_rgba(r, g, b, 0.18 * alpha);
        let _ = cr.fill();
        cr.arc(n.x, n.y, n.radius, 0.0, TAU);
        if n.is_note {
            cr.set_source_rgba(r, g, b, alpha);
            let _ = cr.fill();
        } else {
            cr.set_source_rgba(paper.0, paper.1, paper.2, alpha);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(r, g, b, alpha);
            cr.set_line_width(3.0);
            let _ = cr.stroke();
        }
    }

    for (i, n) in m.nodes.iter().enumerate() {
        let hovered = m.hover == Some(i);
        if n.is_note && m.zoom < 0.55 && !(m.hover.is_some() && near(i)) {
            continue;
        }
        let layout = area.create_pango_layout(Some(&n.label));
        let font = if n.is_note { "Adwaita Sans 9" } else { "P052, Palatino, Georgia, serif Bold 12" };
        layout.set_font_description(Some(&pango::FontDescription::from_string(font)));
        if !hovered {
            layout.set_width(150 * pango::SCALE);
            layout.set_ellipsize(pango::EllipsizeMode::End);
        }
        layout.set_alignment(pango::Alignment::Center);
        let (_, logical) = layout.pixel_extents();
        let x = n.x - f64::from(logical.width()) / 2.0 - f64::from(logical.x());
        let y = n.y + n.radius + 7.0;
        // An outline in the background colour keeps lines from crossing the text.
        cr.move_to(x, y);
        pangocairo::functions::layout_path(cr, &layout);
        cr.set_source_rgba(paper.0, paper.1, paper.2, if near(i) { 0.85 } else { 0.2 });
        cr.set_line_width(4.0);
        let _ = cr.stroke();
        cr.move_to(x, y);
        cr.set_source_rgba(ink.0, ink.1, ink.2, if near(i) { 0.95 } else { 0.2 });
        pangocairo::functions::show_layout(cr, &layout);
    }
    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_settles_and_nodes_can_be_hit() {
        let mut notes: Vec<Note> = (0..60).map(|i| Note::new(NoteKind::ALL[i % 4], &format!("N{i}"), "x")).collect();
        notes[0].links = vec!["n1".into(), "missing".into()];
        notes[1].links = vec!["N0".into()];
        let mut map = Map::default();
        map.rebuild(&notes);
        assert_eq!((map.nodes.len(), map.edges.len()), (65, 65));
        let mut steps = 0;
        while map.heat > 0.0 {
            map.step();
            steps += 1;
            assert!(steps < 1000, "never rests");
        }
        assert!(map.nodes.iter().all(|n| n.x.is_finite() && n.x.abs() < 3000.0));

        map.fit(900.0, 600.0);
        map.pan = (30.0, -20.0);
        let n = &map.nodes[10];
        let (x, y) = (n.x * map.zoom + 450.0 + 30.0, n.y * map.zoom + 300.0 - 20.0);
        assert_eq!(map.at(x, y, 900.0, 600.0), Some(10));

        map.hidden.insert(NoteKind::Error);
        map.rebuild(&notes);
        assert_eq!(map.nodes.len(), 49);
    }
}
