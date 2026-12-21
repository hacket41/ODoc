//! Finds the notes that matter for a piece of text: the agent's long-term memory.

use crate::note::{Note, NoteKind};
use std::collections::{HashMap, HashSet};

const STOPWORDS: &[&str] = &[
    "the", "and", "for", "that", "this", "with", "from", "was", "are", "not", "but", "have", "has", "had",
    "you", "your", "its", "into", "when", "then", "than", "what", "why", "how", "can", "could", "should",
    "would", "will", "did", "does", "use", "used", "using", "there", "their", "they", "them", "which",
    "while", "where", "because", "about", "also", "one", "all", "any", "been", "being", "our", "out",
];

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() > 2 && !STOPWORDS.contains(&w.as_str()))
        .collect()
}

/// The notes closest to `query`, best first. Mistakes that keep coming back
/// rank above ones seen once.
pub fn recall<'a>(notes: &'a [Note], query: &str, kinds: &[NoteKind], limit: usize) -> Vec<&'a Note> {
    let query: HashSet<String> = words(query).into_iter().collect();
    let mut seen_in: HashMap<String, usize> = HashMap::new();
    let mut docs = vec![];

    for note in notes.iter().filter(|n| kinds.contains(&n.kind)) {
        let mut weights: HashMap<String, f32> = HashMap::new();
        for w in words(&note.content) {
            *weights.entry(w).or_default() += 1.0;
        }
        for w in words(&note.title).into_iter().chain(words(&note.tags.join(" "))) {
            *weights.entry(w).or_default() += 3.0;
        }
        for w in weights.keys() {
            *seen_in.entry(w.clone()).or_default() += 1;
        }
        docs.push((note, weights));
    }

    let total = docs.len() as f32;
    let mut scored: Vec<(f32, &Note)> = docs
        .into_iter()
        .filter_map(|(note, weights)| {
            let score: f32 = query
                .iter()
                .filter_map(|w| {
                    let tf = weights.get(w)?;
                    let idf = (1.0 + total / seen_in[w] as f32).ln();
                    Some(idf * tf / (tf + 1.5))
                })
                .sum();
            (score > 0.0).then(|| (score * (1.0 + 0.25 * (note.occurrences as f32).ln()), note))
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    scored.into_iter().take(limit).map(|(_, n)| n).collect()
}

/// Mistakes that happened more than once, most frequent first.
pub fn recurring(notes: &[Note], limit: usize) -> Vec<&Note> {
    let mut found: Vec<&Note> =
        notes.iter().filter(|n| n.kind == NoteKind::Error && n.occurrences > 1).collect();
    found.sort_by(|a, b| b.occurrences.cmp(&a.occurrences).then_with(|| a.title.cmp(&b.title)));
    found.truncate(limit);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_by_relevance_and_repetition() {
        let mut often = Note::new(NoteKind::Error, "Mutex held across await", "deadlock in tokio");
        often.occurrences = 5;
        let once = Note::new(NoteKind::Error, "Mutex held across await again", "deadlock in tokio");
        let other = Note::new(NoteKind::Error, "CSS overflow", "flexbox");
        let notes = [other, once, often];
        let hits = recall(&notes, "why does my tokio mutex deadlock?", &NoteKind::ALL, 5);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].occurrences, 5);
        assert_eq!(recurring(&notes, 5).len(), 1);
    }
}
