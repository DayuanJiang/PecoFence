//! The names several files get when they are renamed together (F2 or 重命名 on a selection), as
//! File Explorer gives them (measured on Server 2025, 2026-12-22): one typed name, each file
//! with its own extension, and a number in parentheses where names would be the same.

use std::collections::HashSet;

/// A file name as (stem, extension with its dot). A leading dot (`.gitignore`) starts no extension.
pub fn split_ext(file_name: &str) -> (&str, &str) {
    match file_name.rfind('.') {
        Some(i) if i > 0 => file_name.split_at(i),
        _ => (file_name, ""),
    }
}

/// `neu (7)` as (`neu`, 7).
fn trailing_number(name: &str) -> Option<(&str, u32)> {
    let (stem, number) = name.strip_suffix(')')?.rsplit_once(" (")?;
    let digits = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    (digits && !stem.is_empty()).then(|| Some((stem, number.parse().ok()?)))?
}

/// The new file names, in the order of `exts` (the extension each file keeps, with its dot;
/// empty for a folder or a file without one). Two files with one extension: all of them are
/// numbered from (1). Else each takes the typed name as it is, and the second one of a name
/// is (2). A typed `neu (7)` counts on from 7. `taken(i, name)`: another file already has the
/// name where file `i` stands; the next free number is used then.
pub fn series_names(
    typed: &str,
    exts: &[String],
    taken: impl Fn(usize, &str) -> bool,
) -> Vec<String> {
    let mut seen = HashSet::new();
    let numbered = (exts.iter()).any(|e| !e.is_empty() && !seen.insert(e.to_lowercase()));
    let (stem, first) = match trailing_number(typed) {
        Some((stem, n)) => (stem, Some(n)),
        None => (typed, numbered.then_some(1)),
    };
    let mut given = HashSet::new();
    let name_of = |(i, ext): (usize, &String)| {
        let plain = first.is_none().then(|| format!("{typed}{ext}"));
        let counted = (first.unwrap_or(2)..).map(|n| format!("{stem} ({n}){ext}"));
        let mut names = plain.into_iter().chain(counted);
        let free = names.find(|n| !given.contains(&n.to_lowercase()) && !taken(i, n));
        let name = free.unwrap_or_else(|| format!("{typed}{ext}"));
        given.insert(name.to_lowercase());
        name
    };
    exts.iter().enumerate().map(name_of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(typed: &str, exts: &[&str], there: &[&str]) -> Vec<String> {
        let exts: Vec<String> = exts.iter().map(|e| e.to_string()).collect();
        series_names(typed, &exts, |_, n| there.contains(&n))
    }

    #[test]
    fn files_of_one_kind_are_numbered_from_one() {
        assert_eq!(
            named("neu", &[".txt", ".txt", ".TXT"], &[]),
            ["neu (1).txt", "neu (2).txt", "neu (3).TXT"]
        );
        // Each extension counts for itself; one that stands alone is numbered too.
        assert_eq!(
            named("neu", &[".pdf", ".txt", ".lnk", "", "", ".txt"], &[]),
            [
                "neu (1).pdf",
                "neu (1).txt",
                "neu (1).lnk",
                "neu (1)",
                "neu (2)",
                "neu (2).txt"
            ]
        );
    }

    #[test]
    fn files_of_different_kinds_and_folders_take_the_plain_name() {
        assert_eq!(
            named("neu", &[".txt", ".docx"], &[]),
            ["neu.txt", "neu.docx"]
        );
        assert_eq!(
            named("neu", &["", "", ".txt"], &[]),
            ["neu", "neu (2)", "neu.txt"]
        );
        assert_eq!(
            named("neu", &[".txt", ".docx"], &["neu.txt"]),
            ["neu (2).txt", "neu.docx"]
        );
    }

    #[test]
    fn a_taken_number_is_passed_over_and_a_typed_number_counts_on() {
        assert_eq!(
            named(
                "neu",
                &[".txt", ".txt", ".txt"],
                &["neu.txt", "neu (2).txt"]
            ),
            ["neu (1).txt", "neu (3).txt", "neu (4).txt"]
        );
        assert_eq!(
            named("neu (7)", &[".txt", ".txt"], &[]),
            ["neu (7).txt", "neu (8).txt"]
        );
        assert_eq!(named("neu 5", &["", ""], &[]), ["neu 5", "neu 5 (2)"]);
        assert_eq!(named("(3)", &[".a", ".a"], &[]), ["(3) (1).a", "(3) (2).a"]);
    }

    #[test]
    fn extensions_start_at_the_last_dot() {
        assert_eq!(split_ext("a.tar.gz"), ("a.tar", ".gz"));
        assert_eq!(split_ext("README"), ("README", ""));
        assert_eq!(split_ext(".gitignore"), (".gitignore", ""));
    }
}
