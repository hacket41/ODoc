//! Where the dots of the mind map are, and how they move. No drawing here.

use agent_core::note::{Note, NoteKind};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

pub struct Node {
    pub id: String,
    pub label: String,
    /// None for the node in the middle.
    pub kind: Option<NoteKind>,
    pub is_note: bool,
    /// In pixels on screen at normal zoom.
    pub radius: f64,
    pub x: f64,
    pub y: f64,
    vx: f64,
    vy: f64,
    /// Seconds on screen; a node grows in when it is new.
    age: f64,
    /// 1 when lit, lower while another node is pointed at.
    pub light: f64,
    /// 0 while another name is in the way of this one.
    pub named: f64,
}

/// Seconds a node takes to grow in.
const GROW: f64 = 0.35;
/// Opacity of what the pointer is not on.
pub const DIM: f64 = 0.18;
const ZOOM: (f64, f64) = (0.15, 4.0);

impl Node {
    /// From 0 to 1: fast at first, then easing into place.
    pub fn grown(&self) -> f64 {
        1.0 - (1.0 - (self.age / GROW).clamp(0.0, 1.0)).powi(3)
    }
}

/// Which part of the map is on screen.
#[derive(Clone, Copy, PartialEq)]
pub struct View {
    pub zoom: f64,
    pub pan: (f64, f64),
}

pub struct Map {
    pub nodes: Vec<Node>,
    pub edges: Vec<(usize, usize)>,
    pub hidden: HashSet<NoteKind>,
    /// How lively the layout still is. It rests at zero.
    pub heat: f64,
    pub view: View,
    /// Where the view is heading.
    pub goal: View,
    pub hover: Option<usize>,
    pub grabbed: Option<usize>,
}

impl Default for Map {
    fn default() -> Self {
        let view = View { zoom: 1.0, pan: (0.0, 0.0) };
        Self {
            nodes: vec![],
            edges: vec![],
            hidden: HashSet::new(),
            heat: 0.0,
            view,
            goal: view,
            hover: None,
            grabbed: None,
        }
    }
}

