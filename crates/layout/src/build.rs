//! A árvore do motor a partir das tags e dos atributos do `.gform`.
//!
//! O índice de cada nó é o mesmo da fonte: quem lê o arquivo (a glove-ui, o desenhador) acha o
//! retângulo de um componente pelo índice dele.
//!
//! As âncoras ficam no atributo do lado: `topo="logo.baixo"` é "o meu topo no baixo do logo".
//! O alvo é `pai` ou o id de um irmão, e o lado depois do ponto pode faltar (vale o mesmo lado do
//! atributo: `topo="logo"` é `logo.topo`).

use crate::*;
use std::collections::HashMap;

/// A árvore como o arquivo a tem.
pub trait Source {
    fn len(&self) -> usize;
    fn tag(&self, i: usize) -> &str;
    fn attr(&self, i: usize, k: &str) -> Option<&str>;
    fn children(&self, i: usize) -> &[usize];
}

/// Um valor do arquivo que o motor não entende.
#[derive(Clone, Debug, PartialEq)]
pub enum BuildProblem {
    /// Um id que não existe entre os irmãos (numa âncora, numa barreira, num grupo, num fluxo).
    UnknownId { node: usize, attr: String, id: String },
    /// Dois nós com o mesmo id.
    DuplicateId { node: usize, id: String },
    BadValue { node: usize, attr: String, value: String },
    /// A âncora aponta para um lado de outro eixo (`topo="x.inicio"`).
    WrongAxis { node: usize, attr: String },
}

pub struct Built {
    pub layout: Layout,
    pub problems: Vec<BuildProblem>,
}

/// O espaço entre os componentes quando o contêiner não diz (`espaco`).
pub const GAP: f32 = 8.0;
/// O recuo da `<tela>` quando ela não diz (`recuo`, ou o `margem` antigo).
pub const SCREEN_PADDING: f32 = 20.0;

const ANCHORS: [(&str, usize); 6] = [("inicio", START), ("esquerda", START), ("topo", TOP), ("fim", END), ("direita", END), ("baixo", BOTTOM)];
const SIDES: [(&str, usize); 6] = [("inicio", START), ("esquerda", START), ("topo", TOP), ("fim", END), ("direita", END), ("baixo", BOTTOM)];

/// Monta a árvore do motor a partir de `root`.
pub fn build(src: &impl Source, root: usize) -> Built {
    let n = src.len();
    let mut b = Builder { src, problems: Vec::new(), parent: vec![usize::MAX; n], ids: HashMap::new() };
    for i in 0..n {
        for &c in src.children(i) {
            if c < n {
                b.parent[c] = i;
            }
        }
        if let Some(id) = src.attr(i, "id") {
            if b.ids.insert(id.to_string(), i).is_some() {
                b.problems.push(BuildProblem::DuplicateId { node: i, id: id.to_string() });
            }
        }
    }
    let nodes = (0..n).map(|i| b.node(i)).collect();
    Built { layout: Layout { nodes, root, rtl: false }, problems: b.problems }
}

struct Builder<'a, S: Source> {
    src: &'a S,
    problems: Vec<BuildProblem>,
    parent: Vec<usize>,
    ids: HashMap<String, usize>,
}

