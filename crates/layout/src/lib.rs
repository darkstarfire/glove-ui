//! O motor de disposição das telas do Glove (`.gform`).
//!
//! Entra uma árvore de nós com as regras (as âncoras como as do `ConstraintLayout` do Android, os
//! tamanhos, as margens, os recuos, as cadeias, as guias, as barreiras…) e o tamanho de cada folha,
//! pedido ao chamador pelo [`Measure`]. Saem os retângulos de todos os nós.
//!
//! - **Rust puro:** sem Wayland e sem a glove-ui, para o mesmo motor servir ao Linux e ao Android.
//! - **Cada eixo se resolve à parte** numa ordem topológica das regras, como no `ConstraintLayout`.
//!   Um ciclo vira um [`Problem`], nunca um laço.
//! - **Determinístico:** a mesma entrada dá sempre a mesma saída.
//!
//! O [`build`] monta a árvore a partir das tags e dos atributos do `.gform`.

use std::collections::HashMap;

pub mod build;
pub mod vocab;

/// Um retângulo, em pontos.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    fn start(&self, a: usize) -> f32 {
        if a == 0 { self.x } else { self.y }
    }
    fn len(&self, a: usize) -> f32 {
        if a == 0 { self.w } else { self.h }
    }
    fn of(a: usize, start: f32, len: f32, cstart: f32, clen: f32) -> Rect {
        if a == 0 { Rect::new(start, cstart, len, clen) } else { Rect::new(cstart, start, clen, len) }
    }
}

/// Os índices dos lados em `margin`, `gone_margin`, `padding` e `anchors`.
pub const START: usize = 0;
pub const TOP: usize = 1;
pub const END: usize = 2;
pub const BOTTOM: usize = 3;

/// Um lado de um nó (ou do pai), alvo de uma âncora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Start,
    Top,
    End,
    Bottom,
    /// A linha de base do texto (só no eixo vertical).
    Baseline,
}

impl Side {
    /// O eixo do lado: 0 o horizontal, 1 o vertical.
    pub fn axis(self) -> usize {
        match self {
            Side::Start | Side::End => 0,
            _ => 1,
        }
    }
    fn is_end(self) -> bool {
        matches!(self, Side::End | Side::Bottom)
    }
}

/// Para onde aponta uma âncora: o pai ou um irmão (um componente, uma guia ou uma barreira).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Parent,
    Node(usize),
}

/// Uma âncora: o lado do nó fica no lado `side` do alvo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub target: Target,
    pub side: Side,
}

/// O tamanho de um nó num eixo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Fixed(f32),
    /// `conteudo` (o `wrap_content`).
    Wrap,
    /// `preencher` (o `match_parent`): o espaço todo do pai.
    Fill,
    /// `restricao` (o `0dp`): de uma âncora à outra.
    Match,
    /// Uma parte do pai, de 0 a 1.
    Percent(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Visible,
    /// Ocupa o lugar e não aparece.
    Invisible,
    /// Some e libera o lugar.
    Gone,
}

/// O estilo de uma cadeia (no primeiro nó dela).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chain {
    /// O espaço livre dividido também nas pontas.
    Spread,
    /// O espaço livre só entre os nós.
    SpreadInside,
    /// Os nós juntos, postos pelo viés do primeiro.
    Packed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

/// A posição de uma guia.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GuidePos {
    /// Do começo do pai.
    Begin(f32),
    /// Do fim do pai.
    End(f32),
    /// Uma parte do pai, de 0 a 1.
    Percent(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Leaf,
    /// O `<restricoes>`: os filhos postos pelas âncoras.
    Constraint,
    /// A `<coluna>` (vertical) e a `<linha>`.
    Linear { vertical: bool },
    /// A `<grade>`: colunas iguais, ou a primeira com a largura dada.
    Grid { cols: usize, first: Option<f32> },
    /// As `<camadas>`: os filhos um sobre o outro.
    Stack,
    /// A `<rolagem>`: o conteúdo pode passar do tamanho dela.
    Scroll { horizontal: bool },
    /// Uma guia: uma linha que não aparece, para prender as âncoras. `vertical` é a linha em pé
    /// (que fica numa posição do eixo horizontal).
    Guide { vertical: bool, pos: GuidePos },
    /// Uma barreira: fica no lado mais extremo dos nós dados.
    Barrier { side: Side, ids: Vec<usize> },
    /// Um grupo: a visibilidade dele vale para os nós dados.
    Group { ids: Vec<usize> },
    /// Um fluxo: os nós dados em fila dentro do retângulo dele, quebrando a linha se `wrap`.
    Flow { ids: Vec<usize>, wrap: bool },
}

/// Um nó da árvore. Os eixos: o índice 0 é o horizontal e o 1, o vertical.
#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub children: Vec<usize>,
    pub size: [Size; 2],
    pub min: [f32; 2],
    pub max: [f32; 2],
    /// Por lado: [`START`], [`TOP`], [`END`], [`BOTTOM`].
    pub margin: [f32; 4],
    /// A margem usada quando o alvo da âncora daquele lado some.
    pub gone_margin: [Option<f32>; 4],
    pub padding: [f32; 4],
    pub anchors: [Option<Anchor>; 4],
    pub baseline: Option<Anchor>,
    pub bias: [f32; 2],
    pub chain: [Option<Chain>; 2],
    pub weight: [f32; 2],
    /// A largura dividida pela altura.
    pub ratio: Option<f32>,
    /// O centro num círculo em volta de outro nó: o nó, o raio e o ângulo (graus, 0 em cima,
    /// no sentido do relógio).
    pub circle: Option<(usize, f32, f32)>,
    pub visibility: Visibility,
    /// Como um contêiner põe os filhos em cada eixo.
    pub gravity: [Align; 2],
    /// Como o nó se põe no pai em cada eixo (sem valor, o `gravity` do pai).
    pub align: [Option<Align>; 2],
    /// O espaço entre os filhos em cada eixo.
    pub gap: [f32; 2],
}

impl Default for Node {
    fn default() -> Node {
        Node {
            kind: Kind::Leaf,
            children: Vec::new(),
            size: [Size::Wrap; 2],
            min: [0.0; 2],
            max: [f32::INFINITY; 2],
            margin: [0.0; 4],
            gone_margin: [None; 4],
            padding: [0.0; 4],
            anchors: [None; 4],
            baseline: None,
            bias: [0.5; 2],
            chain: [None; 2],
            weight: [0.0; 2],
            ratio: None,
            circle: None,
            visibility: Visibility::Visible,
            gravity: [Align::Start; 2],
            align: [None; 2],
            gap: [0.0; 2],
        }
    }
}

