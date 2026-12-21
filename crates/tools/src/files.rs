//! Files named in a question, as `@src/main.rs`.

use std::path::{Path, PathBuf};

/// Longest file taken whole. Larger ones crowd out the question.
const MAX_BYTES: u64 = 60_000;

#[derive(Debug, PartialEq)]
pub struct Attached {
    pub name: String,
    pub text: String,
}

/// Files that tend to hold secrets. The same ones that `project` leaves out.
fn is_secret(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    name.starts_with(".env") || name.ends_with(".pem") || name.ends_with(".key")
}

/// The files that `text` names with an @, and what is wrong with the others.
/// An @ that names nothing is ordinary text, such as `@decorator`.
pub fn attached(text: &str, dir: &Path) -> (Vec<Attached>, Vec<String>) {
    let (mut files, mut problems) = (vec![], vec![]);
    for word in text.split_whitespace().filter_map(|w| w.strip_prefix('@')) {
        // A sentence may end right after the name.
        let trimmed = word.trim_end_matches(['.', ',', ';', ':', '?', '!', ')']);
        let Some(name) = [word, trimmed].into_iter().find(|n| !n.is_empty() && dir.join(n).is_file()) else { continue };
        if files.iter().any(|f: &Attached| f.name == name) {
            continue;
        }
        match read(&dir.join(name)) {
            Ok(text) => files.push(Attached { name: name.into(), text }),
            Err(why) => problems.push(format!("{name} {why}")),
        }
    }
    (files, problems)
}

fn read(path: &Path) -> Result<String, String> {
    // A link may have a harmless name and lead to a secret.
    let real = path.canonicalize().map_err(|e| format!("can't be read: {e}"))?;
    if is_secret(path) || is_secret(&real) {
        return Err("is left out: it may hold secrets".into());
    }
    if real.metadata().is_ok_and(|m| m.len() > MAX_BYTES) {
        return Err("is left out: it is larger than 60 kB".into());
    }
    std::fs::read_to_string(&real).map_err(|_| "is left out: it is not text".into())
}

/// Paths that start with `typed`, folders with a slash at the end.
pub fn matching(typed: &str, dir: &Path) -> Vec<String> {
    let (folder, start) = typed.rsplit_once('/').map_or(("", typed), |(f, s)| (f, s));
    let within: PathBuf = if typed.starts_with('/') { PathBuf::from("/").join(folder) } else { dir.join(folder) };
    let Ok(entries) = std::fs::read_dir(within) else { return vec![] };
    let mut found: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let hidden = name.starts_with('.') && !start.starts_with('.');
            if hidden || !name.starts_with(start) || is_secret(Path::new(&name)) {
                return None;
            }
            let slash = if e.path().is_dir() { "/" } else { "" };
            Some(if typed.contains('/') { format!("{folder}/{name}{slash}") } else { format!("{name}{slash}") })
        })
        .collect();
    found.sort();
    found.truncate(50);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_named_files_but_not_secrets() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.rs"), "fn a() {}").unwrap();
        std::fs::write(dir.join(".env"), "TOKEN=1").unwrap();
        std::fs::write(dir.join("big.log"), "x".repeat(70_000)).unwrap();
        std::fs::write(dir.join("b.bin"), [0xff, 0xfe, 0x00]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join(".env"), dir.join("notes.txt")).unwrap();

        let (files, problems) = attached("why does @src/a.rs, or @src/a.rs fail? mail me@x.y @nothing", dir);
        assert_eq!(files, [Attached { name: "src/a.rs".into(), text: "fn a() {}".into() }]);
        assert!(problems.is_empty());
        let (files, problems) = attached("@.env @big.log @b.bin", dir);
        assert!(files.is_empty() && problems.len() == 3);
        #[cfg(unix)]
        assert!(attached("@notes.txt", dir).0.is_empty());

        assert_eq!(matching("s", dir), ["src/"]);
        assert_eq!(matching("src/", dir), ["src/a.rs"]);
        assert!(matching(".e", dir).is_empty());
    }
}
