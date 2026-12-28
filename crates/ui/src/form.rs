//! Glove Forms: telas descritas em XML (`.gform`), desenhadas com os widgets do glove-ui.
//!
//! ```xml
//! <tela titulo="Cadastro" margem="20">
//!   <grade colunas="2" largura-rotulo="90">
//!     <rotulo texto="Nome:"/>  <campo id="nome" largura="220"/>
//!     <rotulo texto="Plano:"/> <menu id="plano" itens="Grátis|Pro"/>
//!   </grade>
//!   <caixa id="avisos" texto="Receber avisos" marcado="sim"/>
//!   <linha><botao id="cancelar" texto="Cancelar"/><botao id="salvar" texto="Salvar" padrao="sim"/></linha>
//! </tela>
//! ```
//!
//! O código fala com a tela pelos ids, no modo imediato do glove-ui:
//!
//! ```ignore
//! form.show(ui);
//! if form.clicked("salvar") { salvar(form.text("nome")); }
//! form.set("aviso", "texto", "Salvo");
//! ```
//!
//! O arquivo é lido uma vez (a árvore fica guardada, com a linha e a coluna de cada tag) e,
//! a cada quadro, `show` a percorre chamando os mesmos widgets que um app escrito à mão
//! chamaria. Sem estilo nenhum, tudo fica com a cara do Glove e segue o tema do usuário.

use std::collections::HashMap;
use std::path::Path;

use crate::{Rect, TextBuffer, Ui};
use glove_paint::Color;

/// Um erro no `.gform`, com o lugar (linha e coluna a partir de 1).
#[derive(Clone, Debug, PartialEq)]
pub struct FormError {
    pub line: u32,
    pub col: u32,
    pub msg: String,
}

impl std::fmt::Display for FormError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.msg)
    }
}

impl std::error::Error for FormError {}

/// As tags que a tela conhece e os atributos próprios de cada uma (os comuns valem para
/// todas: `id`, `visivel`, `ativo`, `dica`, `largura`, `altura`).
pub const TAGS: &[(&str, &[&str])] = &[
    ("screen", &["title", "spacing", "width", "height", "min-width", "min-height", "resizable"]),
    ("constraints", &["padding"]),
    ("stack", &["gravity"]),
    ("guide", &["orientation", "position"]),
    ("barrier", &["side", "ids"]),
    ("group", &["ids", "visible"]),
    ("flow", &["ids", "wrap", "spacing", "gravity"]),
    ("column", &["spacing", "gravity"]),
    ("row", &["spacing", "gravity"]),
    ("grid", &["columns", "label-width", "spacing"]),
    ("panel", &["title", "spacing"]),
    ("scroll", &["spacing", "direction"]),
    ("tabs", &["selected"]),
    ("tab", &["title", "spacing"]),
    ("label", &["text", "color", "bold", "size"]),
    ("title", &["text", "color"]),
    ("small", &["text", "color"]),
    ("paragraph", &["text"]),
    ("button", &["text", "default"]),
    ("field", &["value"]),
    ("password", &["value"]),
    ("search", &["value", "placeholder"]),
    ("textarea", &["value"]),
    ("checkbox", &["text", "checked"]),
    ("radio", &["items", "selected"]),
    ("dropdown", &["items", "selected"]),
    ("slider", &["min", "max", "value"]),
    ("list", &["items", "selected"]),
    ("progress", &["value"]),
    ("separator", &[]),
    ("spacer", &["size"]),
    // A variant of the screen for a size (the alternative layouts of Android): its `<set>`
    // change attributes of components while the window fits it.
    ("variant", &["min-width", "max-width", "min-height", "max-height"]),
    ("set", &[]),
];

pub const COMMON: &[&str] = &["id", "visible", "enabled", "tooltip", "width", "height"];

pub const CONTAINERS: &[&str] = &["screen", "column", "row", "grid", "panel", "scroll", "tabs", "tab", "constraints", "stack", "variant"];

/// Os atributos de disposição, que valem em todos os componentes (o motor `glove-layout`):
/// as âncoras num `<restricoes>`, os tamanhos, as margens e os recuos.
pub const LAYOUT: &[&str] = &[
    "top", "bottom", "start", "end", "left", "right", "baseline",
    "margin", "margin-h", "margin-v", "margin-top", "margin-bottom", "margin-start", "margin-end", "margin-left", "margin-right",
    "padding", "padding-h", "padding-v", "padding-top", "padding-bottom", "padding-start", "padding-end", "padding-left", "padding-right",
    "gone-margin-top", "gone-margin-bottom", "gone-margin-start", "gone-margin-end",
    "bias-h", "bias-v", "chain-h", "chain-v", "weight", "weight-h", "weight-v", "ratio",
    "min-width", "max-width", "min-height", "max-height", "align", "circle", "radius", "angle",
];

/// Um nó da tela: a tag, os atributos (na ordem do arquivo) e os filhos.
#[derive(Clone, Debug)]
pub struct Node {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<usize>,
    /// Onde a tag começa no texto: linha e coluna (a partir de 1) e o byte.
    pub line: u32,
    pub col: u32,
    pub start: usize,
    /// O byte logo depois do fim do nó (o `/>` ou o `</tag>`): o nó inteiro é `start..end`.
    pub end: usize,
    /// Onde está, no texto, o valor de cada atributo (sem as aspas), na ordem de `attrs`.
    pub values: Vec<std::ops::Range<usize>>,
    /// Onde um atributo novo entra na tag de abertura (antes do `>` ou do `/>`).
    pub attr_at: usize,
    /// Onde um filho novo entra no fim de um contêiner (antes do `</tag>`); sem filhos e
    /// fechado com `/>`, o próprio `/>` (o desenhador o troca por `>…</tag>`).
    pub inner_end: usize,
    /// O contêiner do nó (a tela não tem).
    pub parent: Option<usize>,
}

impl Node {
    /// O valor de um atributo.
    /// The value of an attribute, by its English name (a Portuguese alias also works).
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.get(&glove_layout::vocab::attr(k))
    }
}

impl Node {
    fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    fn yes(&self, k: &str, default: bool) -> bool {
        match self.get(k) {
            Some(v) => matches!(v, "yes" | "true" | "1" | "sim"),
            None => default,
        }
    }
    fn num(&self, k: &str) -> Option<f32> {
        self.get(k).and_then(|v| v.trim().parse().ok())
    }
}

