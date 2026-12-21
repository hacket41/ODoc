//! Evens out a streamed reply. Services send text in bursts; shown as it comes,
//! it stutters.

#[derive(Debug, Default)]
pub struct Pace {
    waiting: String,
    /// Part of a character still owed from the last frame.
    owed: f64,
}

impl Pace {
    pub fn push(&mut self, text: &str) {
        self.waiting.push_str(text);
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// What to show for a frame of `seconds`. The more is waiting, the faster
    /// it goes, so it never falls far behind.
    pub fn take(&mut self, seconds: f64) -> String {
        if self.waiting.is_empty() {
            self.owed = 0.0;
            return String::new();
        }
        let waiting = self.waiting.chars().count() as f64;
        self.owed += (waiting * 7.0).max(90.0) * seconds;
        let count = self.owed.floor();
        self.owed -= count;
        let end = self.waiting.char_indices().nth(count as usize).map_or(self.waiting.len(), |(i, _)| i);
        self.waiting.drain(..end).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_is_spread_out_and_nothing_is_lost() {
        let text = "é word ".repeat(100);
        let mut pace = Pace::default();
        pace.push(&text);
        let (mut shown, mut frames) = (String::new(), 0);
        while !pace.is_empty() {
            let piece = pace.take(1.0 / 60.0);
            assert!(piece.chars().count() < 120);
            shown.push_str(&piece);
            frames += 1;
        }
        assert_eq!(shown, text);
        assert!((20..90).contains(&frames), "{frames} frames");
    }
}