impl<S: Source> Builder<'_, S> {
    fn bad(&mut self, i: usize, k: &str, v: &str) {
        self.problems.push(BuildProblem::BadValue { node: i, attr: k.into(), value: v.into() });
    }

    fn num(&mut self, i: usize, k: &str) -> Option<f32> {
        let v = self.src.attr(i, k)?;
        match v.trim().parse::<f32>() {
            Ok(x) if x.is_finite() => Some(x),
            _ => {
                self.bad(i, k, v);
                None
            }
        }
    }

    /// Um irmão pelo id (no mesmo contêiner).
    fn sibling(&mut self, i: usize, k: &str, id: &str) -> Option<usize> {
        match self.ids.get(id) {
            Some(&j) if self.parent[j] == self.parent[i] && j != i => Some(j),
            _ => {
                self.problems.push(BuildProblem::UnknownId { node: i, attr: k.into(), id: id.into() });
                None
            }
        }
    }

    fn id_list(&mut self, i: usize, k: &str) -> Vec<usize> {
        let Some(v) = self.src.attr(i, k) else { return Vec::new() };
        let v = v.to_string();
        v.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()).filter_map(|id| self.sibling(i, k, id)).collect()
    }

    fn size(&mut self, i: usize, k: &str) -> Option<Size> {
        let v = self.src.attr(i, k)?.trim().to_string();
        Some(match v.as_str() {
            "conteudo" => Size::Wrap,
            "preencher" | "*" => Size::Fill,
            "restricao" => Size::Match,
            _ => {
                if let Some(p) = v.strip_suffix('%') {
                    match p.trim().parse::<f32>() {
                        Ok(p) => Size::Percent(p / 100.0),
                        Err(_) => {
                            self.bad(i, k, &v);
                            return None;
                        }
                    }
                } else {
                    match v.parse::<f32>() {
                        Ok(x) if x >= 0.0 => Size::Fixed(x),
                        _ => {
                            self.bad(i, k, &v);
                            return None;
                        }
                    }
                }
            }
        })
    }

    fn anchor(&mut self, i: usize, k: &str, slot: Option<usize>) -> Option<Anchor> {
        let v = self.src.attr(i, k)?.trim().to_string();
        let (who, side) = match v.split_once('.') {
            Some((w, s)) => (w.trim(), Some(s.trim())),
            None => (v.as_str(), None),
        };
        let side = match side {
            None => match slot {
                Some(s) => side_of(s),
                None => Side::Baseline,
            },
            Some("base") => Side::Baseline,
            Some(s) => match SIDES.iter().find(|(n, _)| *n == s) {
                Some(&(_, idx)) => side_of(idx),
                None => {
                    self.bad(i, k, &v);
                    return None;
                }
            },
        };
        let axis = slot.map(|s| s % 2).unwrap_or(1);
        if side.axis() != axis {
            self.problems.push(BuildProblem::WrongAxis { node: i, attr: k.into() });
            return None;
        }
        if side == Side::Baseline && slot.is_some() {
            self.problems.push(BuildProblem::WrongAxis { node: i, attr: k.into() });
            return None;
        }
        let target = if who == "pai" { Target::Parent } else { Target::Node(self.sibling(i, k, who)?) };
        Some(Anchor { target, side })
    }

    fn sides(&mut self, i: usize, base: &str, out: &mut [f32; 4]) {
        if let Some(v) = self.num(i, base) {
            *out = [v; 4];
        }
        if let Some(v) = self.num(i, &format!("{base}-h")) {
            out[START] = v;
            out[END] = v;
        }
        if let Some(v) = self.num(i, &format!("{base}-v")) {
            out[TOP] = v;
            out[BOTTOM] = v;
        }
        for (name, slot) in SIDES {
            if let Some(v) = self.num(i, &format!("{base}-{name}")) {
                out[slot] = v;
            }
        }
    }

    fn aligns(&mut self, i: usize, k: &str) -> [Option<Align>; 2] {
        let Some(v) = self.src.attr(i, k) else { return [None; 2] };
        let v = v.to_string();
        let mut out = [None; 2];
        for t in v.split(['|', ' ', ',']).map(str::trim).filter(|s| !s.is_empty()) {
            match t {
                "inicio" | "esquerda" => out[0] = Some(Align::Start),
                "fim" | "direita" => out[0] = Some(Align::End),
                "topo" => out[1] = Some(Align::Start),
                "baixo" => out[1] = Some(Align::End),
                "centro" => out = [Some(Align::Center); 2],
                "centro-h" => out[0] = Some(Align::Center),
                "centro-v" => out[1] = Some(Align::Center),
                "esticar" => out = [Some(Align::Stretch); 2],
                "esticar-h" => out[0] = Some(Align::Stretch),
                "esticar-v" => out[1] = Some(Align::Stretch),
                _ => self.bad(i, k, t),
            }
        }
        out
    }

    fn node(&mut self, i: usize) -> Node {
        let src = self.src;
        let tag = src.tag(i);
        let mut nd = Node { children: src.children(i).to_vec(), ..Node::default() };
        let gap = self.num(i, "espaco");
        nd.kind = match tag {
            "restricoes" => Kind::Constraint,
            "tela" | "coluna" | "painel" | "aba" => Kind::Linear { vertical: true },
            "linha" => Kind::Linear { vertical: false },
            "grade" => {
                let cols = self.num(i, "colunas").map(|c| c.max(1.0) as usize).unwrap_or(2);
                Kind::Grid { cols, first: self.num(i, "largura-rotulo") }
            }
            "camadas" | "abas" => Kind::Stack,
            "rolagem" => Kind::Scroll { horizontal: src.attr(i, "direcao") == Some("horizontal") },
            "guia" => {
                let vertical = src.attr(i, "orientacao") != Some("horizontal");
                let v = src.attr(i, "pos").unwrap_or("0").trim().to_string();
                let pos = if let Some(p) = v.strip_suffix('%') {
                    GuidePos::Percent(p.trim().parse::<f32>().unwrap_or_else(|_| {
                        self.bad(i, "pos", &v);
                        0.0
                    }) / 100.0)
                } else {
                    match v.parse::<f32>() {
                        Ok(x) if x < 0.0 || v.starts_with('-') => GuidePos::End(-x),
                        Ok(x) => GuidePos::Begin(x),
                        Err(_) => {
                            self.bad(i, "pos", &v);
                            GuidePos::Begin(0.0)
                        }
                    }
                };
                Kind::Guide { vertical, pos }
            }
            "barreira" => {
                let side = match src.attr(i, "lado").unwrap_or("fim") {
                    "inicio" | "esquerda" => Side::Start,
                    "topo" => Side::Top,
                    "baixo" => Side::Bottom,
                    "fim" | "direita" => Side::End,
                    v => {
                        let v = v.to_string();
                        self.bad(i, "lado", &v);
                        Side::End
                    }
                };
                Kind::Barrier { side, ids: self.id_list(i, "ids") }
            }
            "grupo" => Kind::Group { ids: self.id_list(i, "ids") },
            "fluxo" => Kind::Flow { ids: self.id_list(i, "ids"), wrap: src.attr(i, "quebra") == Some("sim") },
            _ => Kind::Leaf,
        };
        let container = !matches!(nd.kind, Kind::Leaf | Kind::Guide { .. } | Kind::Barrier { .. } | Kind::Group { .. });
        if container {
            let g = gap.unwrap_or(if matches!(nd.kind, Kind::Constraint | Kind::Stack) { 0.0 } else { GAP });
            nd.gap = [g, self.num(i, "espaco-v").unwrap_or(g)];
        }
        // Os tamanhos.
        if let Some(s) = self.size(i, "largura") {
            nd.size[0] = s;
        }
        if let Some(s) = self.size(i, "altura") {
            nd.size[1] = s;
        }
        if tag != "tela" {
            if let Some(v) = self.num(i, "min-largura") {
                nd.min[0] = v;
            }
            if let Some(v) = self.num(i, "min-altura") {
                nd.min[1] = v;
            }
        }
        if let Some(v) = self.num(i, "max-largura") {
            nd.max[0] = v;
        }
        if let Some(v) = self.num(i, "max-altura") {
            nd.max[1] = v;
        }
        // As margens e os recuos. Na `<tela>` e no `<painel>`, o `margem` antigo é o recuo.
        let legacy = matches!(tag, "tela" | "painel");
        if tag == "tela" {
            nd.padding = [SCREEN_PADDING; 4];
        }
        if legacy {
            self.sides(i, "margem", &mut nd.padding);
        } else {
            self.sides(i, "margem", &mut nd.margin);
        }
        self.sides(i, "recuo", &mut nd.padding);
        for (name, slot) in SIDES {
            if let Some(v) = self.num(i, &format!("margem-se-sumir-{name}")) {
                nd.gone_margin[slot] = Some(v);
            }
        }
        // As âncoras.
        for (name, slot) in ANCHORS {
            if src.attr(i, name).is_some() {
                nd.anchors[slot] = self.anchor(i, name, Some(slot));
            }
        }
        if src.attr(i, "base").is_some() {
            nd.baseline = self.anchor(i, "base", None);
        }
        if let Some(v) = self.num(i, "vies-h") {
            nd.bias[0] = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.num(i, "vies-v") {
            nd.bias[1] = v.clamp(0.0, 1.0);
        }
        for (a, k) in ["cadeia-h", "cadeia-v"].into_iter().enumerate() {
            if let Some(v) = src.attr(i, k) {
                nd.chain[a] = match v {
                    "espalhada" => Some(Chain::Spread),
                    "dentro" => Some(Chain::SpreadInside),
                    "agrupada" => Some(Chain::Packed),
                    _ => {
                        let v = v.to_string();
                        self.bad(i, k, &v);
                        None
                    }
                };
            }
        }
        if let Some(v) = self.num(i, "peso") {
            nd.weight = [v; 2];
        }
        if let Some(v) = self.num(i, "peso-h") {
            nd.weight[0] = v;
        }
        if let Some(v) = self.num(i, "peso-v") {
            nd.weight[1] = v;
        }
        if let Some(v) = src.attr(i, "proporcao") {
            let v = v.trim().to_string();
            let r = match v.split_once(':') {
                Some((a, b)) => a.trim().parse::<f32>().ok().zip(b.trim().parse::<f32>().ok()).filter(|(_, b)| *b > 0.0).map(|(a, b)| a / b),
                None => v.parse::<f32>().ok(),
            };
            match r {
                Some(r) if r > 0.0 => nd.ratio = Some(r),
                _ => self.bad(i, "proporcao", &v),
            }
        }
        if let Some(id) = src.attr(i, "circulo") {
            let id = id.trim().to_string();
            if let Some(t) = self.sibling(i, "circulo", &id) {
                nd.circle = Some((t, self.num(i, "raio").unwrap_or(0.0), self.num(i, "angulo").unwrap_or(0.0)));
            }
        }
        nd.visibility = match src.attr(i, "visivel") {
            None | Some("sim" | "true" | "1") => Visibility::Visible,
            Some("invisivel") => Visibility::Invisible,
            Some("some" | "nao" | "false" | "0") => Visibility::Gone,
            Some(v) => {
                let v = v.to_string();
                self.bad(i, "visivel", &v);
                Visibility::Visible
            }
        };
        let g = self.aligns(i, "gravidade");
        nd.gravity = [g[0].unwrap_or(Align::Start), g[1].unwrap_or(Align::Start)];
        nd.align = self.aligns(i, "alinhar");
        nd
    }
}

fn side_of(slot: usize) -> Side {
    match slot {
        START => Side::Start,
        TOP => Side::Top,
        END => Side::End,
        _ => Side::Bottom,
    }
}
