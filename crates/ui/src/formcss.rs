//! The style of a `.gform` screen: a small CSS in a `<style>` right inside `<screen>`, and
//! the `class` attribute of the components. Without a rule, a component keeps the look of
//! glove-ui (the theme of Glove); a rule changes only what it says.
//!
//! ```css
//! /* A comment. */
//! screen        { background: #1c1c1e; }
//! button.digit  { background: #333336; color: #ffffff; border-radius: 50%; font-size: 22; }
//! button.digit:hover  { background: #48484c; }
//! button.digit:active { background: #6a6a70; }
//! .op.lit       { background: #ffffff; color: theme.accent; }
//! #display      { font-size: 44; color: #ffffff; text-align: end; }
//! ```
//!
//! Selectors: a tag, `.class` (one or more), `#id`, combined (`button.op.lit`), with one state
//! (`:hover`, `:active`, `:disabled`); several separated by commas. The more specific rule wins
//! (an id over a class, a class over a tag, a state counts as a class); at the same weight, the
//! later one in the file.

use std::collections::HashMap;

/// The properties a rule can set.
pub const PROPERTIES: &[&str] = &["background", "color", "border-radius", "border", "font-size", "font-weight", "text-align", "appearance"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Normal,
    Hover,
    Active,
    Disabled,
}

#[derive(Clone, Debug, PartialEq)]
struct Selector {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    state: State,
}

impl Selector {
    fn weight(&self) -> u32 {
        self.id.is_some() as u32 * 100 + (self.classes.len() as u32 + (self.state != State::Normal) as u32) * 10 + self.tag.is_some() as u32
    }

    fn matches(&self, tag: &str, id: Option<&str>, classes: &[&str]) -> bool {
        self.tag.as_deref().is_none_or(|t| t == tag) && self.id.as_deref().is_none_or(|i| Some(i) == id) && self.classes.iter().all(|c| classes.contains(&c.as_str()))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Rule {
    selectors: Vec<Selector>,
    props: Vec<(String, String)>,
}

/// The rules of a `<style>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    rules: Vec<Rule>,
}

/// An error in the CSS: the line inside the `<style>` (from 1) and what is wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct CssError {
    pub line: u32,
    pub msg: String,
}

/// The style a component gets in a state: the properties of all the rules that match it.
pub type Style = HashMap<String, String>;

impl Sheet {
    pub fn parse(src: &str) -> Result<Sheet, CssError> {
        // Without the comments (their lines stay, for the errors).
        let mut text = String::with_capacity(src.len());
        let mut rest = src;
        while let Some(a) = rest.find("/*") {
            text.push_str(&rest[..a]);
            let Some(b) = rest[a + 2..].find("*/") else {
                return Err(CssError { line: line_at(src, src.len() - rest.len() + a), msg: "a comment without its */".into() });
            };
            text.extend(rest[a..a + 2 + b + 2].chars().filter(|c| *c == '\n'));
            rest = &rest[a + 2 + b + 2..];
        }
        text.push_str(rest);
        let mut rules = Vec::new();
        let mut at = 0;
        while let Some(open) = text[at..].find('{').map(|k| at + k) {
            let head = text[at..open].trim();
            let line = line_at(&text, at + (text[at..open].len() - text[at..open].trim_start().len()));
            let Some(close) = text[open..].find('}').map(|k| open + k) else {
                return Err(CssError { line, msg: format!("\"{head}\" opens {{ and does not close it }}") });
            };
            let mut selectors = Vec::new();
            for s in head.split(',') {
                selectors.push(selector(s.trim()).map_err(|msg| CssError { line, msg })?);
            }
            let mut props = Vec::new();
            for decl in text[open + 1..close].split(';') {
                let d = decl.trim();
                if d.is_empty() {
                    continue;
                }
                let dline = line_at(&text, open + 1 + text[open + 1..close].find(d).unwrap_or(0));
                let Some((k, v)) = d.split_once(':') else {
                    return Err(CssError { line: dline, msg: format!("\"{d}\" is not a property: write name: value;") });
                };
                let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
                if !PROPERTIES.contains(&k.as_str()) {
                    return Err(CssError { line: dline, msg: format!("unknown property \"{k}\" (the style of a screen knows: {})", PROPERTIES.join(", ")) });
                }
                props.push((k, v));
            }
            rules.push(Rule { selectors, props });
            at = close + 1;
        }
        if !text[at..].trim().is_empty() {
            return Err(CssError { line: line_at(&text, at + (text[at..].len() - text[at..].trim_start().len())), msg: format!("\"{}\" without {{ … }}", text[at..].trim()) });
        }
        Ok(Sheet { rules })
    }