impl Node {
    fn clamp(&self, a: usize, v: f32) -> f32 {
        v.min(self.max[a]).max(self.min[a]).max(0.0)
    }
}

/// O tamanho das folhas, que só o chamador sabe (o texto, a fonte, o tema).
pub trait Measure {
    /// O tamanho que a folha quer, sem passar de `max_w` na largura quando ela pode quebrar
    /// (um texto). O recuo do nó é somado pelo motor.
    fn measure(&mut self, node: usize, max_w: f32) -> (f32, f32);
    /// A linha de base, do topo do nó, para a altura dada.
    fn baseline(&mut self, _node: usize, h: f32) -> f32 {
        h * 0.7
    }
}

/// Um problema das regras, para o desenhador mostrar.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// As regras de um eixo dão uma volta: este nó depende dele mesmo.
    Cycle { node: usize, axis: usize },
    /// Um nó num `<restricoes>` sem nenhuma âncora num eixo: ele fica no começo do pai.
    NoAnchors { node: usize, axis: usize },
}

/// A árvore a dispor.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub nodes: Vec<Node>,
    pub root: usize,
    /// Da direita para a esquerda: o começo e o fim trocam de lado.
    pub rtl: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Solution {
    /// O retângulo de cada nó, pelo índice dele (um nó fora da árvore fica com o vazio).
    pub rects: Vec<Rect>,
    pub problems: Vec<Problem>,
}

impl Layout {
    /// Dispõe a árvore numa janela de `w` por `h`.
    pub fn solve(&self, w: f32, h: f32, m: &mut dyn Measure) -> Solution {
        self.solve_from(self.root, Rect::new(0.0, 0.0, w, h), m)
    }

    /// Dispõe só o ramo de `root`, no retângulo dado (a glove-ui dispõe assim cada `<restricoes>`
    /// no lugar em que ele cai).
    pub fn solve_from(&self, root: usize, r: Rect, m: &mut dyn Measure) -> Solution {
        let Some(mut s) = self.solver(m) else { return Solution::default() };
        if root >= self.nodes.len() {
            return Solution::default();
        }
        s.layout(root, r);
        let mut rects = s.rects;
        if self.rtl {
            for q in &mut rects {
                q.x = r.x + r.w - (q.x - r.x) - q.w;
            }
        }
        let mut problems = s.problems;
        problems.dedup();
        Solution { rects, problems }
    }

    /// O tamanho do conteúdo de um nó (o `conteudo`), sem passar de `max_w` onde der.
    pub fn measure(&self, node: usize, max_w: f32, m: &mut dyn Measure) -> (f32, f32) {
        match self.solver(m) {
            Some(mut s) if node < self.nodes.len() => s.measure(node, max_w),
            _ => (0.0, 0.0),
        }
    }

    fn solver<'a>(&'a self, m: &'a mut dyn Measure) -> Option<Solver<'a>> {
        let n = self.nodes.len();
        if n == 0 {
            return None;
        }
        let mut s = Solver {
            l: self,
            m,
            rects: vec![Rect::default(); n],
            vis: self.nodes.iter().map(|n| n.visibility).collect(),
            cache: HashMap::new(),
            problems: Vec::new(),
            parent: vec![usize::MAX; n],
            flow_of: vec![usize::MAX; n],
            local: vec![0; n],
        };
        for (i, nd) in self.nodes.iter().enumerate() {
            for &c in &nd.children {
                if c < n {
                    s.parent[c] = i;
                }
            }
        }
        for (i, nd) in self.nodes.iter().enumerate() {
            match &nd.kind {
                Kind::Group { ids } if nd.visibility != Visibility::Visible => {
                    for &c in ids {
                        if c < n {
                            s.vis[c] = nd.visibility;
                        }
                    }
                }
                Kind::Flow { ids, .. } => {
                    for &c in ids {
                        if c < n && s.parent[c] == s.parent[i] {
                            s.flow_of[c] = i;
                        }
                    }
                }
                _ => {}
            }
        }
        // O grupo não ocupa lugar: a visibilidade dele é a dos outros.
        for (i, nd) in self.nodes.iter().enumerate() {
            if matches!(nd.kind, Kind::Group { .. }) {
                s.vis[i] = Visibility::Visible;
            }
        }
        Some(s)
    }
}

struct Solver<'a> {
    l: &'a Layout,
    m: &'a mut dyn Measure,
    rects: Vec<Rect>,
    vis: Vec<Visibility>,
    cache: HashMap<(usize, u32), (f32, f32)>,
    problems: Vec<Problem>,
    parent: Vec<usize>,
    /// O fluxo que põe o nó (`usize::MAX`: nenhum).
    flow_of: Vec<usize>,
    /// O índice de cada filho no `<restricoes>` sendo resolvido.
    local: Vec<usize>,
}

/// Um eixo de um `<restricoes>` sendo resolvido.
struct Axis {
    a: usize,
    owner: usize,
    kids: Vec<usize>,
    start: f32,
    len: f32,
    /// O tamanho já sabido (`None`: o `restricao`, que sai das âncoras).
    pre: Vec<Option<f32>>,
    /// O tamanho do conteúdo, para o `restricao` com uma âncora só.
    wrap: Vec<f32>,
    pos: Vec<f32>,
    size: Vec<f32>,
    /// O grupo de cada nó: ele mesmo, ou a cadeia em que está.
    unit: Vec<usize>,
    members: Vec<Vec<usize>>,
    state: Vec<u8>,
}

