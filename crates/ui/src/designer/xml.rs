//! The colors of the XML in the code editor (tags, attributes, values, comments).

use crate::code::CodeDoc;
use crate::paint::Color;
use crate::paint::draw::rgba;
use crate::{Decorate, LineStyle};

pub struct XmlColors {
    pub tag: Color,
    pub attr: Color,
    pub value: Color,
    pub comment: Color,
    pub punct: Color,
}

impl XmlColors {
    pub fn new(dark: bool) -> Self {
        if dark {
            XmlColors { tag: rgba(110, 170, 255, 255), attr: rgba(230, 180, 110, 255), value: rgba(150, 210, 130, 255), comment: rgba(120, 125, 135, 255), punct: rgba(160, 160, 170, 255) }
        } else {
            XmlColors { tag: rgba(20, 80, 200, 255), attr: rgba(160, 80, 0, 255), value: rgba(20, 130, 40, 255), comment: rgba(130, 130, 140, 255), punct: rgba(110, 110, 120, 255) }
        }
    }
}

/// Colors each line by itself (a comment or a value over several lines is rare in a `.gform`).
pub struct XmlDeco {
    pub colors: XmlColors,
}

impl Decorate for XmlDeco {
    fn style(&mut self, doc: &CodeDoc, line: usize) -> LineStyle {
        let mut st = LineStyle::default();
        if line >= doc.rope().len_lines() {
            return st;
        }
        let text: Vec<char> = doc.rope().line(line).chars().collect();
        let c = &self.colors;
        let mut i = 0;
        let mut in_tag = false;
        while i < text.len() {
            let ch = text[i];
            if text[i..].starts_with(&['<', '!', '-', '-']) {
                let end = (i + 4..text.len().saturating_sub(2)).find(|&k| text[k..].starts_with(&['-', '-', '>'])).map_or(text.len(), |k| k + 3);
                st.colors.push((i, end, c.comment));
                i = end;
                continue;
            }
            if ch == '<' {
                in_tag = true;
                let s = i;
                i += 1;
                if i < text.len() && (text[i] == '/' || text[i] == '?') {
                    i += 1;
                }
                st.colors.push((s, i, c.punct));
                let n = i;
                while i < text.len() && (text[i].is_alphanumeric() || matches!(text[i], '-' | '_' | ':')) {
                    i += 1;
                }
                st.colors.push((n, i, c.tag));
                continue;
            }
            if in_tag {
                if ch == '>' || (ch == '/' && text.get(i + 1) == Some(&'>')) {
                    let e = if ch == '/' { i + 2 } else { i + 1 };
                    st.colors.push((i, e, c.punct));
                    i = e;
                    in_tag = false;
                    continue;
                }
                if ch == '"' || ch == '\'' {
                    let end = (i + 1..text.len()).find(|&k| text[k] == ch).map_or(text.len(), |k| k + 1);
                    st.colors.push((i, end, c.value));
                    i = end;
                    continue;
                }
                if ch.is_alphabetic() {
                    let s = i;
                    while i < text.len() && (text[i].is_alphanumeric() || matches!(text[i], '-' | '_' | ':')) {
                        i += 1;
                    }
                    st.colors.push((s, i, c.attr));
                    continue;
                }
            }
            i += 1;
        }
        st
    }
}
