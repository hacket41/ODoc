//! Writes the mind map as an Obsidian canvas (JSON Canvas 1.0).

use crate::index::HOME;
use crate::writer::write_file;
use agent_core::note::{Note, NoteKind};
use anyhow::Context;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const FILE: &str = "ODoc Mind Map.canvas";
const OURS: &str = "odoc:";
const W: i64 = 300;
const H: i64 = 140;
const GAP: i64 = 50;
const ROWS: i64 = 5;

pub async fn write(dir: &Path, notes: &[Note]) -> anyhow::Result<()> {
    let path = dir.join(FILE);
    let old = match tokio::fs::read_to_string(&path).await {
        // A canvas we can't read may be a user's work in progress: leave it be.
        Ok(text) if !text.trim().is_empty() => {
            serde_json::from_str(&text).with_context(|| format!("{FILE} is damaged, so it was not updated"))?
        }
        _ => json!({}),
    };
    write_file(&path, &serde_json::to_string_pretty(&build(notes, &old))?).await
}

/// Cards that were moved stay where they are, and cards or arrows the user
/// added are kept.
fn build(notes: &[Note], old: &Value) -> Value {
    let list = |key: &str| old[key].as_array().cloned().unwrap_or_default();
    let ours = |v: &Value| v["id"].as_str().is_some_and(|id| id.starts_with(OURS));
    let old_nodes = list("nodes");
    let placed: HashMap<&str, &Value> =
        old_nodes.iter().filter(|n| ours(n)).filter_map(|n| Some((n["id"].as_str()?, n))).collect();

    let home = format!("{OURS}home");
    let hub = |k: NoteKind| format!("{OURS}{}", k.slug());
    let id = |n: &Note| format!("{OURS}{}/{}", n.kind.slug(), n.title);
    let mut wanted: Vec<(String, String, Option<NoteKind>)> = vec![(home.clone(), format!("{HOME}.md"), None)];
    for kind in NoteKind::ALL {
        wanted.push((hub(kind), format!("{}.md", kind.folder()), Some(kind)));
    }
    for n in notes {
        wanted.push((id(n), format!("{}/{}.md", n.kind.folder(), n.title), Some(n.kind)));
    }

    let current: HashSet<&str> = wanted.iter().map(|(id, ..)| id.as_str()).collect();
    let mut nodes: Vec<Value> = old_nodes.iter().filter(|n| !ours(n)).cloned().collect();
    let mut taken: Vec<[i64; 4]> = nodes
        .iter()
        .chain(placed.iter().filter(|(id, _)| current.contains(*id)).map(|(_, n)| *n))
        .filter_map(rect)
        .collect();

    for (i, (id, file, kind)) in wanted.iter().enumerate() {
        let mut node = match placed.get(id.as_str()) {
            Some(old) => (*old).clone(),
            None => {
                let spot = slots(*kind, (1..=4).contains(&i)).find(|s| !taken.iter().any(|t| overlap(s, t)));
                let [x, y, w, h] = spot.unwrap_or([0, 0, W, H]);
                taken.push([x, y, w, h]);
                json!({"id": id, "x": x, "y": y, "width": w, "height": h})
            }
        };
        node["type"] = json!("file");
        node["file"] = json!(file);
        if let Some(kind) = kind {
            node["color"] = json!(kind.color());
        }
        nodes.push(node);
    }

    let mut edges: Vec<Value> = list("edges").into_iter().filter(|e| !ours(e)).collect();
    let all: HashSet<String> = nodes.iter().filter_map(|n| n["id"].as_str().map(String::from)).collect();
    edges.retain(|e| [&e["fromNode"], &e["toNode"]].iter().all(|v| v.as_str().is_some_and(|s| all.contains(s))));
    let mut connect = |from: &str, to: &str, color: &str| {
        edges.push(json!({"id": format!("{OURS}{from}>{to}"), "fromNode": from, "toNode": to, "toEnd": "none", "color": color}));
    };
    for kind in NoteKind::ALL {
        connect(&home, &hub(kind), kind.color());
    }
    let by_title: HashMap<&str, &Note> = notes.iter().map(|n| (n.title.as_str(), n)).collect();
    let mut seen = HashSet::new();
    for n in notes {
        connect(&hub(n.kind), &id(n), n.kind.color());
        for other in n.links.iter().filter_map(|l| by_title.get(l.as_str())) {
            let (a, b) = (id(n), id(other));
            if seen.insert(if a < b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) }) {
                connect(&a, &b, n.kind.color());
            }
        }
    }
    json!({"nodes": nodes, "edges": edges})
}

/// Places to try for a card, from the middle outwards. Each category has a
/// corner of its own.
fn slots(kind: Option<NoteKind>, hub: bool) -> impl Iterator<Item = [i64; 4]> {
    let (left, up) = match kind {
        Some(NoteKind::Pattern) => (true, true),
        Some(NoteKind::Error) => (false, true),
        Some(NoteKind::Lesson) => (false, false),
        Some(NoteKind::Summary) | None => (true, false),
    };
    (0..).map(move |i| {
        let (mut x, mut y) = match (kind, hub) {
            (None, _) => return [-W / 2 + i * (W + GAP), -H / 2, W, H],
            (_, true) => (W + GAP + i * (W + GAP), H + GAP),
            _ => (2 * (W + GAP) + (i / ROWS) * (W + GAP), H + GAP + (i % ROWS) * (H + GAP)),
        };
        if left {
            x = -x - W;
        }
        if up {
            y = -y - H;
        }
        [x, y, W, H]
    })
}

fn rect(node: &Value) -> Option<[i64; 4]> {
    let n = |k: &str| node[k].as_f64().map(|v| v as i64);
    Some([n("x")?, n("y")?, n("width")?, n("height")?])
}

fn overlap(a: &[i64; 4], b: &[i64; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_free_of_overlaps_and_keeps_user_changes() {
        let mut notes: Vec<Note> = (0..40).map(|i| Note::new(NoteKind::ALL[i % 4], &format!("N{i}"), "x")).collect();
        notes[0].links = vec!["N1".into(), "gone".into()];
        notes[1].links = vec!["N0".into()];
        let mut canvas = build(&notes, &json!({}));
        let rects: Vec<_> = canvas["nodes"].as_array().unwrap().iter().filter_map(rect).collect();
        assert_eq!(rects.len(), 45);
        for (i, a) in rects.iter().enumerate() {
            assert!(!rects[i + 1..].iter().any(|b| overlap(a, b)));
        }
        // 4 hubs + 40 notes + one line for the mutual link.
        assert_eq!(canvas["edges"].as_array().unwrap().len(), 45);

        canvas["nodes"][10]["x"] = json!(9999);
        let moved = canvas["nodes"][10]["id"].clone();
        canvas["nodes"].as_array_mut().unwrap().push(json!({"id": "mine", "type": "text", "text": "hi", "x": 0, "y": 5000, "width": 10, "height": 10}));
        notes.push(Note::new(NoteKind::Error, "New", "x"));
        let next = build(&notes, &canvas);
        let nodes = next["nodes"].as_array().unwrap();
        assert!(nodes.iter().any(|n| n["id"] == moved && n["x"] == 9999));
        assert!(nodes.iter().any(|n| n["id"] == "mine"));
        assert_eq!(nodes.len(), 47);
    }
}