/// O estado de um componente com id (o que o usuário muda).
#[derive(Debug)]
enum State {
    Text(String),
    Buf(TextBuffer),
    Bool(bool),
    Num(f32),
    Index(usize),
    Pick(Option<usize>),
}

/// O que aconteceu num componente neste quadro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Clicked,
    Changed,
}

/// Uma tela carregada de um `.gform`.
pub struct Form {
    nodes: Vec<Node>,
    ids: HashMap<String, usize>,
    state: HashMap<usize, State>,
    /// O tamanho que o conteúdo de um contêiner usou no quadro anterior (o painel desenha a
    /// moldura antes do conteúdo, e a rolagem precisa da altura dele).
    sizes: HashMap<usize, (f32, f32)>,
    scroll: HashMap<usize, f32>,
    events: Vec<(usize, EventKind)>,
    /// O modo do desenhador: guarda a área de cada nó desenhado no quadro (`rects`).
    design: bool,
    rects: Vec<(usize, Rect)>,
    /// A árvore do motor de disposição (o `<restricoes>` e as `<camadas>`), com os índices de
    /// `nodes`, e o que ele não entendeu no arquivo.
    engine: glove_layout::Layout,
    build_problems: Vec<glove_layout::build::BuildProblem>,
    /// Os avisos das regras do último quadro (ciclos, componentes sem âncora).
    layout_problems: Vec<glove_layout::Problem>,
    /// O tamanho que o motor deu ao nó sendo desenhado (o componente o usa em vez do dele), e o
    /// do próximo nó a desenhar.
    force: Option<(f32, f32)>,
    pending: Option<(f32, f32)>,
    /// O tamanho que cada filho de um `<restricoes>` usou no quadro anterior (a medida dos
    /// componentes que o motor não sabe medir sozinho).
    drawn: HashMap<usize, (f32, f32)>,
    /// O recuo de baixo da tela (o `altura="preencher"` vai até ele).
    bottom_pad: f32,
    /// A altura da área da tela (o desenhador, numa prévia menor que a janela) e onde ela começa.
    fill_h: Option<f32>,
    top_y: f32,
    /// The `<variant>` nodes (not among the children of the screen: they are not drawn) and
    /// the attributes of every node as the file has them (a variant changes a copy).
    variants: Vec<usize>,
    base: Vec<Vec<(String, String)>>,
    /// The variants that hold now (their indices in `variants`).
    active: Vec<usize>,
}

/// A janela como a `<tela>` a pede.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSpec {
    /// `largura` e `altura`.
    pub size: Option<(f32, f32)>,
    /// `min-largura` e `min-altura`.
    pub min: Option<(f32, f32)>,
    /// `redimensionavel` (sim, sem o atributo).
    pub resizable: bool,
}

/// Os nós da tela como o motor de disposição os lê.
struct Src<'a>(&'a [Node]);

impl glove_layout::build::Source for Src<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn tag(&self, i: usize) -> &str {
        &self.0[i].tag
    }
    fn attr(&self, i: usize, k: &str) -> Option<&str> {
        self.0[i].get(k)
    }
    fn children(&self, i: usize) -> &[usize] {
        &self.0[i].children
    }
}

/// A medida dos componentes para o motor, com as mesmas contas dos widgets do glove-ui.
struct FormMeasure<'a> {
    nodes: &'a [Node],
    fonts: &'a glove_paint::Fonts,
    drawn: &'a HashMap<usize, (f32, f32)>,
}

impl glove_layout::Measure for FormMeasure<'_> {
    fn measure(&mut self, i: usize, max_w: f32) -> (f32, f32) {
        let n = &self.nodes[i];
        let text = n.get("text").unwrap_or("");
        let fixed_w = n.num("width");
        let label = |px: f32, bold: bool| (self.fonts.measure(text, px, bold).ceil(), (px * 1.35).ceil());
        let drawn_h = |d: f32| self.drawn.get(&i).map_or(d, |s| s.1);
        match n.tag.as_str() {
            "label" => label(n.num("size").unwrap_or(13.0), n.yes("bold", false)),
            "title" => label(13.0, true),
            "small" => label(11.0, false),
            "paragraph" => {
                let max = if max_w.is_finite() && max_w > 0.0 { max_w } else { f32::INFINITY };
                let (mut lines, mut widest, mut line) = (0usize, 0.0f32, String::new());
                for word in text.split_whitespace() {
                    let test = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                    if self.fonts.measure(&test, 12.0, false) > max && !line.is_empty() {
                        widest = widest.max(self.fonts.measure(&line, 12.0, false));
                        lines += 1;
                        line = word.to_string();
                    } else {
                        line = test;
                    }
                }
                if !line.is_empty() {
                    widest = widest.max(self.fonts.measure(&line, 12.0, false));
                    lines += 1;
                }
                (widest.ceil(), lines as f32 * 17.0)
            }
            "button" => ((self.fonts.measure(text, 13.0, false) + 32.0).max(70.0).ceil(), 22.0),
            "field" | "password" | "search" | "dropdown" | "progress" | "slider" => (fixed_w.unwrap_or(match n.tag.as_str() {
                "field" | "password" | "progress" => 200.0,
                _ => 160.0,
            }), drawn_h(22.0)),
            "textarea" | "list" => (fixed_w.unwrap_or(max_w.min(400.0)), n.num("height").unwrap_or(if n.tag == "textarea" { 120.0 } else { 160.0 })),
            "separator" => (max_w.min(10000.0), 2.0),
            "spacer" => {
                let t = n.num("size").unwrap_or(8.0);
                (t, t)
            }
            _ => self.drawn.get(&i).copied().unwrap_or((fixed_w.unwrap_or(max_w.min(200.0)), 22.0)),
        }
    }

    fn baseline(&mut self, i: usize, h: f32) -> f32 {
        let n = &self.nodes[i];
        match n.tag.as_str() {
            "label" => n.num("size").unwrap_or(13.0),
            "title" => 13.0,
            "small" => 11.0,
            "paragraph" => 12.0,
            // Os controles de 22: o texto deles fica em 15.
            _ => h / 2.0 + 4.0,
        }
    }
}