    /// The rules of another sheet after these (a later `<style>` wins at the same weight).
    pub fn extend(&mut self, other: Sheet) {
        self.rules.extend(other.rules);
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// The style of a component (its tag, id and classes) in a state. A state takes the rules
    /// of the normal one and, over them, its own (`:hover` over the base).
    pub fn style(&self, tag: &str, id: Option<&str>, classes: &[&str], state: State) -> Style {
        let mut hits: Vec<(u32, usize, &Rule)> = Vec::new();
        for (k, r) in self.rules.iter().enumerate() {
            let w = r.selectors.iter().filter(|s| (s.state == State::Normal || s.state == state) && s.matches(tag, id, classes)).map(Selector::weight).max();
            if let Some(w) = w {
                hits.push((w, k, r));
            }
        }
        hits.sort_by_key(|h| (h.0, h.1));
        let mut out = Style::new();
        for (_, _, r) in hits {
            for (k, v) in &r.props {
                out.insert(k.clone(), v.clone());
            }
        }
        out
    }
}

fn line_at(text: &str, byte: usize) -> u32 {
    text[..byte.min(text.len())].matches('\n').count() as u32 + 1
}

fn selector(s: &str) -> Result<Selector, String> {
    if s.is_empty() {
        return Err("an empty selector".into());
    }
    if s.split(':').next().is_some_and(|b| b.trim() == "*") {
        let st = selector(&s.replacen('*', "x-any", 1))?.state;
        return Ok(Selector { tag: None, id: None, classes: Vec::new(), state: st });
    }
    let (body, state) = match s.split_once(':') {
        Some((b, st)) => (
            b,
            match st.trim() {
                "hover" => State::Hover,
                "active" | "pressed" => State::Active,
                "disabled" => State::Disabled,
                o => return Err(format!("unknown state \":{o}\" (there are :hover, :active and :disabled)")),
            },
        ),
        None => (s, State::Normal),
    };
    let mut sel = Selector { tag: None, id: None, classes: Vec::new(), state };
    let mut cur = String::new();
    let mut kind = 't';
    let ok = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    let flush = |kind: char, cur: &mut String, sel: &mut Selector| -> Result<(), String> {
        if cur.is_empty() {
            return if kind == 't' { Ok(()) } else { Err(format!("\"{s}\": a {} without a name", if kind == '#' { "#" } else { "." })) };
        }
        let v = std::mem::take(cur);
        match kind {
            '#' => sel.id = Some(v),
            '.' => sel.classes.push(v),
            _ => sel.tag = Some(glove_layout::vocab::tag(&v).to_string()),
        }
        Ok(())
    };
    for c in body.trim().chars() {
        match c {
            '.' | '#' => {
                flush(kind, &mut cur, &mut sel)?;
                kind = c;
            }
            c if ok(c) => cur.push(c),
            ' ' | '>' | '+' | '~' => return Err(format!("\"{s}\": one component per selector (no descendants)")),
            c => return Err(format!("\"{s}\": the character \"{c}\" is not of a selector")),
        }
    }
    flush(kind, &mut cur, &mut sel)?;
    Ok(sel)
}

/// `22`, `22px` → 22.
pub fn px(v: &str) -> Option<f32> {
    v.trim().trim_end_matches("px").trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rules_cascade_by_weight_and_order() {
        let s = Sheet::parse(
            "/* the keys */\nbutton { color: #111; }\n.digit, .op { background: #333; border-radius: 50%; }\nbutton.op { background: orange; }\n.op:hover { background: #ffb; }\n#eq { color: white; }",
        )
        .unwrap();
        let st = s.style("button", Some("eq"), &["op"], State::Normal);
        assert_eq!(st["background"], "orange");
        assert_eq!(st["color"], "white");
        assert_eq!(st["border-radius"], "50%");
        assert_eq!(s.style("button", Some("eq"), &["op"], State::Hover)["background"], "#ffb");
        // A label with no rule: nothing.
        assert!(s.style("label", None, &[], State::Normal).is_empty());
        // A Portuguese tag in the selector is the English one.
        let s = Sheet::parse("botao { color: red }").unwrap();
        assert_eq!(s.style("button", None, &[], State::Normal)["color"], "red");
    }

    #[test]
    fn the_errors_say_the_line() {
        assert_eq!(Sheet::parse("button {\n  colour: red;\n}").unwrap_err().line, 2);
        assert!(Sheet::parse("button { color: red").is_err());
        assert!(Sheet::parse("div p { color: red }").is_err());
        assert!(Sheet::parse("a:focus { color: red }").is_err());
    }
}