impl<'a> Solver<'a> {
    fn node(&self, i: usize) -> &'a Node {
        &self.l.nodes[i]
    }

    fn gone(&self, i: usize) -> bool {
        self.vis[i] == Visibility::Gone
    }

    fn is_virtual(&self, i: usize) -> bool {
        matches!(self.node(i).kind, Kind::Guide { .. } | Kind::Barrier { .. } | Kind::Group { .. })
    }

    fn zero(&mut self, i: usize, x: f32, y: f32) {
        self.rects[i] = Rect::new(x, y, 0.0, 0.0);
        for c in self.l.nodes[i].children.clone() {
            if c < self.rects.len() {
                self.zero(c, x, y);
            }
        }
    }

    // ---- a medida (o `wrap_content`) ----

    /// O tamanho do conteúdo do nó (com o recuo), sem passar de `max_w` onde der.
    fn measure(&mut self, i: usize, max_w: f32) -> (f32, f32) {
        if self.gone(i) {
            return (0.0, 0.0);
        }
        let key = (i, max_w.to_bits());
        if let Some(&v) = self.cache.get(&key) {
            return v;
        }
        let nd = self.node(i);
        let p = nd.padding;
        let (ph, pv) = (p[START] + p[END], p[TOP] + p[BOTTOM]);
        let inner = (max_w - ph).max(0.0);
        let kind = nd.kind.clone();
        let (w, h) = match kind {
            Kind::Leaf => self.m.measure(i, inner),
            Kind::Linear { vertical } => self.linear_wrap(i, inner, vertical),
            Kind::Scroll { horizontal } => self.linear_wrap(i, if horizontal { f32::INFINITY } else { inner }, !horizontal),
            Kind::Grid { cols, first } => self.grid_wrap(i, inner, cols, first),
            Kind::Stack => {
                let (mut w, mut h) = (0.0f32, 0.0f32);
                for c in self.visible_kids(i) {
                    let nc = self.node(c);
                    let (mh, mv) = (nc.margin[START] + nc.margin[END], nc.margin[TOP] + nc.margin[BOTTOM]);
                    let (cw, ch) = self.natural(c, inner);
                    w = w.max(cw + mh);
                    h = h.max(ch + mv);
                }
                (w, h)
            }
            Kind::Constraint => self.constraint_wrap(i, inner),
            Kind::Flow { .. } => {
                let (_, w, h) = self.flow_rows(i, inner);
                (w, h)
            }
            Kind::Guide { .. } | Kind::Barrier { .. } | Kind::Group { .. } => (0.0, 0.0),
        };
        let v = (w + ph, h + pv);
        self.cache.insert(key, v);
        v
    }

    /// O tamanho do nó no pai, com os tamanhos fixos dele (sem as margens).
    fn natural(&mut self, c: usize, max_w: f32) -> (f32, f32) {
        if self.gone(c) {
            return (0.0, 0.0);
        }
        let nd = self.node(c);
        let (sw, sh) = (nd.size[0], nd.size[1]);
        let w = match sw {
            Size::Fixed(v) => v,
            Size::Percent(p) if max_w.is_finite() => p * max_w,
            _ => self.measure(c, max_w).0,
        };
        let w = self.node(c).clamp(0, w);
        let h = match sh {
            Size::Fixed(v) => v,
            _ => self.measure(c, w).1,
        };
        (w, self.node(c).clamp(1, h))
    }

    fn visible_kids(&self, i: usize) -> Vec<usize> {
        self.node(i).children.iter().copied().filter(|&c| c < self.vis.len() && !self.gone(c) && !self.is_virtual(c)).collect()
    }

    fn linear_wrap(&mut self, i: usize, inner: f32, vertical: bool) -> (f32, f32) {
        let gap = self.node(i).gap[if vertical { 1 } else { 0 }];
        let kids = self.visible_kids(i);
        let (mut main, mut cross) = (0.0f32, 0.0f32);
        for &c in &kids {
            let nc = self.node(c);
            let (mh, mv) = (nc.margin[START] + nc.margin[END], nc.margin[TOP] + nc.margin[BOTTOM]);
            let (cw, ch) = self.natural(c, (inner - mh).max(0.0));
            if vertical {
                main += ch + mv;
                cross = cross.max(cw + mh);
            } else {
                main += cw + mh;
                cross = cross.max(ch + mv);
            }
        }
        main += gap * kids.len().saturating_sub(1) as f32;
        if vertical { (cross, main) } else { (main, cross) }
    }

    fn grid_cols(&self, i: usize, inner: f32, cols: usize, first: Option<f32>) -> Vec<f32> {
        let cols = cols.max(1);
        let gap = self.node(i).gap[0];
        let free = (inner - gap * (cols - 1) as f32).max(0.0);
        match first {
            Some(f) if cols > 1 => {
                let rest = ((free - f) / (cols - 1) as f32).max(0.0);
                std::iter::once(f).chain(std::iter::repeat_n(rest, cols - 1)).collect()
            }
            _ => vec![free / cols as f32; cols],
        }
    }

    fn grid_wrap(&mut self, i: usize, inner: f32, cols: usize, first: Option<f32>) -> (f32, f32) {
        let kids = self.visible_kids(i);
        let cols = cols.max(1);
        let gap = self.node(i).gap;
        if !inner.is_finite() {
            // Sem largura: cada coluna com o maior dos seus.
            let mut cw = vec![0.0f32; cols];
            let mut h = 0.0;
            for row in kids.chunks(cols) {
                let mut rh = 0.0f32;
                for (k, &c) in row.iter().enumerate() {
                    let (w, ch) = self.natural(c, f32::INFINITY);
                    cw[k] = cw[k].max(w);
                    rh = rh.max(ch);
                }
                h += rh;
            }
            let rows = kids.len().div_ceil(cols);
            return (cw.iter().sum::<f32>() + gap[0] * (cols - 1) as f32, h + gap[1] * rows.saturating_sub(1) as f32);
        }
        let widths = self.grid_cols(i, inner, cols, first);
        let mut h = 0.0;
        let rows = kids.len().div_ceil(cols);
        for row in kids.chunks(cols) {
            let mut rh = 0.0f32;
            for (k, &c) in row.iter().enumerate() {
                let (_, ch) = self.natural(c, widths[k]);
                rh = rh.max(ch);
            }
            h += rh;
        }
        (inner, h + gap[1] * rows.saturating_sub(1) as f32)
    }

    /// As linhas de um fluxo com a largura dada: (nó, x, y, w, h) de cada um, e o tamanho todo.
    fn flow_rows(&mut self, f: usize, width: f32) -> (Vec<(usize, f32, f32, f32, f32)>, f32, f32) {
        let Kind::Flow { ids, wrap } = self.node(f).kind.clone() else {
            return (Vec::new(), 0.0, 0.0);
        };
        let [gx, gy] = self.node(f).gap;
        let [gh, gv] = self.node(f).gravity;
        let mut rows: Vec<Vec<(usize, f32, f32)>> = vec![Vec::new()];
        let mut x = 0.0;
        for c in ids {
            if c >= self.vis.len() || self.flow_of[c] != f || self.gone(c) {
                continue;
            }
            let (w, h) = self.natural(c, width);
            if wrap && x > 0.0 && x + w > width + 0.01 {
                rows.push(Vec::new());
                x = 0.0;
            }
            rows.last_mut().unwrap().push((c, w, h));
            x += w + gx;
        }
        let mut out = Vec::new();
        let (mut tw, mut y) = (0.0f32, 0.0f32);
        for row in rows.iter().filter(|r| !r.is_empty()) {
            let rw = row.iter().map(|r| r.1).sum::<f32>() + gx * (row.len() - 1) as f32;
            let rh = row.iter().map(|r| r.2).fold(0.0f32, f32::max);
            tw = tw.max(rw);
            let free = if width.is_finite() { (width - rw).max(0.0) } else { 0.0 };
            let mut x = match gh {
                Align::Center => free / 2.0,
                Align::End => free,
                _ => 0.0,
            };
            for &(c, w, h) in row {
                let dy = match gv {
                    Align::Start => 0.0,
                    Align::End => rh - h,
                    _ => (rh - h) / 2.0,
                };
                out.push((c, x, y + dy, w, h));
                x += w + gx;
            }
            y += rh + gy;
        }
        if y > 0.0 {
            y -= gy;
        }
        (out, tw, y)
    }

    /// O tamanho do conteúdo de um `<restricoes>`: a maior soma de margens e tamanhos de uma ponta
    /// do pai à outra pelas âncoras (como o `wrap_content` do `ConstraintLayout`).
    fn constraint_wrap(&mut self, i: usize, inner: f32) -> (f32, f32) {
        let kids: Vec<usize> = self.node(i).children.iter().copied().filter(|&c| c < self.vis.len() && self.flow_of[c] == usize::MAX).collect();
        let mut sz: HashMap<usize, [f32; 2]> = HashMap::new();
        for &c in &kids {
            let nc = self.node(c);
            let mh = nc.margin[START] + nc.margin[END];
            let (w, h) = if self.is_virtual(c) { (0.0, 0.0) } else { self.natural(c, (inner - mh).max(0.0)) };
            sz.insert(c, [w, h]);
        }
        let mut out = [0.0f32; 2];
        for (a, o) in out.iter_mut().enumerate() {
            let mut memo: HashMap<(usize, bool), f32> = HashMap::new();
            for &c in &kids {
                if self.is_virtual(c) {
                    continue;
                }
                let s = self.need(i, c, a, false, &sz, &mut memo, 0);
                let e = self.need(i, c, a, true, &sz, &mut memo, 0);
                *o = o.max(s + sz[&c][a] + e);
            }
        }
        (out[0], out[1])
    }

    /// A distância mínima do começo do pai ao começo do nó (ou do fim do nó ao fim do pai).
    #[allow(clippy::too_many_arguments)]
    fn need(&self, owner: usize, c: usize, a: usize, end: bool, sz: &HashMap<usize, [f32; 2]>, memo: &mut HashMap<(usize, bool), f32>, depth: usize) -> f32 {
        if depth > 256 {
            return 0.0;
        }
        if let Some(&v) = memo.get(&(c, end)) {
            return v;
        }
        memo.insert((c, end), 0.0);
        let nd = self.node(c);
        let slot = if end { a + 2 } else { a };
        let anchor = if a == 1 && !end && nd.baseline.is_some() { nd.baseline } else { nd.anchors[slot] };
        let gone = self.gone(c);
        let v = match anchor {
            None => 0.0,
            Some(an) => {
                let m = if gone { 0.0 } else { self.margin_for(c, slot, an) };
                match an.target {
                    Target::Parent => {
                        if an.side.is_end() == end { m } else { 0.0 }
                    }
                    Target::Node(j) if j < self.vis.len() && self.parent[j] == owner && sz.contains_key(&j) => match &self.node(j).kind {
                        Kind::Guide { pos, .. } => match (pos, end) {
                            (GuidePos::Begin(v), false) => v + m,
                            (GuidePos::End(v), true) => v + m,
                            _ => m,
                        },
                        Kind::Barrier { side, ids } => {
                            let mut best = 0.0f32;
                            for &id in ids {
                                if let Some(s) = sz.get(&id) {
                                    let n = self.need(owner, id, a, end, sz, memo, depth + 1);
                                    best = best.max(n + if side.is_end() != end { s[a] } else { 0.0 });
                                }
                            }
                            best + m
                        }
                        _ => {
                            let n = self.need(owner, j, a, end, sz, memo, depth + 1);
                            // O meu começo no fim dele: passa por ele inteiro.
                            let through = an.side.is_end() != end && an.side != Side::Baseline;
                            n + m + if through { sz[&j][a] } else { 0.0 }
                        }
                    },
                    Target::Node(_) => 0.0,
                }
            }
        };
        memo.insert((c, end), v);
        v
    }

    fn margin_for(&self, c: usize, slot: usize, an: Anchor) -> f32 {
        let nd = self.node(c);
        if let Target::Node(j) = an.target
            && j < self.vis.len()
            && self.gone(j)
            && let Some(g) = nd.gone_margin[slot]
        {
            return g;
        }
        nd.margin[slot]
    }

    // ---- a disposição ----

    fn layout(&mut self, i: usize, r: Rect) {
        self.rects[i] = r;
        if self.gone(i) {
            self.zero(i, r.x, r.y);
            return;
        }
        let p = self.node(i).padding;
        let cb = Rect::new(r.x + p[START], r.y + p[TOP], (r.w - p[START] - p[END]).max(0.0), (r.h - p[TOP] - p[BOTTOM]).max(0.0));
        match self.node(i).kind.clone() {
            Kind::Constraint => self.layout_constraint(i, cb),
            Kind::Linear { vertical } => self.layout_linear(i, cb, vertical),
            Kind::Scroll { horizontal } => {
                let content = if horizontal {
                    Rect::new(cb.x, cb.y, cb.w.max(self.linear_wrap(i, f32::INFINITY, false).0), cb.h)
                } else {
                    Rect::new(cb.x, cb.y, cb.w, cb.h.max(self.linear_wrap(i, cb.w, true).1))
                };
                self.layout_linear(i, content, !horizontal);
            }
            Kind::Grid { cols, first } => self.layout_grid(i, cb, cols, first),
            Kind::Stack => self.layout_stack(i, cb),
            _ => {}
        }
    }

    fn hide_gone_kids(&mut self, i: usize, cb: Rect) {
        for c in self.node(i).children.clone() {
            if c < self.vis.len() && (self.gone(c) || self.is_virtual(c)) {
                self.zero(c, cb.x, cb.y);
            }
        }
    }

    fn layout_linear(&mut self, i: usize, cb: Rect, vertical: bool) {
        self.hide_gone_kids(i, cb);
        let m = if vertical { 1 } else { 0 };
        let x = 1 - m;
        let nd = self.node(i);
        let gap = nd.gap[m];
        let gravity = nd.gravity;
        let kids = self.visible_kids(i);
        let n = kids.len();
        let cross_len = cb.len(x);
        let mut main = vec![0.0f32; n];
        let mut cross = vec![0.0f32; n];
        let mut weight = vec![0.0f32; n];
        let mut used = gap * n.saturating_sub(1) as f32;
        // 1. O tamanho no eixo principal de quem não divide o espaço (e a largura, na coluna).
        for (k, &c) in kids.iter().enumerate() {
            let nc = self.node(c);
            used += nc.margin[m] + nc.margin[m + 2];
            let (smain, wmain) = (nc.size[m], nc.weight[m]);
            if wmain > 0.0 || matches!(smain, Size::Fill | Size::Match) {
                weight[k] = if wmain > 0.0 { wmain } else { 1.0 };
            }
            if vertical {
                cross[k] = self.cross_size(c, x, cross_len, gravity[x], None);
            }
            if weight[k] == 0.0 {
                let v = match smain {
                    Size::Fixed(v) => v,
                    Size::Percent(p) => p * cb.len(m),
                    _ if vertical => self.measure(c, cross[k]).1,
                    _ => {
                        let ms = self.node(c).margin[START] + self.node(c).margin[END];
                        self.measure(c, (cb.w - ms).max(0.0)).0
                    }
                };
                main[k] = self.node(c).clamp(m, v);
                used += main[k];
            }
        }
        // 2. O que sobra, pelos pesos.
        let remain = cb.len(m) - used;
        let wsum: f32 = weight.iter().sum();
        for k in 0..n {
            if weight[k] > 0.0 {
                main[k] = self.node(kids[k]).clamp(m, remain.max(0.0) * weight[k] / wsum);
            }
        }
        // 3. A altura, na linha (já com a largura).
        if !vertical {
            for (k, &c) in kids.iter().enumerate() {
                cross[k] = self.cross_size(c, x, cross_len, gravity[x], Some(main[k]));
            }
        }
        let mut p = cb.start(m)
            + if wsum == 0.0 && remain > 0.0 {
                match gravity[m] {
                    Align::Center => remain / 2.0,
                    Align::End => remain,
                    _ => 0.0,
                }
            } else {
                0.0
            };
        for (k, &c) in kids.iter().enumerate() {
            let nc = self.node(c);
            let (ms, me, xs, xe) = (nc.margin[m], nc.margin[m + 2], nc.margin[x], nc.margin[x + 2]);
            let al = nc.align[x].unwrap_or(gravity[x]);
            p += ms;
            let cavail = (cross_len - xs - xe).max(0.0);
            let cp = cb.start(x)
                + xs
                + match al {
                    Align::Center => (cavail - cross[k]) / 2.0,
                    Align::End => cavail - cross[k],
                    _ => 0.0,
                };
            let r = Rect::of(m, p, main[k], cp, cross[k]);
            p += main[k] + me + gap;
            self.layout(c, r);
        }
    }

    /// O tamanho de um filho no eixo cruzado de uma coluna ou linha. `main` é a largura dele,
    /// já sabida na linha (a altura depende dela).
    fn cross_size(&mut self, c: usize, x: usize, cross_len: f32, gravity: Align, main: Option<f32>) -> f32 {
        let nc = self.node(c);
        let avail = (cross_len - nc.margin[x] - nc.margin[x + 2]).max(0.0);
        let stretch = nc.align[x].unwrap_or(gravity) == Align::Stretch;
        let v = match nc.size[x] {
            Size::Fixed(v) => v,
            Size::Percent(p) => p * cross_len,
            Size::Fill | Size::Match => avail,
            Size::Wrap if stretch => avail,
            Size::Wrap => match main {
                Some(w) => self.measure(c, w).1,
                None => self.measure(c, avail).0,
            },
        };
        self.node(c).clamp(x, v)
    }

    fn layout_grid(&mut self, i: usize, cb: Rect, cols: usize, first: Option<f32>) {
        self.hide_gone_kids(i, cb);
        let cols = cols.max(1);
        let widths = self.grid_cols(i, cb.w, cols, first);
        let gap = self.node(i).gap;
        let kids = self.visible_kids(i);
        let mut y = cb.y;
        for row in kids.chunks(cols) {
            let mut sizes = Vec::new();
            let mut rh = 0.0f32;
            for (k, &c) in row.iter().enumerate() {
                let nc = self.node(c);
                let avail = (widths[k] - nc.margin[START] - nc.margin[END]).max(0.0);
                let w = match nc.size[0] {
                    Size::Fixed(v) => v.min(avail),
                    Size::Wrap if nc.align[0].is_some_and(|a| a != Align::Stretch) => self.measure(c, avail).0.min(avail),
                    _ => avail,
                };
                let h = match nc.size[1] {
                    Size::Fixed(v) => v,
                    _ => self.measure(c, w).1,
                };
                let h = self.node(c).clamp(1, h);
                rh = rh.max(h + nc.margin[TOP] + nc.margin[BOTTOM]);
                sizes.push((w, h));
            }
            let mut x = cb.x;
            for (k, &c) in row.iter().enumerate() {
                let nc = self.node(c);
                let (w, h) = sizes[k];
                let avail = (widths[k] - nc.margin[START] - nc.margin[END]).max(0.0);
                let dx = match nc.align[0] {
                    Some(Align::Center) => (avail - w) / 2.0,
                    Some(Align::End) => avail - w,
                    _ => 0.0,
                };
                let ah = rh - nc.margin[TOP] - nc.margin[BOTTOM];
                // Na grade de formulário, o rótulo fica no meio da altura do campo ao lado.
                let dy = match nc.align[1] {
                    Some(Align::Start) => 0.0,
                    Some(Align::End) => ah - h,
                    _ => (ah - h) / 2.0,
                };
                self.layout(c, Rect::new(x + nc.margin[START] + dx, y + nc.margin[TOP] + dy, w, h));
                x += widths[k] + gap[0];
            }
            y += rh + gap[1];
        }
    }

    fn layout_stack(&mut self, i: usize, cb: Rect) {
        self.hide_gone_kids(i, cb);
        let gravity = self.node(i).gravity;
        for c in self.visible_kids(i) {
            let nc = self.node(c);
            let avail = [(cb.w - nc.margin[START] - nc.margin[END]).max(0.0), (cb.h - nc.margin[TOP] - nc.margin[BOTTOM]).max(0.0)];
            let al = [nc.align[0].unwrap_or(gravity[0]), nc.align[1].unwrap_or(gravity[1])];
            let w = match nc.size[0] {
                Size::Fixed(v) => v,
                Size::Percent(p) => p * cb.w,
                Size::Fill | Size::Match => avail[0],
                Size::Wrap if al[0] == Align::Stretch => avail[0],
                Size::Wrap => self.measure(c, avail[0]).0,
            };
            let w = self.node(c).clamp(0, w);
            let nc = self.node(c);
            let h = match nc.size[1] {
                Size::Fixed(v) => v,
                Size::Percent(p) => p * cb.h,
                Size::Fill | Size::Match => avail[1],
                Size::Wrap if al[1] == Align::Stretch => avail[1],
                Size::Wrap => self.measure(c, w).1,
            };
            let nc = self.node(c);
            let h = nc.clamp(1, h);
            let off = |a: usize, v: f32| match al[a] {
                Align::Center => (avail[a] - v) / 2.0,
                Align::End => avail[a] - v,
                _ => 0.0,
            };
            let r = Rect::new(cb.x + nc.margin[START] + off(0, w), cb.y + nc.margin[TOP] + off(1, h), w, h);
            self.layout(c, r);
        }
    }

    // ---- o `<restricoes>` ----

    fn loc(&self, j: usize, owner: usize) -> Option<usize> {
        if j >= self.vis.len() || self.parent[j] != owner {
            return None;
        }
        let f = self.flow_of[j];
        Some(self.local[if f != usize::MAX { f } else { j }])
    }

    fn valid(&self, an: Option<Anchor>, owner: usize) -> Option<Anchor> {
        let an = an?;
        match an.target {
            Target::Parent => Some(an),
            Target::Node(j) => self.loc(j, owner).map(|_| an),
        }
    }

    fn layout_constraint(&mut self, i: usize, cb: Rect) {
        let kids: Vec<usize> = self.node(i).children.iter().copied().filter(|&c| c < self.vis.len() && self.flow_of[c] == usize::MAX).collect();
        for (k, &c) in kids.iter().enumerate() {
            self.local[c] = k;
        }
        let n = kids.len();
        let mut pre = vec![None; n];
        let mut wrap = vec![0.0; n];
        for (k, &c) in kids.iter().enumerate() {
            if self.gone(c) || self.is_virtual(c) {
                pre[k] = Some(0.0);
                continue;
            }
            let nc = self.node(c);
            let mh = nc.margin[START] + nc.margin[END];
            let mv = nc.margin[TOP] + nc.margin[BOTTOM];
            let avail = (cb.w - mh).max(0.0);
            let (sw, sh, ratio) = (nc.size[0], nc.size[1], nc.ratio);
            let v = match sw {
                Size::Fixed(v) => Some(v),
                Size::Percent(p) => Some(p * cb.w),
                Size::Fill => Some(avail),
                Size::Wrap => Some(self.measure(c, avail).0),
                Size::Match => match (ratio, sh) {
                    (Some(r), Size::Fixed(h)) => Some(h * r),
                    (Some(r), Size::Percent(p)) => Some(p * cb.h * r),
                    (Some(r), Size::Fill) => Some((cb.h - mv).max(0.0) * r),
                    (Some(r), Size::Wrap) => Some(self.measure(c, avail).1 * r),
                    _ => None,
                },
            };
            pre[k] = v.map(|v| self.node(c).clamp(0, v));
            wrap[k] = self.node(c).clamp(0, self.measure(c, avail).0);
        }
        let mut ax = self.axis(0, i, kids.clone(), cb, pre, wrap);
        self.solve_axis(&mut ax);
        let (px, sx) = (std::mem::take(&mut ax.pos), std::mem::take(&mut ax.size));
        // O eixo vertical, com as larguras já sabidas.
        let mut pre = vec![None; n];
        let mut wrap = vec![0.0; n];
        for (k, &c) in kids.iter().enumerate() {
            if self.gone(c) || self.is_virtual(c) {
                pre[k] = Some(0.0);
                continue;
            }
            let nc = self.node(c);
            let mv = nc.margin[TOP] + nc.margin[BOTTOM];
            let (sw, sh, ratio) = (nc.size[0], nc.size[1], nc.ratio);
            let v = match sh {
                Size::Fixed(v) => Some(v),
                Size::Percent(p) => Some(p * cb.h),
                Size::Fill => Some((cb.h - mv).max(0.0)),
                Size::Wrap => Some(self.measure(c, sx[k]).1),
                Size::Match => match ratio {
                    Some(r) if r > 0.0 && sw == Size::Match => Some(sx[k] / r),
                    Some(r) if r > 0.0 && !matches!(sw, Size::Match) => Some(sx[k] / r),
                    _ => None,
                },
            };
            pre[k] = v.map(|v| self.node(c).clamp(1, v));
            wrap[k] = self.node(c).clamp(1, self.measure(c, sx[k]).1);
        }
        let mut ay = self.axis(1, i, kids.clone(), cb, pre, wrap);
        // As âncoras de outros nós dependem do local; o eixo vertical usa o mesmo.
        for (k, &c) in kids.iter().enumerate() {
            self.local[c] = k;
        }
        self.solve_axis(&mut ay);
        for (k, &c) in kids.iter().enumerate() {
            self.rects[c] = Rect::new(px[k], ay.pos[k], sx[k], ay.size[k]);
        }
        for (k, &c) in kids.iter().enumerate() {
            let r = self.rects[c];
            if matches!(self.node(c).kind, Kind::Flow { .. }) && !self.gone(c) {
                let (items, _, _) = self.flow_rows(c, r.w);
                let members: Vec<usize> = match &self.node(c).kind {
                    Kind::Flow { ids, .. } => ids.clone(),
                    _ => Vec::new(),
                };
                for m in members {
                    if m < self.vis.len() && self.flow_of[m] == c {
                        self.zero(m, r.x, r.y);
                    }
                }
                for (m, x, y, w, h) in items {
                    self.layout(m, Rect::new(r.x + x, r.y + y, w, h));
                }
            }
            if !self.is_virtual(c) {
                self.layout(c, self.rects[c]);
            }
            let _ = k;
        }
    }

    fn axis(&self, a: usize, owner: usize, kids: Vec<usize>, cb: Rect, pre: Vec<Option<f32>>, wrap: Vec<f32>) -> Axis {
        let n = kids.len();
        // As cadeias: A com o fim no começo de B, e B com o começo no fim de A.
        let mut next = vec![None; n];
        let mut prev = vec![None; n];
        for (k, &c) in kids.iter().enumerate() {
            let nc = self.node(c);
            if self.is_virtual(c) {
                continue;
            }
            if let Some(Anchor { target: Target::Node(j), side }) = nc.anchors[a + 2]
                && side.axis() == a
                && !side.is_end()
                && let Some(kj) = self.loc(j, owner)
                && kids[kj] == j
                && let Some(Anchor { target: Target::Node(back), side: bs }) = self.node(j).anchors[a]
                && back == c
                && bs.is_end()
                && prev[kj].is_none()
                && kj != k
            {
                next[k] = Some(kj);
                prev[kj] = Some(k);
            }
        }
        let mut unit = vec![usize::MAX; n];
        let mut members: Vec<Vec<usize>> = Vec::new();
        for start in 0..n {
            if prev[start].is_some() || unit[start] != usize::MAX {
                continue;
            }
            let u = members.len();
            let mut list = Vec::new();
            let mut k = Some(start);
            while let Some(kk) = k {
                if unit[kk] != usize::MAX {
                    break;
                }
                unit[kk] = u;
                list.push(kk);
                k = next[kk];
            }
            members.push(list);
        }
        // Uma cadeia fechada em roda (todos com anterior): cada um à parte.
        for k in 0..n {
            if unit[k] == usize::MAX {
                unit[k] = members.len();
                members.push(vec![k]);
            }
        }
        let state = vec![0; members.len()];
        Axis {
            a,
            owner,
            kids,
            start: cb.start(a),
            len: cb.len(a),
            pre,
            wrap,
            pos: vec![0.0; n],
            size: vec![0.0; n],
            unit,
            members,
            state,
        }
    }

    fn solve_axis(&mut self, ax: &mut Axis) {
        for u in 0..ax.members.len() {
            self.resolve(ax, u);
        }
    }

    fn deps(&self, ax: &Axis, u: usize) -> Vec<usize> {
        let a = ax.a;
        let m = &ax.members[u];
        let mut out = Vec::new();
        let mut push = |an: Option<Anchor>| {
            if let Some(Anchor { target: Target::Node(j), .. }) = an
                && let Some(kj) = self.loc(j, ax.owner)
            {
                out.push(kj);
            }
        };
        if m.len() > 1 {
            push(self.node(ax.kids[m[0]]).anchors[a]);
            push(self.node(ax.kids[*m.last().unwrap()]).anchors[a + 2]);
            return out;
        }
        let c = ax.kids[m[0]];
        let nd = self.node(c);
        match &nd.kind {
            Kind::Barrier { side, ids } => {
                if side.axis() == a {
                    for &id in ids {
                        push(Some(Anchor { target: Target::Node(id), side: Side::Start }));
                    }
                }
                return out;
            }
            Kind::Guide { .. } | Kind::Group { .. } => return out,
            _ => {}
        }
        if let Some((t, _, _)) = nd.circle {
            push(Some(Anchor { target: Target::Node(t), side: Side::Start }));
            return out;
        }
        if a == 1 && nd.baseline.is_some() {
            push(nd.baseline);
            return out;
        }
        push(nd.anchors[a]);
        push(nd.anchors[a + 2]);
        out
    }

    fn resolve(&mut self, ax: &mut Axis, u: usize) {
        if ax.state[u] != 0 {
            return;
        }
        ax.state[u] = 1;
        for k in self.deps(ax, u) {
            let du = ax.unit[k];
            if du == u {
                continue;
            }
            if ax.state[du] == 1 {
                let node = ax.kids[ax.members[u][0]];
                self.problems.push(Problem::Cycle { node, axis: ax.a });
                continue;
            }
            self.resolve(ax, du);
        }
        if ax.members[u].len() > 1 {
            self.compute_chain(ax, u);
        } else {
            self.compute_one(ax, ax.members[u][0]);
        }
        ax.state[u] = 2;
    }

    fn edge(&mut self, ax: &Axis, an: Anchor) -> f32 {
        match an.target {
            Target::Parent => {
                if an.side.is_end() {
                    ax.start + ax.len
                } else {
                    ax.start
                }
            }
            Target::Node(j) => {
                let Some(kj) = self.loc(j, ax.owner) else { return ax.start };
                if self.is_virtual(j) {
                    return ax.pos[kj];
                }
                // Um membro de um fluxo: os lados do fluxo.
                if an.side == Side::Baseline && ax.a == 1 {
                    let h = ax.size[kj];
                    let b = if self.gone(j) { 0.0 } else { self.m.baseline(j, h) };
                    return ax.pos[kj] + b;
                }
                if an.side.is_end() { ax.pos[kj] + ax.size[kj] } else { ax.pos[kj] }
            }
        }
    }

    fn compute_one(&mut self, ax: &mut Axis, k: usize) {
        let a = ax.a;
        let c = ax.kids[k];
        let nd = self.node(c).clone();
        match &nd.kind {
            Kind::Guide { vertical, pos } => {
                if (*vertical) == (a == 0) {
                    ax.pos[k] = match pos {
                        GuidePos::Begin(v) => ax.start + v,
                        GuidePos::End(v) => ax.start + ax.len - v,
                        GuidePos::Percent(p) => ax.start + p * ax.len,
                    };
                    ax.size[k] = 0.0;
                } else {
                    ax.pos[k] = ax.start;
                    ax.size[k] = ax.len;
                }
                return;
            }
            Kind::Barrier { side, ids } => {
                if side.axis() == a {
                    let mut v: Option<f32> = None;
                    for &id in ids {
                        if let Some(kj) = self.loc(id, ax.owner)
                            && !self.gone(id)
                        {
                            let e = if side.is_end() { ax.pos[kj] + ax.size[kj] } else { ax.pos[kj] };
                            v = Some(match v {
                                None => e,
                                Some(o) if side.is_end() => o.max(e),
                                Some(o) => o.min(e),
                            });
                        }
                    }
                    ax.pos[k] = v.unwrap_or(ax.start);
                    ax.size[k] = 0.0;
                } else {
                    ax.pos[k] = ax.start;
                    ax.size[k] = ax.len;
                }
                return;
            }
            Kind::Group { .. } => {
                ax.pos[k] = ax.start;
                ax.size[k] = 0.0;
                return;
            }
            _ => {}
        }
        let gone = self.gone(c);
        let own = ax.pre[k].unwrap_or(ax.wrap[k]);
        if let Some((t, r, ang)) = nd.circle
            && let Some(kt) = self.loc(t, ax.owner)
        {
            let center = ax.pos[kt] + ax.size[kt] / 2.0;
            let rad = ang.to_radians();
            let off = if a == 0 { r * rad.sin() } else { -r * rad.cos() };
            ax.pos[k] = center + off - own / 2.0;
            ax.size[k] = own;
            return;
        }
        if a == 1
            && let Some(b) = self.valid(nd.baseline, ax.owner)
        {
            let e = self.edge(ax, b);
            let mine = if gone { 0.0 } else { self.m.baseline(c, own) };
            ax.pos[k] = e - mine;
            ax.size[k] = own;
            return;
        }
        let s = self.valid(nd.anchors[a], ax.owner);
        let e = self.valid(nd.anchors[a + 2], ax.owner);
        let ms = match s {
            Some(an) if !gone => self.margin_for(c, a, an),
            _ => 0.0,
        };
        let me = match e {
            Some(an) if !gone => self.margin_for(c, a + 2, an),
            _ => 0.0,
        };
        match (s, e) {
            (Some(s), Some(e)) => {
                let lo = self.edge(ax, s) + ms;
                let hi = self.edge(ax, e) - me;
                let avail = hi - lo;
                let size = match ax.pre[k] {
                    Some(v) => v,
                    None => nd.clamp(a, avail.max(0.0)),
                };
                ax.pos[k] = lo + nd.bias[a] * (avail - size);
                ax.size[k] = size;
            }
            (Some(s), None) => {
                ax.pos[k] = self.edge(ax, s) + ms;
                ax.size[k] = own;
            }
            (None, Some(e)) => {
                ax.size[k] = own;
                ax.pos[k] = self.edge(ax, e) - me - own;
            }
            (None, None) => {
                ax.size[k] = own;
                ax.pos[k] = ax.start + nd.margin[a];
                if !gone {
                    self.problems.push(Problem::NoAnchors { node: c, axis: a });
                }
            }
        }
    }

    fn compute_chain(&mut self, ax: &mut Axis, u: usize) {
        let a = ax.a;
        let members = ax.members[u].clone();
        let head = ax.kids[members[0]];
        let tail = ax.kids[*members.last().unwrap()];
        let hn = self.node(head).clone();
        let tn = self.node(tail);
        let s = self.valid(hn.anchors[a], ax.owner);
        let e = self.valid(tn.anchors[a + 2], ax.owner);
        let lo = match s {
            Some(an) => self.edge(ax, an) + if self.gone(head) { 0.0 } else { self.margin_for(head, a, an) },
            None => ax.start,
        };
        let hi = match e {
            Some(an) => self.edge(ax, an) - if self.gone(tail) { 0.0 } else { self.margin_for(tail, a + 2, an) },
            None => ax.start + ax.len,
        };
        let last = members.len() - 1;
        let mut used = 0.0;
        let mut weights = Vec::new();
        let mut any_match = false;
        let mut visible = 0usize;
        for (idx, &k) in members.iter().enumerate() {
            let c = ax.kids[k];
            if self.gone(c) {
                ax.size[k] = 0.0;
                weights.push(0.0);
                continue;
            }
            visible += 1;
            let nc = self.node(c);
            if idx > 0 {
                used += nc.margin[a];
            }
            if idx < last {
                used += nc.margin[a + 2];
            }
            match ax.pre[k] {
                Some(v) => {
                    ax.size[k] = v;
                    used += v;
                    weights.push(0.0);
                }
                None => {
                    any_match = true;
                    weights.push(nc.weight[a]);
                }
            }
        }
        let remain = hi - lo - used;
        if any_match {
            let any_weight = weights.iter().any(|&w| w > 0.0);
            let mut total = 0.0;
            for (idx, &k) in members.iter().enumerate() {
                let c = ax.kids[k];
                if ax.pre[k].is_none() && !self.gone(c) {
                    if !any_weight {
                        weights[idx] = 1.0;
                    }
                    total += weights[idx];
                }
            }
            for (idx, &k) in members.iter().enumerate() {
                let c = ax.kids[k];
                if ax.pre[k].is_none() && !self.gone(c) {
                    let share = if total > 0.0 { remain.max(0.0) * weights[idx] / total } else { 0.0 };
                    ax.size[k] = self.node(c).clamp(a, share);
                }
            }
        }
        let style = hn.chain[a].unwrap_or(Chain::Spread);
        let bias = hn.bias[a];
        let (mut p, gap) = if any_match {
            (lo, 0.0)
        } else {
            match style {
                Chain::Spread if remain >= 0.0 => {
                    let g = remain / (visible + 1) as f32;
                    (lo + g, g)
                }
                Chain::SpreadInside if remain >= 0.0 && visible > 1 => (lo, remain / (visible - 1) as f32),
                _ => (lo + remain * bias, 0.0),
            }
        };
        let mut seen = 0usize;
        for (idx, &k) in members.iter().enumerate() {
            let c = ax.kids[k];
            let gone = self.gone(c);
            let nc = self.node(c);
            if idx > 0 && !gone {
                p += nc.margin[a];
            }
            ax.pos[k] = p;
            p += ax.size[k];
            if idx < last && !gone {
                p += nc.margin[a + 2];
            }
            if !gone {
                seen += 1;
                if seen < visible {
                    p += gap;
                }
            }
        }
    }
}