impl Form {
    /// Lê uma tela do texto de um `.gform`.
    pub fn parse(src: &str) -> Result<Form, FormError> {
        let doc = roxmltree::Document::parse(src).map_err(|e| {
            let p = e.pos();
            FormError { line: p.row, col: p.col, msg: e.to_string() }
        })?;
        let mut form = Form {
            nodes: Vec::new(),
            ids: HashMap::new(),
            state: HashMap::new(),
            sizes: HashMap::new(),
            scroll: HashMap::new(),
            events: Vec::new(),
            design: false,
            rects: Vec::new(),
            engine: glove_layout::Layout::default(),
            build_problems: Vec::new(),
            layout_problems: Vec::new(),
            force: None,
            pending: None,
            drawn: HashMap::new(),
            bottom_pad: 20.0,
            fill_h: None,
            top_y: 0.0,
            variants: Vec::new(),
            base: Vec::new(),
            active: Vec::new(),
        };
        let root = doc.root_element();
        if glove_layout::vocab::tag(root.tag_name().name()) != "screen" {
            let p = doc.text_pos_at(root.range().start);
            return Err(FormError { line: p.row, col: p.col, msg: format!("a raiz é <tela>, não <{}>", root.tag_name().name()) });
        }
        form.read(&doc, root, None, src)?;
        form.base = form.nodes.iter().map(|n| n.attrs.clone()).collect();
        // The ids a <set> points to must exist.
        for &v in &form.variants {
            for &c in &form.nodes[v].children {
                let n = &form.nodes[c];
                if let Some(id) = n.get("id") {
                    if !form.ids.contains_key(id) {
                        return Err(FormError { line: n.line, col: n.col, msg: format!("<set> changes \"{id}\", which is not in the screen") });
                    }
                }
            }
        }
        form.rebuild();
        Ok(form)
    }

    /// Lê uma tela de um arquivo `.gform`.
    pub fn load(path: impl AsRef<Path>) -> Result<Form, FormError> {
        let src = std::fs::read_to_string(path.as_ref()).map_err(|e| FormError { line: 0, col: 0, msg: format!("{}: {e}", path.as_ref().display()) })?;
        Form::parse(&src)
    }

    fn read(&mut self, doc: &roxmltree::Document, n: roxmltree::Node, parent: Option<usize>, src: &str) -> Result<usize, FormError> {
        // The names are kept in English (the Portuguese ones of the first screens are aliases).
        let tag = glove_layout::vocab::tag(n.tag_name().name()).to_string();
        let start = n.range().start;
        let p = doc.text_pos_at(start);
        let err = |msg: String| FormError { line: p.row, col: p.col, msg };
        let Some((_, own)) = TAGS.iter().find(|(t, _)| *t == tag) else {
            return Err(err(format!("tag desconhecida: <{tag}>")));
        };
        let mut attrs = Vec::new();
        let mut values = Vec::new();
        // O fim da tag de abertura: depois do último atributo (ou do nome), o `>`.
        let mut after = start + 1 + n.tag_name().name().len();
        for a in n.attributes() {
            // The old `margem` of <tela> and <painel> was their padding.
            let k = if matches!(a.name(), "margem" | "margem-h" | "margem-v") && matches!(tag.as_str(), "screen" | "panel") { std::borrow::Cow::Owned(a.name().replacen("margem", "padding", 1)) } else { glove_layout::vocab::attr(a.name()) };
            let k = k.as_ref();
            // A <set> takes the attributes of any component.
            let any = tag == "set" && TAGS.iter().any(|(_, a)| a.contains(&k));
            if !COMMON.contains(&k) && !own.contains(&k) && !LAYOUT.contains(&k) && !any {
                return Err(err(format!("<{tag}> não tem o atributo \"{k}\"")));
            }
            attrs.push((k.to_string(), glove_layout::vocab::value(k, a.value()).into_owned()));
            values.push(a.range_value());
            after = a.range().end;
        }
        let end = n.range().end;
        let gt = src[after..end].find('>').map_or(end, |k| after + k);
        let self_closing = gt > 0 && src.as_bytes()[gt - 1] == b'/';
        let attr_at = if self_closing { gt - 1 } else { gt };
        let attr_at = src[..attr_at].trim_end().len();
        let inner_end = if self_closing { attr_at } else { src[..end].rfind("</").unwrap_or(end) };
        let idx = self.nodes.len();
        self.nodes.push(Node { tag: tag.clone(), attrs, children: Vec::new(), line: p.row, col: p.col, start, end, values, attr_at, inner_end, parent });
        if let Some(id) = self.nodes[idx].get("id").map(str::to_string).filter(|_| tag != "set") {
            if self.ids.insert(id.clone(), idx).is_some() {
                return Err(err(format!("o id \"{id}\" aparece duas vezes")));
            }
        }
        let container = CONTAINERS.contains(&tag.as_str());
        let mut kids = Vec::new();
        for c in n.children() {
            if c.is_element() {
                if !container {
                    return Err(err(format!("<{tag}> não leva componentes dentro")));
                }
                if tag == "tabs" && glove_layout::vocab::tag(c.tag_name().name()) != "tab" {
                    let q = doc.text_pos_at(c.range().start);
                    return Err(FormError { line: q.row, col: q.col, msg: "dentro de <abas> só vai <aba>".into() });
                }
                let ctag = glove_layout::vocab::tag(c.tag_name().name());
                let q = doc.text_pos_at(c.range().start);
                if ctag == "variant" && tag != "screen" {
                    return Err(FormError { line: q.row, col: q.col, msg: "<variant> goes right inside <screen>".into() });
                }
                if (tag == "variant") != (ctag == "set") {
                    return Err(FormError { line: q.row, col: q.col, msg: "<set> goes inside <variant>, and only <set> goes there".into() });
                }
                let k = self.read(doc, c, Some(idx), src)?;
                if ctag == "variant" {
                    self.variants.push(k);
                } else {
                    kids.push(k);
                }
            } else if c.is_text() && c.text().is_some_and(|t| !t.trim().is_empty()) {
                return Err(err(format!("texto solto dentro de <{tag}>: use o atributo texto")));
            }
        }
        self.nodes[idx].children = kids;
        self.init_state(idx);
        Ok(idx)
    }

