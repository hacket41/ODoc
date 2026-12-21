use super::widgets::{button, label, row, small_button, swatch};
use crate::app::{App, Event};
use crate::theme::{kind_color, rgb};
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
    /// Seconds on screen; a node grows in when it is new.
    age: f64,
    /// 1 when lit, lower while another node is pointed at.
    light: f64,
}

/// Seconds a node takes to grow in.
const GROW: f64 = 0.6;
/// Opacity of what the pointer is not on.
const DIM: f64 = 0.15;

struct Map {
    nodes: Vec<Node>,
    edges: Vec<(usize, usize)>,
    hidden: HashSet<NoteKind>,
    /// How lively the layout still is. It rests at zero.
    heat: f64,
    /// Seconds of motion so far. Stands still when animations are off.
    time: f64,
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
        let old: HashMap<String, (f64, f64, f64)> = self.nodes.drain(..).map(|n| (n.id, (n.x, n.y, n.age))).collect();
        self.hover = None;
        self.grabbed = None;
        self.edges.clear();

        let mut add = |id: String, label: &str, kind, is_note, radius, start: (f64, f64)| {
            let at = self.nodes.len();
            // New nodes wait their turn, so the map grows from the middle outwards.
            let wait = -0.04 * (at.min(30) as f64);
            let (x, y, age) = old.get(&id).copied().unwrap_or((start.0, start.1, wait));
            self.nodes.push(Node { id, label: label.into(), kind, is_note, radius, x, y, vx: 0.0, vy: 0.0, age, light: 1.0 });
            at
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

    /// Moves everything that is not layout: growth, fading and the drift.
    fn advance(&mut self, dt: f64) {
        self.time += dt;
        let near = self.near();
        for (n, near) in self.nodes.iter_mut().zip(near) {
            n.age += dt;
            let goal = if near { 1.0 } else { DIM };
            n.light += (goal - n.light) * (dt * 10.0).min(1.0);
        }
    }

    /// Skips to the end of every motion.
    fn settle(&mut self) {
        while self.heat > 0.0 && self.grabbed.is_none() {
            self.step();
        }
        let near = self.near();
        for (n, near) in self.nodes.iter_mut().zip(near) {
            n.age = GROW;
            n.light = if near { 1.0 } else { DIM };
        }
    }

    /// Which nodes the pointer is on or next to; all of them without a pointer.
    fn near(&self) -> Vec<bool> {
        let Some(h) = self.hover else { return vec![true; self.nodes.len()] };
        let mut near = vec![false; self.nodes.len()];
        near[h] = true;
        for &(a, b) in &self.edges {
            if a == h || b == h {
                near[a] = true;
                near[b] = true;
            }
        }
        near
    }

    /// Where a node is drawn: its place in the layout plus a slow drift.
    fn shown(&self, i: usize) -> (f64, f64) {
        let n = &self.nodes[i];
        if i == 0 || self.grabbed == Some(i) {
            return (n.x, n.y);
        }
        let (reach, phase) = (if n.is_note { 5.0 } else { 3.0 }, i as f64 * 2.4);
        let swing = |speed: f64, phase: f64| (self.time * speed + phase).sin() - phase.sin();
        (n.x + reach * swing(0.7, phase), n.y + reach * swing(0.9, phase + 1.3))
    }

    fn to_map(&self, x: f64, y: f64, w: f64, h: f64) -> (f64, f64) {
        ((x - w / 2.0 - self.pan.0) / self.zoom, (y - h / 2.0 - self.pan.1) / self.zoom)
    }

    fn at(&self, x: f64, y: f64, w: f64, h: f64) -> Option<usize> {
        let (x, y) = self.to_map(x, y, w, h);
        (0..self.nodes.len()).rev().find(|&i| {
            let (nx, ny) = self.shown(i);
            (nx - x).hypot(ny - y) <= self.nodes[i].radius + 6.0
        })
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
            time: 0.0,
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
    run_clock(app, &area, &map);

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
    let out = small_button("Zoom out", "Zoom out");
    out.connect_clicked(zoom_by(1.0 / 1.25));
    let inn = small_button("Zoom in", "Zoom in");
    inn.connect_clicked(zoom_by(1.25));
    let fit = small_button("Fit", "Show everything");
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

fn animations_on() -> bool {
    gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations())
}

/// Shows a change to the map. With animations on, the running clock does it.
fn animate(area: &gtk::DrawingArea, map: &Shared) {
    if !animations_on() {
        map.borrow_mut().settle();
    }
    area.queue_draw();
}

/// Keeps the map moving while it is on screen.
fn run_clock(app: &Rc<App>, area: &gtk::DrawingArea, map: &Shared) {
    let (map, window) = (map.clone(), app.window.clone());
    let last = std::cell::Cell::new(0_i64);
    area.add_tick_callback(move |area, clock| {
        if !animations_on() {
            return glib::ControlFlow::Continue;
        }
        let mut m = map.borrow_mut();
        let now = clock.frame_time();
        let passed = (now - last.get()) as f64 / 1e6;
        // The drift is slow: half the frames will do, and none behind other windows.
        let busy = m.heat > 0.0 || m.nodes.iter().any(|n| n.age < GROW);
        if !busy && (passed < 0.03 || !window.is_active()) {
            return glib::ControlFlow::Continue;
        }
        last.set(now);
        if m.heat > 0.0 {
            m.step();
        }
        m.advance(passed.min(0.05));
        area.queue_draw();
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
                drop(m);
                animate(&area, &map);
            }
        });
    }
    {
        let (map, area) = (map.clone(), area.clone());
        motion.connect_leave(move |_| {
            // Without this the map stays dimmed around the last node.
            let left = map.borrow_mut().hover.take().is_some();
            if left {
                area.set_cursor_from_name(None);
                animate(&area, &map);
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
            if let Some(i) = m.at(x, y, w, h).filter(|i| *i != 0) {
                // Hold it where it is seen, or it would jump under the pointer.
                let seen = m.shown(i);
                (m.nodes[i].x, m.nodes[i].y) = seen;
                m.grabbed = Some(i);
                m.origin = seen;
            } else {
                m.grabbed = None;
                m.origin = m.pan;
            }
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
                let node = m.grabbed;
                if let Some(i) = node {
                    // The drift comes back after release; start from where it is.
                    let (x, y) = (m.nodes[i].x, m.nodes[i].y);
                    m.grabbed = None;
                    let (sx, sy) = m.shown(i);
                    m.nodes[i].x += x - sx;
                    m.nodes[i].y += y - sy;
                }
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
    let paper = rgb(if light { "#fdf8ee" } else { "#21160f" });
    let color = |n: &Node| rgb(n.kind.map_or(if light { "#8c4a1c" } else { "#e09a55" }, |k| kind_color(k, light)));
    // Fast at first, then easing into place.
    let grown = |n: &Node| 1.0 - (1.0 - (n.age / GROW).clamp(0.0, 1.0)).powi(3);
    let places: Vec<(f64, f64)> = (0..m.nodes.len()).map(|i| m.shown(i)).collect();

    let _ = cr.save();
    cr.translate(w / 2.0 + m.pan.0, h / 2.0 + m.pan.1);
    cr.scale(m.zoom, m.zoom);

    for (e, &(a, b)) in m.edges.iter().enumerate() {
        let (from, to) = (&m.nodes[a], &m.nodes[b]);
        let ((fx, fy), (tx, ty)) = (places[a], places[b]);
        let (r, g, bl) = color(to);
        let cross = from.is_note && to.is_note;
        let lit = if m.hover.is_none_or(|h| h == a || h == b) { from.light.min(to.light) } else { DIM };
        let seen = lit * grown(from).min(grown(to));
        cr.set_source_rgba(r, g, bl, seen * if cross { 0.45 } else { 0.8 });
        cr.set_line_width(if a == 0 { 3.0 } else if cross { 1.1 } else { 1.8 });
        // A slight bow reads as a branch rather than a wire.
        let cx = (fx + tx) / 2.0 + (ty - fy) * 0.12;
        let cy = (fy + ty) / 2.0 + (fx - tx) * 0.12;
        cr.move_to(fx, fy);
        cr.curve_to(cx, cy, cx, cy, tx, ty);
        let _ = cr.stroke();

        // A point of light travels out along each branch, and along the links
        // of the node under the pointer.
        if m.time > 0.0 && (!cross || m.hover.is_some_and(|h| h == a || h == b)) {
            let t = (m.time * 0.22 + e as f64 * 0.37).fract();
            let u = 1.0 - t;
            let on = |f: f64, c: f64, to: f64| u * u * u * f + 3.0 * u * t * c + t * t * t * to;
            cr.new_path();
            cr.arc(on(fx, cx, tx), on(fy, cy, ty), if a == 0 { 3.4 } else { 2.6 }, 0.0, TAU);
            cr.set_source_rgba(r, g, bl, seen * (t * TAU / 2.0).sin());
            let _ = cr.fill();
        }
    }

    for (i, n) in m.nodes.iter().enumerate() {
        let ((r, g, b), (x, y), size) = (color(n), places[i], grown(n));
        if size == 0.0 {
            continue;
        }
        let radius = n.radius * size;
        // Mistakes that keep coming back breathe a little.
        let breath = if n.is_note && n.radius > 8.0 { 2.5 * (1.0 - (m.time * 1.8 + i as f64).cos()) } else { 0.0 };
        cr.new_path();
        cr.arc(x, y, radius + 5.0 * size + breath, 0.0, TAU);
        cr.set_source_rgba(r, g, b, 0.18 * n.light);
        let _ = cr.fill();
        cr.arc(x, y, radius, 0.0, TAU);
        if n.is_note {
            cr.set_source_rgba(r, g, b, n.light);
            let _ = cr.fill();
        } else {
            cr.set_source_rgba(paper.0, paper.1, paper.2, n.light);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(r, g, b, n.light);
            cr.set_line_width(3.0);
            let _ = cr.stroke();
        }
    }

    let near = m.near();
    for (i, n) in m.nodes.iter().enumerate() {
        let hovered = m.hover == Some(i);
        let small = n.is_note && m.zoom < 0.55 && !(m.hover.is_some() && near[i]);
        let seen = n.light * grown(n);
        if small || seen == 0.0 {
            continue;
        }
        let layout = area.create_pango_layout(Some(&n.label));
        let mut font = pango::FontDescription::from_string(if n.is_note { "Adwaita Sans" } else { "P052, Palatino, Georgia, serif Bold" });
        // In pixels: a high text DPI would cut the labels short.
        font.set_absolute_size(f64::from(pango::SCALE) * if n.is_note { 12.0 } else { 16.0 });
        layout.set_font_description(Some(&font));
        if !hovered {
            layout.set_width(150 * pango::SCALE);
            layout.set_ellipsize(pango::EllipsizeMode::End);
        }
        layout.set_alignment(pango::Alignment::Center);
        let (_, logical) = layout.pixel_extents();
        let x = places[i].0 - f64::from(logical.width()) / 2.0 - f64::from(logical.x());
        let y = places[i].1 + n.radius + 7.0;
        // An outline in the background colour keeps lines from crossing the text.
        cr.move_to(x, y);
        pangocairo::functions::layout_path(cr, &layout);
        cr.set_source_rgba(paper.0, paper.1, paper.2, 0.85 * seen);
        cr.set_line_width(4.0);
        let _ = cr.stroke();
        cr.move_to(x, y);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.95 * seen);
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

    #[test]
    fn nodes_grow_in_drift_and_fade() {
        let notes = [Note::new(NoteKind::Error, "A", "x"), Note::new(NoteKind::Lesson, "B", "x")];
        let mut map = Map::default();
        map.rebuild(&notes);
        assert!(map.nodes.iter().all(|n| n.age <= 0.0));
        assert_eq!(map.shown(1), (map.nodes[1].x, map.nodes[1].y), "still until the clock runs");
        map.settle();
        (0..100).for_each(|_| map.advance(0.033));

        let (x, y) = map.shown(2);
        assert!((x - map.nodes[2].x).hypot(y - map.nodes[2].y) < 15.0, "stays close to its place");
        let a = map.nodes.iter().position(|n| n.label == "A").unwrap();
        let b = map.nodes.iter().position(|n| n.label == "B").unwrap();
        map.hover = Some(a);
        (0..100).for_each(|_| map.advance(0.033));
        assert!(map.nodes[a].light > 0.95 && map.nodes[b].light < 0.2);

        // A new note grows in while the others stay as they are.
        let more = [notes[0].clone(), notes[1].clone(), Note::new(NoteKind::Error, "C", "x")];
        map.rebuild(&more);
        assert_eq!(map.nodes.iter().filter(|n| n.age <= 0.0).count(), 1);
    }
}
