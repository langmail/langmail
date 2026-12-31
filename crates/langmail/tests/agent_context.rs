//! Checks the context agents read in this repository against what it
//! describes: every repository path it names in backticks exists, so an
//! agent is never sent to a file or folder that is not there, every
//! placeholder domain it suggests is reserved by RFC 2606, and
//! `RELEASING.md` names every secret the release workflow reads.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The root `AGENTS.md`, `REVIEW.md`, the slash commands in
/// `.claude/commands/` and this repository's own skills (the folders in
/// `.agents/skills/` that `skills-lock.json` does not pin upstream).
fn context_files(root: &Path) -> Vec<PathBuf> {
    let mut files = vec![root.join("AGENTS.md"), root.join("REVIEW.md")];
    let lock = fs::read_to_string(root.join("skills-lock.json")).unwrap_or_default();
    let dirs = [root.join(".claude/commands"), root.join(".agents/skills")];
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if lock.contains(&format!("\"{name}\":")) {
                    continue;
                }
                for skill_file in fs::read_dir(&path).into_iter().flatten().flatten() {
                    files.push(skill_file.path());
                }
            } else {
                files.push(path);
            }
        }
    }
    files
        .into_iter()
        .filter(|f| f.extension().is_some_and(|e| e == "md"))
        .collect()
}

/// Backticked spans that look like a path into this repository: they
/// contain a `/`, no spaces or placeholders, and start at a top-level entry
/// of the repository. That skips `owner/repo` names and paths in other
/// repositories.
fn repo_paths(text: &str, root: &Path) -> Vec<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .filter(|span| span.contains('/') && !span.contains([' ', '<', '{', '*', '$']))
        .filter(|span| {
            let first = span.trim_start_matches('/').split('/').next().unwrap_or("");
            !first.is_empty() && root.join(first).exists()
        })
        .map(str::to_string)
        .collect()
}

#[test]
fn backticked_repo_paths_exist() {
    let root = repo_root();
    let mut missing = Vec::new();
    for file in context_files(&root) {
        let text = fs::read_to_string(&file).unwrap();
        let dir = file.parent().unwrap();
        for span in repo_paths(&text, &root) {
            let relative = span.trim_start_matches('/');
            if !root.join(relative).exists() && !dir.join(relative).exists() {
                let file = file.strip_prefix(&root).unwrap_or(&file).display();
                missing.push(format!("{file}: `{span}`"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "paths that do not exist:\n{}",
        missing.join("\n")
    );
}

/// `WORKFLOW.md` (Rules) asks for an RFC 2606 reserved domain wherever a
/// fixture or test needs an address, so the context never suggests a
/// look-alike such as `example-shop.com`, which anyone can register.
#[test]
fn placeholder_domains_are_reserved() {
    let root = repo_root();
    let mut found = Vec::new();
    for file in context_files(&root) {
        let text = fs::read_to_string(&file).unwrap();
        for (start, _) in text.match_indices("example") {
            let rest = &text[start + "example".len()..];
            let label_end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || "-_*<>".contains(c)))
                .unwrap_or(rest.len());
            let after = &rest[label_end..];
            let tld = [".com", ".org", ".net"]
                .iter()
                .any(|tld| after.starts_with(tld));
            let before_ok = text[..start]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '-'));
            if label_end > 0 && tld && before_ok {
                let file = file.strip_prefix(&root).unwrap_or(&file).display();
                found.push(format!(
                    "{file}: {}",
                    &text[start..start + "example".len() + label_end + 4]
                ));
            }
        }
    }
    assert!(
        found.is_empty(),
        "placeholder domains outside RFC 2606:\n{}",
        found.join("\n")
    );
}

/// `RELEASING.md` is where an agent or maintainer learns what the release
/// needs, so every secret the release workflow reads is named there.
#[test]
fn releasing_md_names_every_release_secret() {
    let root = repo_root();
    let workflow = fs::read_to_string(root.join(".github/workflows/release.yml")).unwrap();
    let releasing = fs::read_to_string(root.join("RELEASING.md")).unwrap();
    let mut missing: Vec<&str> = workflow
        .split("secrets.")
        .skip(1)
        .map(|rest| {
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .filter(|name| !name.is_empty() && !releasing.contains(&format!("`{name}`")))
        .collect();
    missing.sort_unstable();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "secrets release.yml reads that RELEASING.md does not name: {missing:?}"
    );
}