    fn init_state(&mut self, i: usize) {
        let n = &self.nodes[i];
        let s = match n.tag.as_str() {
            "field" | "password" | "search" => State::Text(n.get("value").unwrap_or("").to_string()),
            "textarea" => State::Buf(TextBuffer::new(n.get("value").unwrap_or(""))),
            "checkbox" => State::Bool(n.yes("checked", false)),
            "slider" => State::Num(n.num("value").unwrap_or(n.num("min").unwrap_or(0.0))),
            "radio" | "dropdown" => State::Index(n.num("selected").map_or(0, |v| v as usize)),
            "tabs" => State::Index(n.num("selected").map_or(0, |v| v as usize)),
            "list" => State::Pick(n.num("selected").map(|v| v as usize)),
            _ => return,
        };
        self.state.insert(i, s);
    }

    /// O título da tela (`<tela titulo="…">`), para a janela.
    pub fn title(&self) -> &str {
        self.nodes.first().and_then(|n| n.get("title")).unwrap_or("")
    }

    /// Os nós, na ordem do arquivo (o primeiro é a `<tela>`).
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// O nó de um id.
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.ids.get(id).map(|&i| &self.nodes[i])
    }

    // ---- A API por id -------------------------------------------------------------

    /// O componente foi clicado neste quadro (um botão).
    pub fn clicked(&self, id: &str) -> bool {
        self.ids.get(id).is_some_and(|i| self.events.contains(&(*i, EventKind::Clicked)))
    }

    /// O valor do componente mudou neste quadro (pelo usuário).
    pub fn changed(&self, id: &str) -> bool {
        self.ids.get(id).is_some_and(|i| self.events.contains(&(*i, EventKind::Changed)))
    }

    /// Os eventos deste quadro: o id e o que aconteceu (para um backend).
    pub fn events(&self) -> impl Iterator<Item = (&str, EventKind)> {
        self.events.iter().filter_map(|(i, k)| self.nodes[*i].get("id").map(|id| (id, *k)))
    }

    /// O texto de um campo (ou de um rótulo, de um botão).
    pub fn text(&self, id: &str) -> &str {
        let Some(&i) = self.ids.get(id) else { return "" };
        match self.state.get(&i) {
            Some(State::Text(t)) => t,
            Some(State::Buf(b)) => b.text(),
            _ => self.nodes[i].get("text").unwrap_or(""),
        }
    }

    /// A caixa está marcada.
    pub fn checked(&self, id: &str) -> bool {
        self.ids.get(id).is_some_and(|i| matches!(self.state.get(i), Some(State::Bool(true))))
    }

    /// O valor de um deslizante.
    pub fn value(&self, id: &str) -> f32 {
        match self.ids.get(id).and_then(|i| self.state.get(i)) {
            Some(State::Num(v)) => *v,
            _ => 0.0,
        }
    }

    /// A escolha de uma lista, de um menu, das opções ou das abas.
    pub fn selected(&self, id: &str) -> Option<usize> {
        match self.ids.get(id).and_then(|i| self.state.get(i)) {
            Some(State::Index(v)) => Some(*v),
            Some(State::Pick(v)) => *v,
            _ => None,
        }
    }

    /// Muda uma propriedade de um componente (`texto`, `itens`, `visivel`, `ativo`, `valor`,
    /// `marcado`, `selecionado`…). `false`: o id não existe.
    pub fn set(&mut self, id: &str, prop: &str, value: &str) -> bool {
        let Some(&i) = self.ids.get(id) else { return false };
        let prop = glove_layout::vocab::attr(prop);
        let prop = prop.as_ref();
        let value = glove_layout::vocab::value(prop, value);
        let value = value.as_ref();
        match (prop, self.state.get_mut(&i)) {
            ("value", Some(State::Text(t))) => *t = value.to_string(),
            ("value", Some(State::Buf(b))) => *b = TextBuffer::new(value),
            ("value", Some(State::Num(v))) => *v = value.trim().parse().unwrap_or(*v),
            ("checked", Some(State::Bool(b))) => *b = matches!(value, "yes" | "true" | "1" | "sim"),
            ("selected", Some(State::Index(v))) => *v = value.trim().parse().unwrap_or(*v),
            ("selected", Some(State::Pick(v))) => *v = value.trim().parse().ok(),
            _ => {
                for attrs in [&mut self.nodes[i].attrs, &mut self.base[i]] {
                    match attrs.iter_mut().find(|(k, _)| k == prop) {
                        Some(a) => a.1 = value.to_string(),
                        None => attrs.push((prop.to_string(), value.to_string())),
                    }
                }
                self.rebuild();
            }
        }
        true
    }

    /// The variants that hold for a screen of `w` × `h`, in the order of the file.
    pub fn variants_for(&self, w: f32, h: f32) -> Vec<usize> {
        let fits = |v: usize| {
            let n = &self.nodes[v];
            n.num("min-width").is_none_or(|m| w >= m) && n.num("max-width").is_none_or(|m| w <= m) && n.num("min-height").is_none_or(|m| h >= m) && n.num("max-height").is_none_or(|m| h <= m)
        };
        (0..self.variants.len()).filter(|&k| fits(self.variants[k])).collect()
    }

    /// The `<variant>` nodes (indices in `nodes`), and the ones that hold in the last frame.
    pub fn variants(&self) -> (&[usize], Vec<usize>) {
        (&self.variants, self.active.iter().map(|&k| self.variants[k]).collect())
    }

    /// Gives the nodes the attributes of the variants that hold for this size.
    fn apply_variants(&mut self, w: f32, h: f32) {
        if self.variants.is_empty() {
            return;
        }
        let now = self.variants_for(w, h);
        if now == self.active {
            return;
        }
        for (n, b) in self.nodes.iter_mut().zip(&self.base) {
            n.attrs.clone_from(b);
        }
        for &k in &now {
            for c in self.nodes[self.variants[k]].children.clone() {
                let set = self.base[c].clone();
                let Some(&t) = set.iter().find(|(a, _)| a == "id").and_then(|(_, id)| self.ids.get(id)) else { continue };
                for (a, v) in set.into_iter().filter(|(a, _)| a != "id") {
                    let attrs = &mut self.nodes[t].attrs;
                    match attrs.iter_mut().find(|(k, _)| *k == a) {
                        Some(x) => x.1 = v,
                        None => attrs.push((a, v)),
                    }
                }
            }
        }
        self.active = now;
        self.rebuild();
    }

    /// Monta de novo a árvore do motor (o arquivo mudou, ou um atributo pelo código).
    fn rebuild(&mut self) {
        let b = glove_layout::build::build(&Src(&self.nodes), 0);
        self.engine = b.layout;
        self.build_problems = b.problems;
    }

    /// O que o motor de disposição não entendeu no arquivo (um id que não existe numa âncora,
    /// um valor errado), para o desenhador mostrar.
    pub fn build_problems(&self) -> &[glove_layout::build::BuildProblem] {
        &self.build_problems
    }

    /// Os avisos das regras no último quadro (um ciclo, um componente sem âncora).
    pub fn layout_problems(&self) -> &[glove_layout::Problem] {
        &self.layout_problems
    }

    /// A altura da área em que a tela é desenhada (sem ela, a da janela): o `altura="preencher"`
    /// vai até o fim dela. O desenhador dá a altura da prévia.
    pub fn set_fill_height(&mut self, h: Option<f32>) {
        self.fill_h = h;
    }

    /// A janela que a `<tela>` pede: o tamanho, os mínimos e se pode mudar de tamanho.
    pub fn window(&self) -> WindowSpec {
        let Some(n) = self.nodes.first() else { return WindowSpec { size: None, min: None, resizable: true } };
        let pair = |a: &str, b: &str| n.num(a).zip(n.num(b));
        WindowSpec { size: pair("width", "height"), min: pair("min-width", "min-height"), resizable: n.yes("resizable", true) }
    }

    /// Da direita para a esquerda (a prévia de um idioma assim): o começo e o fim trocam de lado.
    pub fn set_rtl(&mut self, on: bool) {
        self.engine.rtl = on;
    }

    /// Muda o texto de um componente (o valor de um campo; o texto de um rótulo ou botão).
    pub fn set_text(&mut self, id: &str, text: &str) -> bool {
        let field = self.ids.get(id).is_some_and(|i| matches!(self.state.get(i), Some(State::Text(_) | State::Buf(_))));
        self.set(id, if field { "value" } else { "text" }, text)
    }

    // ---- O desenho -------------------------------------------------------------------

    /// Desenha a tela no lugar do layout em que o `ui` está. Os eventos do quadro anterior
    /// são esquecidos.
    /// Liga o modo do desenhador: cada quadro guarda a área de cada nó desenhado.
    pub fn set_design(&mut self, on: bool) {
        self.design = on;
    }

    /// No modo do desenhador, a área de cada nó desenhado no último quadro (índice em `nodes`),
    /// dos de fora para os de dentro. A tela (índice 0) vem primeiro.
    pub fn rects(&self) -> &[(usize, Rect)] {
        &self.rects
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.events.clear();
        self.rects.clear();
        if self.nodes.is_empty() {
            return;
        }
        let h = self.fill_h.unwrap_or(f32::MAX);
        self.apply_variants(ui.available_width(), h);
        let pad = self.nodes[0].num("padding").unwrap_or(20.0);
        self.bottom_pad = pad;
        self.layout_problems.clear();
        let (x, y) = ui.cursor();
        self.top_y = y;
        let w = ui.available_width();
        let spacing = self.nodes[0].num("spacing");
        let r = Rect::new(x + pad, y + pad, (w - 2.0 * pad).max(0.0), 0.0);
        let (_, h) = ui.area_size(r, |ui| {
            if let Some(s) = spacing {
                ui.spacing(s);
            }
            for c in self.nodes[0].children.clone() {
                self.draw(ui, c);
            }
        });
        if self.design {
            self.rects.insert(0, (0, Rect::new(x, y, w, h + 2.0 * pad)));
        }
        let _ = ui.alloc(w, h + 2.0 * pad);
        // Houve um evento: o app quase sempre muda a tela em resposta (depois do `show`),
        // e isso aparece já no próximo passe, sem esperar outro movimento do mouse.
        if !self.events.is_empty() {
            ui.redraw = true;
        }
    }

    fn width(&self, ui: &Ui, n: &Node, default: f32) -> f32 {
        if let Some((w, _)) = self.force {
            return w;
        }
        match n.get("width").map(str::trim) {
            Some("*" | "fill") => ui.available_width(),
            Some(v) if v.ends_with('%') => v[..v.len() - 1].trim().parse::<f32>().map_or(default, |p| ui.available_width() * p / 100.0),
            Some(v) => v.parse().unwrap_or(default),
            None => default,
        }
    }

    /// A altura dada pelo motor, ou a do atributo `altura`.
    fn height(&self, n: &Node, default: f32) -> f32 {
        match self.force {
            Some((_, h)) => h,
            None => n.num("height").unwrap_or(default),
        }
    }

    /// Onde termina o espaço do `altura="preencher"`: o fim da área da tela, sem o recuo dela.
    fn fill_bottom(&self, ui: &Ui) -> f32 {
        let end = match self.fill_h {
            Some(h) => self.top_y + h,
            None => ui.c.h,
        };
        (end - self.bottom_pad).max(self.top_y)
    }

    /// Um `<restricoes>` ou umas `<camadas>`: o motor põe cada filho, e cada um é desenhado no
    /// retângulo dele.
    fn engine_draw(&mut self, ui: &mut Ui, i: usize) {
        let (x, y) = ui.cursor();
        let n = &self.nodes[i];
        let avail = ui.available_width();
        let (fw, fh) = (self.force.map(|f| f.0), self.force.map(|f| f.1));
        let w = fw.unwrap_or_else(|| match n.get("width").map(str::trim) {
            Some("wrap") => f32::NAN,
            _ => self.width(ui, n, avail),
        });
        let mut m = FormMeasure { nodes: &self.nodes, fonts: ui.fonts, drawn: &self.drawn };
        let w = if w.is_nan() { self.engine.measure(i, avail, &mut m).0.min(avail) } else { w };
        let h = match fh {
            Some(h) => h,
            None => match n.get("height").map(str::trim) {
                Some("fill" | "*") => (self.fill_bottom(ui) - y).max(0.0),
                Some(v) if v.parse::<f32>().is_ok() => v.parse().unwrap_or(0.0),
                Some(v) if v.ends_with('%') => v[..v.len() - 1].trim().parse::<f32>().map_or(0.0, |p| (self.fill_bottom(ui) - y).max(0.0) * p / 100.0),
                _ => self.engine.measure(i, w, &mut m).1,
            },
        };
        let sol = self.engine.solve_from(i, glove_layout::Rect::new(x, y, w, h), &mut m);
        self.layout_problems.extend(sol.problems);
        let kids = self.nodes[i].children.clone();
        // The components of a hidden <group> are hidden too.
        let hidden: Vec<String> = kids
            .iter()
            .filter(|&&c| self.nodes[c].tag == "group" && Self::hidden(&self.nodes[c]))
            .flat_map(|&c| self.nodes[c].get("ids").unwrap_or("").split([',', ' ']).filter(|s| !s.is_empty()).map(str::to_string).collect::<Vec<_>>())
            .collect();
        for c in kids {
            let q = sol.rects[c];
            if Self::hidden(&self.nodes[c]) || self.nodes[c].get("id").is_some_and(|id| hidden.iter().any(|h| h == id)) {
                continue;
            }
            if matches!(self.nodes[c].tag.as_str(), "guide" | "barrier" | "group" | "flow") {
                if self.design {
                    self.rects.push((c, Rect::new(q.x, q.y, q.w, q.h)));
                }
                continue;
            }
            let r = Rect::new(q.x, q.y, q.w, q.h);
            self.pending = Some((r.w, r.h));
            let used = ui.area_size(r, |ui| self.draw(ui, c));
            // A altura que o componente usou de verdade: a medida do próximo quadro.
            if self.drawn.get(&c) != Some(&used) {
                self.drawn.insert(c, used);
                if (used.1 - r.h).abs() > 0.5 && matches!(self.nodes[c].get("height"), None | Some("wrap")) {
                    ui.redraw = true;
                }
            }
        }
        ui.alloc(w, h);
    }

    /// `visible="no"`, `invisible` or `gone`.
    fn hidden(n: &Node) -> bool {
        !n.yes("visible", true) || matches!(n.get("visible"), Some("gone" | "invisible"))
    }

    fn draw(&mut self, ui: &mut Ui, i: usize) {
        let force = self.pending.take();
        let n = &self.nodes[i];
        if !n.yes("visible", true) || matches!(n.get("visible"), Some("gone" | "invisible")) {
            return;
        }
        let saved = std::mem::replace(&mut self.force, force);
        let active = n.yes("enabled", true);
        if !active {
            ui.set_active(false);
        }
        let tip = n.get("tooltip").map(str::to_string);
        let before = ui.cursor();
        let slot = self.rects.len();
        if self.design {
            ui.begin_bounds();
        }
        let event = self.draw_inner(ui, i);
        if self.design {
            // A área no lugar do nó, antes das dos filhos (que entraram durante o desenho).
            let r = ui.end_bounds().unwrap_or(Rect::new(before.0, before.1, 0.0, 0.0));
            self.rects.insert(slot, (i, r));
        }
        if let Some(k) = event {
            self.events.push((i, k));
        }
        if let Some(t) = tip {
            let after = ui.cursor();
            // A área do componente: do cursor de antes ao de depois (um deles avança).
            let r = Rect::new(before.0, before.1, (after.0 - before.0).max(ui.available_width().min(200.0)), (after.1 - before.1).max(22.0));
            ui.tooltip(r, &t);
        }
        if !active {
            ui.set_active(true);
        }
        self.force = saved;
    }

    fn children(&mut self, ui: &mut Ui, i: usize) {
        if let Some(s) = self.nodes[i].num("spacing") {
            ui.spacing(s);
        }
        // No desenhador, um contêiner vazio ocupa um lugar à vista, para receber componentes.
        if self.design && self.nodes[i].children.is_empty() {
            let r = ui.alloc(140.0, 30.0);
            let c = ui.theme.text_dim;
            ui.c.stroke(glove_paint::draw::rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, 4.0), &glove_paint::draw::solid(c), 1.0);
            let t = format!("<{}> vazio", self.nodes[i].tag);
            let tw = ui.fonts.measure(&t, 11.0, false);
            ui.fonts.draw(ui.c, &t, r.x + (r.w - tw) / 2.0, r.y + 19.0, 11.0, false, c);
            return;
        }
        for c in self.nodes[i].children.clone() {
            self.draw(ui, c);
        }
    }

    fn draw_inner(&mut self, ui: &mut Ui, i: usize) -> Option<EventKind> {
        let n = &self.nodes[i];
        let text = n.get("text").unwrap_or("").to_string();
        match n.tag.as_str() {
            "constraints" | "stack" => self.engine_draw(ui, i),
            "column" => {
                let w = self.width(ui, n, ui.available_width());
                ui.column(w, |ui| self.children(ui, i));
            }
            "row" => ui.horizontal(|ui| self.children(ui, i)),
            "grid" => {
                let cols = n.num("columns").map_or(2, |v| (v as usize).max(1));
                let first = n.num("label-width");
                let kids = n.children.clone();
                let total = ui.available_width();
                let gap = 8.0;
                let rest = match first {
                    Some(f) if cols > 1 => ((total - f - gap * (cols - 1) as f32) / (cols - 1) as f32).max(0.0),
                    _ => ((total - gap * (cols - 1) as f32) / cols as f32).max(0.0),
                };
                let spacing = n.num("spacing");
                for row in kids.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing(gap);
                        for (k, &c) in row.iter().enumerate() {
                            let w = if k == 0 { first.unwrap_or(rest) } else { rest };
                            ui.column(w, |ui| {
                                if let Some(s) = spacing {
                                    ui.spacing(s);
                                }
                                // A primeira coluna com largura própria: os rótulos alinham à direita.
                                if k == 0 && first.is_some() && self.nodes[c].tag == "label" {
                                    let t = self.nodes[c].get("text").unwrap_or("").to_string();
                                    ui.label_right(&t, w);
                                } else {
                                    self.draw(ui, c);
                                }
                            });
                        }
                    });
                }
            }
            "panel" => {
                let title = n.get("title").map(str::to_string);
                let pad = n.num("padding").unwrap_or(12.0);
                let top0 = ui.cursor().1;
                if let Some(t) = &title {
                    ui.heading(t);
                }
                let (x, y) = ui.cursor();
                let w = self.width(ui, n, ui.available_width());
                let (_, last_h) = self.sizes.get(&i).copied().unwrap_or((0.0, 0.0));
                // The height the rules gave it (in a <constraints>, `match` or fixed), less the
                // title: the box fills it.
                let given = self.force.map(|f| f.1 - (y - top0)).filter(|h| *h > 2.0 * pad);
                let box_h = given.unwrap_or(last_h + 2.0 * pad).max(last_h + 2.0 * pad);
                ui.group_box(Rect::new(x, y, w, box_h));
                let (cw, ch) = ui.area_size(Rect::new(x + pad, y + pad, w - 2.0 * pad, 0.0), |ui| self.children(ui, i));
                if (ch - last_h).abs() > 0.5 {
                    ui.redraw = true;
                }
                self.sizes.insert(i, (cw, ch));
                ui.alloc(w, box_h);
            }
            "scroll" => {
                let (x, y) = ui.cursor();
                let w = self.width(ui, n, ui.available_width());
                let h = n.num("height").unwrap_or(200.0);
                let area = Rect::new(x, y, w, h);
                let content = self.sizes.get(&i).map_or(h, |s| s.1);
                let mut off = self.scroll.get(&i).copied().unwrap_or(0.0);
                let mut used = 0.0;
                ui.scroll_view(area, &mut off, content, |ui| {
                    let (x0, y0) = ui.cursor();
                    let (_, ch) = ui.area_size(Rect::new(x0, y0, w - crate::SCROLLBAR_W, 0.0), |ui| self.children(ui, i));
                    used = ch;
                });
                if (used - content).abs() > 0.5 {
                    ui.redraw = true;
                }
                self.sizes.insert(i, (w, used));
                self.scroll.insert(i, off);
                ui.alloc(w, h);
            }
            "tabs" => {
                let labels: Vec<String> = n.children.iter().map(|&c| self.nodes[c].get("title").unwrap_or("").to_string()).collect();
                let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                let mut sel = match self.state.get(&i) {
                    Some(State::Index(v)) => *v,
                    _ => 0,
                };
                let changed = ui.tabs(&mut sel, &refs);
                let sel = sel.min(n.children.len().saturating_sub(1));
                self.state.insert(i, State::Index(sel));
                if let Some(&c) = self.nodes[i].children.get(sel) {
                    ui.space(8.0);
                    self.children(ui, c);
                }
                return changed.then_some(EventKind::Changed);
            }
            "tab" => self.children(ui, i),
            "label" => {
                let color = n.get("color").and_then(|c| color_of(ui, c));
                let px = n.num("size");
                let bold = n.yes("bold", false);
                if color.is_none() && px.is_none() && !bold {
                    ui.label(&text);
                } else {
                    let c = color.unwrap_or(ui.theme.text);
                    ui.label_ex(&text, px.unwrap_or(13.0), bold, c);
                }
            }
            "title" => match n.get("color").and_then(|c| color_of(ui, c)) {
                Some(c) => ui.label_ex(&text, 13.0, true, c),
                None => ui.heading(&text),
            },
            "small" => match n.get("color").and_then(|c| color_of(ui, c)) {
                Some(c) => ui.label_ex(&text, 11.0, false, c),
                None => ui.small(&text),
            },
            "paragraph" => ui.paragraph(&text),
            "button" => {
                let default = n.yes("default", false);
                let clicked = match self.force {
                    Some((w, _)) => ui.button_w(&text, default, w),
                    None if default => ui.default_button(&text),
                    None => ui.button(&text),
                };
                return clicked.then_some(EventKind::Clicked);
            }
            "field" | "password" | "search" => {
                let tag = n.tag.clone();
                let w = self.width(ui, n, 200.0);
                let empty = n.get("placeholder").unwrap_or("").to_string();
                let Some(State::Text(v)) = self.state.get_mut(&i) else { return None };
                let changed = match tag.as_str() {
                    "field" => ui.text_field(v, w),
                    "search" => ui.search_field(v, &empty, w),
                    _ => {
                        let r = ui.alloc(w, 22.0);
                        ui.password_field_in(r, v, false)
                    }
                };
                return changed.then_some(EventKind::Changed);
            }
            "textarea" => {
                let w = self.width(ui, n, ui.available_width());
                let h = self.height(n, 120.0);
                let r = ui.alloc(w, h);
                let Some(State::Buf(b)) = self.state.get_mut(&i) else { return None };
                return ui.text_area(b, r).then_some(EventKind::Changed);
            }
            "checkbox" => {
                let Some(State::Bool(v)) = self.state.get_mut(&i) else { return None };
                return ui.checkbox(v, &text).then_some(EventKind::Changed);
            }
            "radio" | "dropdown" => {
                let items: Vec<String> = n.get("items").unwrap_or("").split('|').map(str::to_string).collect();
                let popup = n.tag == "dropdown";
                let w = self.width(ui, n, 160.0);
                let Some(State::Index(v)) = self.state.get_mut(&i) else { return None };
                let changed = if popup {
                    ui.popup(v, &items, w)
                } else {
                    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
                    ui.radio_group(v, &refs)
                };
                return changed.then_some(EventKind::Changed);
            }
            "slider" => {
                let (min, max) = (n.num("min").unwrap_or(0.0), n.num("max").unwrap_or(1.0));
                let w = self.width(ui, n, 160.0);
                let Some(State::Num(v)) = self.state.get_mut(&i) else { return None };
                return ui.slider(v, min, max, w).then_some(EventKind::Changed);
            }
            "list" => {
                let items: Vec<String> = n.get("items").unwrap_or("").split('|').filter(|s| !s.is_empty()).map(str::to_string).collect();
                let w = self.width(ui, n, ui.available_width());
                let h = self.height(n, 160.0);
                let Some(State::Pick(v)) = self.state.get_mut(&i) else { return None };
                return ui.list(v, &items, w, h).then_some(EventKind::Changed);
            }
            "progress" => {
                let v = n.num("value");
                let w = self.width(ui, n, 200.0);
                ui.progress(v, w);
            }
            "separator" => ui.separator(),
            "spacer" => ui.space(n.num("size").unwrap_or(8.0)),
            _ => {}
        }
        None
    }
}

