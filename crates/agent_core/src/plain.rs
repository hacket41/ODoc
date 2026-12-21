//! Takes emojis out of what models write. Asking them not to is not enough.

fn is_emoji(c: char) -> bool {
    matches!(u32::from(c), 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x231A..=0x231B | 0x23E9..=0x23FA)
}

/// `text` without emojis. Code blocks are left alone: there they are data.
pub fn plain(text: &str) -> String {
    let mut fenced = false;
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let fence = line.trim_start().starts_with("```");
            if fence {
                fenced = !fenced;
            }
            if fence || fenced { line.to_string() } else { plain_line(line) }
        })
        .collect();
    lines.join("\n")
}

fn plain_line(line: &str) -> String {
    if !line.contains(is_emoji) {
        return line.to_string();
    }
    let mut out = String::new();
    let mut after_emoji = false;
    for c in line.chars() {
        // Joiners and variation marks belong to the emoji before them. They
        // also occur in ordinary writing, such as Nepali, and stay there.
        if is_emoji(c) || (after_emoji && matches!(c, '\u{200D}' | '\u{FE0F}')) {
            after_emoji = true;
            continue;
        }
        if after_emoji && c == ' ' && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        after_emoji = false;
        out.push(c);
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn removes_emojis_only() {
        assert_eq!(plain("\u{1F680} Fast \u{2705} done \u{1F468}\u{200D}\u{1F4BB}"), "Fast done");
        assert_eq!(plain("  - caf\u{e9} a -> b"), "  - caf\u{e9} a -> b");
        let nepali = "\u{930}\u{94D}\u{200D}\u{92F}";
        assert_eq!(plain(nepali), nepali);
        let code = "```\nprint('\u{2705}')\n```";
        assert_eq!(plain(code), code);
    }
}
