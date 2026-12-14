//! Text snippets: texts the person keeps, with a name and a keyword, to paste anywhere
//! from the Quick Search. They live in `~/.config/glove/snippets.toml`, a file one can
//! read and edit by hand.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snippet {
    pub name: String,
    /// A short word to find it by (optional).
    pub keyword: String,
    /// The text; `{data}`, `{hora}` and `{area}` are replaced when it is pasted.
    pub text: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    snippet: Vec<Snippet>,
}

pub fn path() -> PathBuf {
    crate::path().with_file_name("snippets.toml")
}

/// The snippets of a file (none when it does not exist or cannot be read).
pub fn load_from(path: &std::path::Path) -> Vec<Snippet> {
    std::fs::read_to_string(path).ok().and_then(|t| toml::from_str::<File>(&t).ok()).map(|f| f.snippet).unwrap_or_default()
}

pub fn save_to(path: &std::path::Path, snippets: &[Snippet]) -> std::io::Result<()> {
    let text = toml::to_string_pretty(&File { snippet: snippets.to_vec() }).map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

pub fn load() -> Vec<Snippet> {
    load_from(&path())
}

pub fn save(snippets: &[Snippet]) -> std::io::Result<()> {
    save_to(&path(), snippets)
}

/// The text with the markers replaced: `{data}` (or `{date}`) by the date, `{hora}` (or
/// `{time}`) by the time and `{area}` (or `{clipboard}`) by what the clipboard holds.
pub fn expand(text: &str, date: &str, time: &str, clipboard: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let with = [("{data}", date), ("{date}", date), ("{hora}", time), ("{time}", time), ("{area}", clipboard), ("{clipboard}", clipboard)];
        match with.iter().find(|(m, _)| tail.starts_with(m)) {
            Some((marker, value)) => {
                // What comes in is never looked at again: a clipboard with "{data}" in
                // it is pasted as it is.
                out.push_str(value);
                rest = &tail[marker.len()..];
            }
            None => {
                out.push('{');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Today's date (14/12/2026) and the time now (09:05), in the time zone of the machine.
pub fn date_and_time(now: std::time::SystemTime) -> (String, String) {
    let t = now.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&t, &mut tm);
    }
    (format!("{:02}/{:02}/{}", tm.tm_mday, tm.tm_mon + 1, tm.tm_year + 1900), format!("{:02}:{:02}", tm.tm_hour, tm.tm_min))
}

/// The text of a snippet as it is pasted now.
pub fn expand_now(text: &str, clipboard: &str) -> String {
    let (date, time) = date_and_time(std::time::SystemTime::now());
    expand(text, &date, &time, clipboard)
}

/// Whether a snippet has every word (already normalized by the caller's `fold`) in its
/// name, keyword or text.
pub fn matches(s: &Snippet, words: &[&str], fold: impl Fn(&str) -> String) -> bool {
    let all = fold(&format!("{} {} {}", s.name, s.keyword, s.text));
    words.iter().all(|w| all.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_marker() {
        assert_eq!(expand("Atenciosamente, {data}", "14/12/2026", "09:05", ""), "Atenciosamente, 14/12/2026");
        assert_eq!(expand("{date}", "14/12/2026", "09:05", ""), "14/12/2026");
    }

    #[test]
    fn the_time_marker() {
        assert_eq!(expand("Enviado às {hora}.", "14/12/2026", "09:05", ""), "Enviado às 09:05.");
        assert_eq!(expand("{time}{time}", "", "09:05", ""), "09:0509:05");
    }

    #[test]
    fn the_clipboard_marker() {
        assert_eq!(expand("Segue o link: {area}", "", "", "https://exemplo.org"), "Segue o link: https://exemplo.org");
        // What comes from the clipboard is not expanded again.
        assert_eq!(expand("[{area}] {data}", "D", "", "{data}"), "[{data}] D");
        assert_eq!(expand("{clipboard}", "", "", "x"), "x");
    }

    #[test]
    fn what_is_not_a_marker_stays() {
        assert_eq!(expand("{outro} { {data", "D", "H", "A"), "{outro} { {data");
        assert_eq!(expand("sem nada", "D", "H", "A"), "sem nada");
        assert_eq!(expand("ação {data} é", "D", "H", "A"), "ação D é");
    }

    #[test]
    fn the_date_and_the_time_have_two_digits() {
        let (date, time) = date_and_time(std::time::SystemTime::now());
        assert_eq!((date.len(), time.len()), (10, 5));
        assert_eq!((&date[2..3], &date[5..6], &time[2..3]), ("/", "/", ":"));
    }

    #[test]
    fn the_file_is_plain_text_and_comes_back() {
        let dir = std::env::temp_dir().join(format!("glove-snippets-{}", std::process::id()));
        let file = dir.join("snippets.toml");
        let list = vec![
            Snippet { name: "Assinatura".into(), keyword: "ass".into(), text: "Atenciosamente,\nFulano — {data}".into() },
            Snippet { name: "Endereço".into(), keyword: String::new(), text: "Rua \"das Flores\", 10".into() },
        ];
        save_to(&file, &list).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("[[snippet]]") && text.contains("name = \"Assinatura\"") && text.contains("Fulano"));
        assert_eq!(load_from(&file), list);
        assert!(load_from(&dir.join("missing.toml")).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn found_by_name_keyword_and_text() {
        let s = Snippet { name: "Assinatura".into(), keyword: "ass".into(), text: "Atenciosamente, Fulano".into() };
        let fold = |t: &str| t.to_lowercase();
        assert!(matches(&s, &["assin"], fold) && matches(&s, &["fulano", "ass"], fold));
        assert!(!matches(&s, &["beltrano"], fold));
    }
}
