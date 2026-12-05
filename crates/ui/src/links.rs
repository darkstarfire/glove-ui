//! Links in text: the address under a point of a line, and opening it in the app the
//! system has for it (the browser for a web page). The Terminal and the Glove Writer open
//! them with Ctrl+click; the Glove brings the browser to the front when it gets one.

/// The address in `text` that covers the byte `at` (`http://…`, `https://…`, `ftp://…`,
/// `file://…`, `mailto:…`, or `www.…`, which gets `https://` in front). The punctuation
/// that ends a sentence after it is left out.
pub fn url_at(text: &str, at: usize) -> Option<String> {
    let stop = |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}' | '|');
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let start = text[..at].rfind(stop).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
    let end = text[at..].find(stop).map_or(text.len(), |i| at + i);
    let word = text[start..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
    // The click has to be on the address, not on the punctuation after it.
    if word.is_empty() || at > start + word.len() {
        return None;
    }
    let lower = word.to_ascii_lowercase();
    let schemes = ["http://", "https://", "ftp://", "file://"];
    if schemes.iter().any(|s| lower.starts_with(s) && word.len() > s.len()) || (lower.starts_with("mailto:") && word.len() > 7) {
        return Some(word.to_string());
    }
    if lower.starts_with("www.") && word.len() > 4 && word[4..].contains('.') {
        return Some(format!("https://{word}"));
    }
    None
}

/// Opens `url` in the app the system has for it (`xdg-open`), without waiting for it.
pub fn open_url(url: &str) {
    if let Ok(mut child) = std::process::Command::new("xdg-open").arg(url).spawn() {
        std::thread::spawn(move || child.wait());
    }
}

#[cfg(test)]
mod tests {
    use super::url_at;

    #[test]
    fn the_address_under_the_point() {
        let line = "veja https://glove.dev/docs?a=1. e (www.exemplo.com.br), ou nada";
        let at = |s: &str| line.find(s).unwrap();
        assert_eq!(url_at(line, at("glove.dev")).as_deref(), Some("https://glove.dev/docs?a=1"));
        assert_eq!(url_at(line, at("https")).as_deref(), Some("https://glove.dev/docs?a=1"));
        assert_eq!(url_at(line, at("exemplo")).as_deref(), Some("https://www.exemplo.com.br"));
        assert_eq!(url_at(line, at("veja")), None);
        assert_eq!(url_at(line, at("nada")), None);
        // Markdown: the address inside the parentheses.
        let md = "[site](https://a.org/x) fim";
        assert_eq!(url_at(md, md.find("a.org").unwrap()).as_deref(), Some("https://a.org/x"));
        assert_eq!(url_at("mailto:eu@exemplo.com", 3).as_deref(), Some("mailto:eu@exemplo.com"));
        assert_eq!(url_at("https://", 2), None);
        // Accents before the address (bytes, not characters).
        let pt = "ação: https://á.com";
        assert_eq!(url_at(pt, pt.find("https").unwrap() + 3).as_deref(), Some("https://á.com"));
    }
}