impl Map {
    pub fn rebuild(&mut self, notes: &[Note]) {
        let old: HashMap<String, (f64, f64, f64)> = self.nodes.drain(..).map(|n| (n.id, (n.x, n.y, n.age))).collect();
        self.hover = None;
        self.grabbed = None;

        let mut add = |id: String, label: &str, kind, is_note, radius, start: (f64, f64)| {
            let at = self.nodes.len();
            // New nodes wait their turn, so the map grows from the middle outwards.
            let wait = -0.015 * (at.min(30) as f64);
            let (x, y, age) = old.get(&id).copied().unwrap_or((start.0, start.1, wait));
            self.nodes.push(Node { id, label: label.into(), kind, is_note, radius, x, y, vx: 0.0, vy: 0.0, age, light: 1.0, named: 1.0 });
            at
        };
        let mut edges = vec![];
        add("home".into(), "ODoc", None, false, 5.0, (0.0, 0.0));
        let mut by_title = HashMap::new();
        for (k, kind) in NoteKind::ALL.into_iter().enumerate() {
            if self.hidden.contains(&kind) {
                continue;
            }
            let angle = TAU * (k as f64 + 0.5) / 4.0;
            let start = (angle.cos() * 190.0, angle.sin() * 190.0);
            let hub = add(format!("hub/{}", kind.slug()), kind.folder(), Some(kind), false, 4.5, start);
            edges.push((0, hub));
            for (i, note) in notes.iter().filter(|n| n.kind == kind).enumerate() {
                // Fan out around the category, in rings of eight.
                let a = angle + ((i % 8) as f64 - 3.5) * 0.18;
                let r = 330.0 + 80.0 * (i / 8) as f64;
                // A mistake that keeps coming back is a slightly bigger dot.
                let radius = 3.0 + 0.6 * f64::from(note.occurrences.clamp(1, 5) - 1);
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

    /// Moves the layout on by `k` sixtieths of a second.
    fn step(&mut self, k: f64) {
        for i in 1..self.nodes.len() {
            let (before, rest) = self.nodes.split_at_mut(i);
            let n = &mut rest[0];
            for m in before {
                let (dx, dy) = (n.x - m.x, n.y - m.y);
                let d2 = (dx * dx + dy * dy).max(100.0);
                let f = 5200.0 * k / (d2 * d2.sqrt());
                n.vx += dx * f;
                n.vy += dy * f;
                m.vx -= dx * f;
                m.vy -= dy * f;
            }
        }
        for &(a, b) in &self.edges {
            let (dx, dy) = (self.nodes[b].x - self.nodes[a].x, self.nodes[b].y - self.nodes[a].y);
            let d = dx.hypot(dy).max(1.0);
            // Branches hold the shape; links between notes only lean on it.
            let cross = self.nodes[a].is_note && self.nodes[b].is_note;
            let (rest, pull) = if a == 0 { (190.0, 0.05) } else if cross { (220.0, 0.001) } else { (125.0, 0.03) };
            let f = (d - rest) / d * pull * k;
            self.nodes[a].vx += dx * f;
            self.nodes[a].vy += dy * f;
            self.nodes[b].vx -= dx * f;
            self.nodes[b].vy -= dy * f;
        }
        let drag = 0.8_f64.powf(k);
        for (i, n) in self.nodes.iter_mut().enumerate() {
            n.vx *= drag;
            n.vy *= drag;
            if i != 0 && Some(i) != self.grabbed {
                n.x += n.vx * self.heat * k;
                n.y += n.vy * self.heat * k;
            }
        }
        self.heat *= 0.975_f64.powf(k);
        if self.heat < 0.02 && self.grabbed.is_none() {
            self.heat = 0.0;
        }
    }

    /// Moves everything on by `dt` seconds. False once all of it is at rest.
    pub fn advance(&mut self, dt: f64) -> bool {
        // Counted in time and not in frames, so it looks the same at 60 and 144 Hz.
        let dt = dt.min(1.0 / 30.0);
        if self.heat > 0.0 {
            self.step(dt * 60.0);
        }
        let mut moving = self.heat > 0.0;

        let near = self.near();
        let fade = 1.0 - (-dt * 14.0).exp();
        for (n, near) in self.nodes.iter_mut().zip(near) {
            n.age += dt;
            let goal = if near { 1.0 } else { DIM };
            n.light += (goal - n.light) * fade;
            if (goal - n.light).abs() < 0.01 {
                n.light = goal;
            }
            moving |= n.age < GROW || n.light != goal;
        }

        let ease = 1.0 - (-dt * 16.0).exp();
        let (v, g) = (&mut self.view, self.goal);
        v.zoom += (g.zoom - v.zoom) * ease;
        v.pan.0 += (g.pan.0 - v.pan.0) * ease;
        v.pan.1 += (g.pan.1 - v.pan.1) * ease;
        let off = (g.pan.0 - v.pan.0).hypot(g.pan.1 - v.pan.1);
        if off < 0.3 && (g.zoom / v.zoom - 1.0).abs() < 0.001 {
            *v = g;
        }
        moving || self.view != self.goal
    }

    /// Fades out the names that would cover another. False once that is done.
    pub fn ease_names(&mut self, crowded: &[bool], dt: f64) -> bool {
        let mut moving = false;
        for (n, crowded) in self.nodes.iter_mut().zip(crowded) {
            let goal = if *crowded { 0.0 } else { 1.0 };
            n.named += (goal - n.named) * (1.0 - (-dt * 12.0).exp());
            if (goal - n.named).abs() < 0.01 {
                n.named = goal;
            }
            moving |= n.named != goal;
        }
        moving
    }

    /// Skips to the end of every motion.
    pub fn settle(&mut self) {
        while self.heat > 0.0 && self.grabbed.is_none() {
            self.step(1.0);
        }
        let near = self.near();
        for (n, near) in self.nodes.iter_mut().zip(near) {
            n.age = GROW;
            n.light = if near { 1.0 } else { DIM };
        }
        self.view = self.goal;
    }

    /// Finds a good layout before the map is first seen.
    pub fn arrange(&mut self) {
        while self.heat > 0.0 {
            self.step(1.0);
        }
    }

    /// Which nodes the pointer is on or next to; all of them without a pointer.
    pub fn near(&self) -> Vec<bool> {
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

    /// Where a node is on screen.
    pub fn place(&self, n: &Node, (w, h): (f64, f64)) -> (f64, f64) {
        let View { zoom, pan } = self.view;
        (w / 2.0 + pan.0 + n.x * zoom, h / 2.0 + pan.1 + n.y * zoom)
    }

    pub fn at(&self, x: f64, y: f64, size: (f64, f64)) -> Option<usize> {
        // Small dots need a generous area to hit.
        let distance = |n: &Node| {
            let (nx, ny) = self.place(n, size);
            (nx - x).hypot(ny - y)
        };
        let near = (0..self.nodes.len()).map(|i| (i, distance(&self.nodes[i])));
        near.filter(|(i, d)| *d <= self.nodes[*i].radius + 8.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    pub fn fit(&mut self, (w, h): (f64, f64)) {
        let reach = |f: fn(&Node) -> f64| self.nodes.iter().map(|n| f(n).abs()).fold(200.0, f64::max);
        let (rx, ry) = (reach(|n| n.x) + 110.0, reach(|n| n.y) + 60.0);
        let zoom = (w / 2.0 / rx).min(h / 2.0 / ry).clamp(ZOOM.0, 1.4);
        self.goal = View { zoom, pan: (0.0, 0.0) };
    }

    /// Zooms so that the spot `x`, `y` stays where it is.
    pub fn zoom_at(&mut self, factor: f64, x: f64, y: f64, (w, h): (f64, f64)) {
        let (x, y, old) = (x - w / 2.0, y - h / 2.0, self.goal);
        let zoom = (old.zoom * factor).clamp(ZOOM.0, ZOOM.1);
        let k = zoom / old.zoom;
        self.goal = View { zoom, pan: (x - (x - old.pan.0) * k, y - (y - old.pan.1) * k) };
    }

    pub fn pan_to(&mut self, x: f64, y: f64) {
        self.view.pan = (x, y);
        self.goal.pan = (x, y);
    }

    pub fn drag_to(&mut self, i: usize, x: f64, y: f64) {
        (self.nodes[i].x, self.nodes[i].y) = (x, y);
        self.heat = self.heat.max(0.4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (900.0, 600.0);

    fn many(count: usize) -> Vec<Note> {
        (0..count).map(|i| Note::new(NoteKind::ALL[i % 4], &format!("N{i}"), "x")).collect()
    }

    /// Frames until everything rests.
    fn run(map: &mut Map, dt: f64) -> usize {
        (1..3000).find(|_| !map.advance(dt)).expect("never rests")
    }

    #[test]
    fn layout_settles_and_nodes_can_be_hit() {
        let mut notes = many(60);
        notes[0].links = vec!["n1".into(), "missing".into()];
        notes[1].links = vec!["N0".into()];
        let mut map = Map::default();
        map.rebuild(&notes);
        assert_eq!((map.nodes.len(), map.edges.len()), (65, 65));
        run(&mut map, 1.0 / 60.0);
        assert!(map.nodes.iter().all(|n| n.x.is_finite() && n.x.abs() < 3000.0));

        map.fit(SIZE);
        map.settle();
        let (x, y) = map.place(&map.nodes[10], SIZE);
        assert_eq!(map.at(x, y, SIZE), Some(10));

        map.hidden.insert(NoteKind::Error);
        map.rebuild(&notes);
        assert_eq!(map.nodes.len(), 49);
    }

    #[test]
    fn motion_takes_as_long_at_any_refresh_rate() {
        let seconds = |rate: f64| {
            let mut map = Map::default();
            map.rebuild(&many(40));
            run(&mut map, 1.0 / rate) as f64 / rate
        };
        let (slow, fast) = (seconds(60.0), seconds(144.0));
        assert!((slow - fast).abs() < 0.2 && slow < 4.0, "{slow} s and {fast} s");
    }

    #[test]
    fn zoom_keeps_the_spot_under_the_pointer() {
        let mut map = Map::default();
        map.rebuild(&many(8));
        map.arrange();
        map.settle();
        let before = map.place(&map.nodes[6], SIZE);
        map.zoom_at(2.0, before.0, before.1, SIZE);
        for _ in 0..90 {
            map.advance(1.0 / 60.0);
            let now = map.place(&map.nodes[6], SIZE);
            assert!((now.0 - before.0).hypot(now.1 - before.1) < 0.01);
        }
        assert_eq!(map.view.zoom, 2.0);
    }

    #[test]
    fn pointing_dims_the_rest_and_new_notes_grow_in() {
        let mut notes = many(2);
        let mut map = Map::default();
        map.rebuild(&notes);
        map.settle();
        map.hover = map.nodes.iter().position(|n| n.label == "N0");
        run(&mut map, 1.0 / 60.0);
        let light = |map: &Map, label: &str| map.nodes.iter().find(|n| n.label == label).unwrap().light;
        assert_eq!((light(&map, "N0"), light(&map, "N1")), (1.0, DIM));

        notes.push(Note::new(NoteKind::Error, "New", "x"));
        map.rebuild(&notes);
        assert_eq!(map.nodes.iter().filter(|n| n.grown() == 0.0).count(), 1);
    }
}