/// Uma cor do `.gform`: uma variável do tema (`tema.acento`, `tema.texto`, `tema.texto-apagado`)
/// ou `#rrggbb`.
fn color_of(ui: &Ui, s: &str) -> Option<Color> {
    let t = &ui.theme;
    match s.trim() {
        "theme.accent" => Some(t.accent),
        "theme.text" => Some(t.text),
        "theme.text-dim" => Some(t.text_dim),
        "theme.separator" => Some(t.separator),
        h => {
            let h = h.strip_prefix('#')?;
            if h.len() != 6 {
                return None;
            }
            let v = u32::from_str_radix(h, 16).ok()?;
            Some(Color::from_rgba8((v >> 16) as u8, (v >> 8) as u8, v as u8, 255))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CADASTRO: &str = r#"<tela titulo="Cadastro">
  <!-- os dados -->
  <grade colunas="2" largura-rotulo="90">
    <rotulo texto="Nome:"/> <campo id="nome" valor="Ana"/>
    <rotulo texto="Plano:"/> <menu id="plano" itens="Grátis|Pro" selecionado="1"/>
  </grade>
  <caixa id="avisos" texto="Receber avisos" marcado="yes"/>
  <linha><botao id="salvar" texto="Salvar" padrao="yes"/></linha>
</tela>"#;

    #[test]
    fn le_a_tela_com_ids_e_posicoes() {
        let f = Form::parse(CADASTRO).unwrap();
        assert_eq!(f.title(), "Cadastro");
        assert_eq!(f.text("nome"), "Ana");
        assert_eq!(f.selected("plano"), Some(1));
        assert!(f.checked("avisos"));
        let salvar = f.node("salvar").unwrap();
        assert_eq!((salvar.line, salvar.col), (8, 10));
        assert_eq!(&CADASTRO[salvar.start..salvar.start + 6], "<botao");
    }

    #[test]
    fn sabe_onde_cada_parte_esta_no_texto() {
        // O desenhador edita o texto nesses lugares, sem reescrever o arquivo.
        let src = "<tela titulo=\"T\">\n  <linha>\n    <botao id=\"ok\" texto=\"OK\"/>\n  </linha>\n  <separador />\n</tela>\n";
        let f = Form::parse(src).unwrap();
        let ok = f.node("ok").unwrap();
        assert_eq!(&src[ok.start..ok.end], "<botao id=\"ok\" texto=\"OK\"/>");
        assert_eq!(&src[ok.values[1].clone()], "OK");
        assert_eq!(&src[ok.attr_at..ok.attr_at + 2], "/>");
        let linha = &f.nodes()[ok.parent.unwrap()];
        assert_eq!(linha.tag, "row");
        assert_eq!(&src[linha.inner_end..linha.inner_end + 8], "</linha>");
        let sep = &f.nodes()[2 + 1];
        assert_eq!(sep.tag, "separator");
        assert_eq!(&src[sep.attr_at..sep.end], " />");
        let tela = &f.nodes()[0];
        assert_eq!(&src[tela.attr_at..tela.attr_at + 1], ">");
        assert_eq!(&src[tela.inner_end..tela.end], "</tela>");
    }

    #[test]
    fn os_erros_dizem_onde() {
        let e = Form::parse("<tela>\n  <botao txt=\"x\"/>\n</tela>").err().unwrap();
        assert_eq!((e.line, e.col), (2, 3));
        assert!(e.msg.contains("txt"), "{}", e.msg);
        let e = Form::parse("<tela>\n<janela/></tela>").err().unwrap();
        assert!(e.msg.contains("janela"));
        let e = Form::parse("<tela><campo id=\"a\"/><campo id=\"a\"/></tela>").err().unwrap();
        assert!(e.msg.contains("duas vezes"));
        let e = Form::parse("<coluna/>").err().unwrap();
        assert!(e.msg.contains("raiz"));
        let e = Form::parse("<tela><botao></tela>").err().unwrap();
        assert_eq!(e.line, 1);
    }

    #[test]
    fn muda_pelo_id() {
        let mut f = Form::parse(CADASTRO).unwrap();
        assert!(f.set_text("nome", "Bia"));
        assert_eq!(f.text("nome"), "Bia");
        assert!(f.set("avisos", "checked", "no"));
        assert!(!f.checked("avisos"));
        assert!(f.set_text("salvar", "Gravar"));
        assert_eq!(f.text("salvar"), "Gravar");
        assert!(!f.set("nada", "text", "x"));
    }

    #[test]
    fn le_cem_componentes_rapido() {
        let mut src = String::from("<tela><coluna>");
        for k in 0..100 {
            src.push_str(&format!("<campo id=\"c{k}\" valor=\"{k}\" largura=\"200\" dica=\"campo {k}\"/>\n"));
        }
        src.push_str("</coluna></tela>");
        let t = std::time::Instant::now();
        let n = 20;
        for _ in 0..n {
            Form::parse(&src).unwrap();
        }
        let each = t.elapsed() / n;
        // A meta é menos de 1 ms, no build otimizado (`cargo test --release`); sem otimização e com os
        // outros testes em paralelo, só um limite largo.
        assert!(each.as_micros() < if cfg!(debug_assertions) { 50_000 } else { 1000 }, "{each:?}");
    }

    #[test]
    fn a_variant_changes_the_screen_below_its_width() {
        let src = r#"<screen padding="0">
  <constraints width="fill" height="300">
    <list id="list" items="A|B" top="parent.top" start="parent.start" width="200"/>
    <panel id="detail" top="parent.top" start="list.end" end="parent.end" width="match"/>
  </constraints>
  <variant max-width="599">
    <set id="detail" visible="gone"/>
    <set id="list" end="parent.end" width="match"/>
  </variant>
</screen>"#;
        let mut f = Form::parse(src).unwrap();
        assert_eq!(f.nodes()[0].children.len(), 1, "the variant is not drawn");
        assert!(f.variants_for(800.0, 600.0).is_empty());
        assert_eq!(f.variants_for(400.0, 600.0), vec![0]);
        f.apply_variants(400.0, 600.0);
        assert_eq!(f.node("detail").unwrap().attr("visible"), Some("gone"));
        assert_eq!(f.node("list").unwrap().attr("width"), Some("match"));
        f.apply_variants(800.0, 600.0);
        assert_eq!(f.node("detail").unwrap().attr("visible"), None);
        assert_eq!(f.node("list").unwrap().attr("width"), Some("200"));
        assert!(f.build_problems().is_empty(), "{:?}", f.build_problems());
        // A <set> of an id that does not exist, or out of a <variant>, is an error.
        assert!(Form::parse("<screen><variant><set id=\"x\" visible=\"gone\"/></variant></screen>").is_err());
        assert!(Form::parse("<screen><set id=\"x\"/></screen>").is_err());
    }
}
