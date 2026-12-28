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
    ("tela", &["titulo", "margem", "espaco", "largura", "altura", "min-largura", "min-altura", "redimensionavel"]),
    ("restricoes", &["recuo"]),
    ("camadas", &["gravidade"]),
    ("guia", &["orientacao", "pos"]),
    ("barreira", &["lado", "ids"]),
    ("grupo", &["ids", "visivel"]),
    ("fluxo", &["ids", "quebra", "espaco", "gravidade"]),
    ("coluna", &["espaco", "gravidade"]),
    ("linha", &["espaco", "gravidade"]),
    ("grade", &["colunas", "largura-rotulo", "espaco"]),
    ("painel", &["titulo", "margem", "espaco"]),
    ("rolagem", &["espaco", "direcao"]),
    ("abas", &["selecionada"]),
    ("aba", &["titulo", "espaco"]),
    ("rotulo", &["texto", "cor", "negrito", "tamanho"]),
    ("titulo", &["texto", "cor"]),
    ("pequeno", &["texto", "cor"]),
    ("paragrafo", &["texto"]),
    ("botao", &["texto", "padrao"]),
    ("campo", &["valor"]),
    ("senha", &["valor"]),
    ("busca", &["valor", "dica-vazia"]),
    ("texto", &["valor"]),
    ("caixa", &["texto", "marcado"]),
    ("opcoes", &["itens", "selecionado"]),
    ("menu", &["itens", "selecionado"]),
    ("deslizante", &["min", "max", "valor"]),
    ("lista", &["itens", "selecionado"]),
    ("progresso", &["valor"]),
    ("separador", &[]),
    ("espaco", &["tamanho"]),
];

pub const COMMON: &[&str] = &["id", "visivel", "ativo", "dica", "largura", "altura"];

pub const CONTAINERS: &[&str] = &["tela", "coluna", "linha", "grade", "painel", "rolagem", "abas", "aba", "restricoes", "camadas"];

/// Os atributos de disposição, que valem em todos os componentes (o motor `glove-layout`):
/// as âncoras num `<restricoes>`, os tamanhos, as margens e os recuos.
pub const LAYOUT: &[&str] = &[
    "topo", "baixo", "inicio", "fim", "esquerda", "direita", "base",
    "margem", "margem-h", "margem-v", "margem-topo", "margem-baixo", "margem-inicio", "margem-fim", "margem-esquerda", "margem-direita",
    "recuo", "recuo-h", "recuo-v", "recuo-topo", "recuo-baixo", "recuo-inicio", "recuo-fim", "recuo-esquerda", "recuo-direita",
    "margem-se-sumir-topo", "margem-se-sumir-baixo", "margem-se-sumir-inicio", "margem-se-sumir-fim",
    "vies-h", "vies-v", "cadeia-h", "cadeia-v", "peso", "peso-h", "peso-v", "proporcao",
    "min-largura", "max-largura", "min-altura", "max-altura", "alinhar", "circulo", "raio", "angulo",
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
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.get(k)
    }
}

impl Node {
    fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    fn yes(&self, k: &str, default: bool) -> bool {
        match self.get(k) {
            Some(v) => matches!(v, "sim" | "true" | "1" | "yes"),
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
        let text = n.get("texto").unwrap_or("");
        let fixed_w = n.num("largura");
        let label = |px: f32, bold: bool| (self.fonts.measure(text, px, bold).ceil(), (px * 1.35).ceil());
        let drawn_h = |d: f32| self.drawn.get(&i).map_or(d, |s| s.1);
        match n.tag.as_str() {
            "rotulo" => label(n.num("tamanho").unwrap_or(13.0), n.yes("negrito", false)),
            "titulo" => label(13.0, true),
            "pequeno" => label(11.0, false),
            "paragrafo" => {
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
            "botao" => ((self.fonts.measure(text, 13.0, false) + 32.0).max(70.0).ceil(), 22.0),
            "campo" | "senha" | "busca" | "menu" | "progresso" | "deslizante" => (fixed_w.unwrap_or(match n.tag.as_str() {
                "campo" | "senha" | "progresso" => 200.0,
                _ => 160.0,
            }), drawn_h(22.0)),
            "texto" | "lista" => (fixed_w.unwrap_or(max_w.min(400.0)), n.num("altura").unwrap_or(if n.tag == "texto" { 120.0 } else { 160.0 })),
            "separador" => (max_w.min(10000.0), 2.0),
            "espaco" => {
                let t = n.num("tamanho").unwrap_or(8.0);
                (t, t)
            }
            _ => self.drawn.get(&i).copied().unwrap_or((fixed_w.unwrap_or(max_w.min(200.0)), 22.0)),
        }
    }

    fn baseline(&mut self, i: usize, h: f32) -> f32 {
        let n = &self.nodes[i];
        match n.tag.as_str() {
            "rotulo" => n.num("tamanho").unwrap_or(13.0),
            "titulo" => 13.0,
            "pequeno" => 11.0,
            "paragrafo" => 12.0,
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
        };
        let root = doc.root_element();
        if root.tag_name().name() != "tela" {
            let p = doc.text_pos_at(root.range().start);
            return Err(FormError { line: p.row, col: p.col, msg: format!("a raiz é <tela>, não <{}>", root.tag_name().name()) });
        }
        form.read(&doc, root, None, src)?;
        form.rebuild();
        Ok(form)
    }

    /// Lê uma tela de um arquivo `.gform`.
    pub fn load(path: impl AsRef<Path>) -> Result<Form, FormError> {
        let src = std::fs::read_to_string(path.as_ref()).map_err(|e| FormError { line: 0, col: 0, msg: format!("{}: {e}", path.as_ref().display()) })?;
        Form::parse(&src)
    }

    fn read(&mut self, doc: &roxmltree::Document, n: roxmltree::Node, parent: Option<usize>, src: &str) -> Result<usize, FormError> {
        let tag = n.tag_name().name().to_string();
        let start = n.range().start;
        let p = doc.text_pos_at(start);
        let err = |msg: String| FormError { line: p.row, col: p.col, msg };
        let Some((_, own)) = TAGS.iter().find(|(t, _)| *t == tag) else {
            return Err(err(format!("tag desconhecida: <{tag}>")));
        };
        let mut attrs = Vec::new();
        let mut values = Vec::new();
        // O fim da tag de abertura: depois do último atributo (ou do nome), o `>`.
        let mut after = start + 1 + tag.len();
        for a in n.attributes() {
            let k = a.name();
            if !COMMON.contains(&k) && !own.contains(&k) && !LAYOUT.contains(&k) {
                return Err(err(format!("<{tag}> não tem o atributo \"{k}\"")));
            }
            attrs.push((k.to_string(), a.value().to_string()));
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
        if let Some(id) = self.nodes[idx].get("id").map(str::to_string) {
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
                if tag == "abas" && c.tag_name().name() != "aba" {
                    let q = doc.text_pos_at(c.range().start);
                    return Err(FormError { line: q.row, col: q.col, msg: "dentro de <abas> só vai <aba>".into() });
                }
                kids.push(self.read(doc, c, Some(idx), src)?);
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
            "campo" | "senha" | "busca" => State::Text(n.get("valor").unwrap_or("").to_string()),
            "texto" => State::Buf(TextBuffer::new(n.get("valor").unwrap_or(""))),
            "caixa" => State::Bool(n.yes("marcado", false)),
            "deslizante" => State::Num(n.num("valor").unwrap_or(n.num("min").unwrap_or(0.0))),
            "opcoes" | "menu" => State::Index(n.num("selecionado").map_or(0, |v| v as usize)),
            "abas" => State::Index(n.num("selecionada").map_or(0, |v| v as usize)),
            "lista" => State::Pick(n.num("selecionado").map(|v| v as usize)),
            _ => return,
        };
        self.state.insert(i, s);
    }

    /// O título da tela (`<tela titulo="…">`), para a janela.
    pub fn title(&self) -> &str {
        self.nodes.first().and_then(|n| n.get("titulo")).unwrap_or("")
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
            _ => self.nodes[i].get("texto").unwrap_or(""),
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
        match (prop, self.state.get_mut(&i)) {
            ("valor", Some(State::Text(t))) => *t = value.to_string(),
            ("valor", Some(State::Buf(b))) => *b = TextBuffer::new(value),
            ("valor", Some(State::Num(v))) => *v = value.trim().parse().unwrap_or(*v),
            ("marcado", Some(State::Bool(b))) => *b = matches!(value, "sim" | "true" | "1" | "yes"),
            ("selecionado" | "selecionada", Some(State::Index(v))) => *v = value.trim().parse().unwrap_or(*v),
            ("selecionado", Some(State::Pick(v))) => *v = value.trim().parse().ok(),
            _ => {
                let n = &mut self.nodes[i];
                match n.attrs.iter_mut().find(|(k, _)| k == prop) {
                    Some(a) => a.1 = value.to_string(),
                    None => n.attrs.push((prop.to_string(), value.to_string())),
                }
                self.rebuild();
            }
        }
        true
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
        WindowSpec { size: pair("largura", "altura"), min: pair("min-largura", "min-altura"), resizable: n.yes("redimensionavel", true) }
    }

    /// Da direita para a esquerda (a prévia de um idioma assim): o começo e o fim trocam de lado.
    pub fn set_rtl(&mut self, on: bool) {
        self.engine.rtl = on;
    }

    /// Muda o texto de um componente (o valor de um campo; o texto de um rótulo ou botão).
    pub fn set_text(&mut self, id: &str, text: &str) -> bool {
        let field = self.ids.get(id).is_some_and(|i| matches!(self.state.get(i), Some(State::Text(_) | State::Buf(_))));
        self.set(id, if field { "valor" } else { "texto" }, text)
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
        let pad = self.nodes[0].num("recuo").or(self.nodes[0].num("margem")).unwrap_or(20.0);
        self.bottom_pad = pad;
        self.layout_problems.clear();
        let (x, y) = ui.cursor();
        self.top_y = y;
        let w = ui.available_width();
        let spacing = self.nodes[0].num("espaco");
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
        match n.get("largura").map(str::trim) {
            Some("*" | "preencher") => ui.available_width(),
            Some(v) if v.ends_with('%') => v[..v.len() - 1].trim().parse::<f32>().map_or(default, |p| ui.available_width() * p / 100.0),
            Some(v) => v.parse().unwrap_or(default),
            None => default,
        }
    }

    /// A altura dada pelo motor, ou a do atributo `altura`.
    fn height(&self, n: &Node, default: f32) -> f32 {
        match self.force {
            Some((_, h)) => h,
            None => n.num("altura").unwrap_or(default),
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
        let w = fw.unwrap_or_else(|| match n.get("largura").map(str::trim) {
            Some("conteudo") => f32::NAN,
            _ => self.width(ui, n, avail),
        });
        let mut m = FormMeasure { nodes: &self.nodes, fonts: ui.fonts, drawn: &self.drawn };
        let w = if w.is_nan() { self.engine.measure(i, avail, &mut m).0.min(avail) } else { w };
        let h = match fh {
            Some(h) => h,
            None => match n.get("altura").map(str::trim) {
                Some("preencher" | "*") => (self.fill_bottom(ui) - y).max(0.0),
                Some(v) if v.parse::<f32>().is_ok() => v.parse().unwrap_or(0.0),
                Some(v) if v.ends_with('%') => v[..v.len() - 1].trim().parse::<f32>().map_or(0.0, |p| (self.fill_bottom(ui) - y).max(0.0) * p / 100.0),
                _ => self.engine.measure(i, w, &mut m).1,
            },
        };
        let sol = self.engine.solve_from(i, glove_layout::Rect::new(x, y, w, h), &mut m);
        self.layout_problems.extend(sol.problems);
        let kids = self.nodes[i].children.clone();
        for c in kids {
            let q = sol.rects[c];
            if !self.nodes[c].yes("visivel", true) || matches!(self.nodes[c].get("visivel"), Some("some" | "invisivel")) {
                continue;
            }
            if matches!(self.nodes[c].tag.as_str(), "guia" | "barreira" | "grupo" | "fluxo") {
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
                if (used.1 - r.h).abs() > 0.5 && matches!(self.nodes[c].get("altura"), None | Some("conteudo")) {
                    ui.redraw = true;
                }
            }
        }
        ui.alloc(w, h);
    }

    fn draw(&mut self, ui: &mut Ui, i: usize) {
        let force = self.pending.take();
        let n = &self.nodes[i];
        if !n.yes("visivel", true) || matches!(n.get("visivel"), Some("some" | "invisivel")) {
            return;
        }
        let saved = std::mem::replace(&mut self.force, force);
        let active = n.yes("ativo", true);
        if !active {
            ui.set_active(false);
        }
        let tip = n.get("dica").map(str::to_string);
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
        if let Some(s) = self.nodes[i].num("espaco") {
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
        let text = n.get("texto").unwrap_or("").to_string();
        match n.tag.as_str() {
            "restricoes" | "camadas" => self.engine_draw(ui, i),
            "coluna" => {
                let w = self.width(ui, n, ui.available_width());
                ui.column(w, |ui| self.children(ui, i));
            }
            "linha" => ui.horizontal(|ui| self.children(ui, i)),
            "grade" => {
                let cols = n.num("colunas").map_or(2, |v| (v as usize).max(1));
                let first = n.num("largura-rotulo");
                let kids = n.children.clone();
                let total = ui.available_width();
                let gap = 8.0;
                let rest = match first {
                    Some(f) if cols > 1 => ((total - f - gap * (cols - 1) as f32) / (cols - 1) as f32).max(0.0),
                    _ => ((total - gap * (cols - 1) as f32) / cols as f32).max(0.0),
                };
                let spacing = n.num("espaco");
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
                                if k == 0 && first.is_some() && self.nodes[c].tag == "rotulo" {
                                    let t = self.nodes[c].get("texto").unwrap_or("").to_string();
                                    ui.label_right(&t, w);
                                } else {
                                    self.draw(ui, c);
                                }
                            });
                        }
                    });
                }
            }
            "painel" => {
                let title = n.get("titulo").map(str::to_string);
                let pad = n.num("margem").unwrap_or(12.0);
                if let Some(t) = &title {
                    ui.heading(t);
                }
                let (x, y) = ui.cursor();
                let w = self.width(ui, n, ui.available_width());
                let (_, last_h) = self.sizes.get(&i).copied().unwrap_or((0.0, 0.0));
                ui.group_box(Rect::new(x, y, w, last_h + 2.0 * pad));
                let (cw, ch) = ui.area_size(Rect::new(x + pad, y + pad, w - 2.0 * pad, 0.0), |ui| self.children(ui, i));
                if (ch - last_h).abs() > 0.5 {
                    ui.redraw = true;
                }
                self.sizes.insert(i, (cw, ch));
                ui.alloc(w, ch + 2.0 * pad);
            }
            "rolagem" => {
                let (x, y) = ui.cursor();
                let w = self.width(ui, n, ui.available_width());
                let h = n.num("altura").unwrap_or(200.0);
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
            "abas" => {
                let labels: Vec<String> = n.children.iter().map(|&c| self.nodes[c].get("titulo").unwrap_or("").to_string()).collect();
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
            "aba" => self.children(ui, i),
            "rotulo" => {
                let color = n.get("cor").and_then(|c| color_of(ui, c));
                let px = n.num("tamanho");
                let bold = n.yes("negrito", false);
                if color.is_none() && px.is_none() && !bold {
                    ui.label(&text);
                } else {
                    let c = color.unwrap_or(ui.theme.text);
                    ui.label_ex(&text, px.unwrap_or(13.0), bold, c);
                }
            }
            "titulo" => match n.get("cor").and_then(|c| color_of(ui, c)) {
                Some(c) => ui.label_ex(&text, 13.0, true, c),
                None => ui.heading(&text),
            },
            "pequeno" => match n.get("cor").and_then(|c| color_of(ui, c)) {
                Some(c) => ui.label_ex(&text, 11.0, false, c),
                None => ui.small(&text),
            },
            "paragrafo" => ui.paragraph(&text),
            "botao" => {
                let default = n.yes("padrao", false);
                let clicked = match self.force {
                    Some((w, _)) => ui.button_w(&text, default, w),
                    None if default => ui.default_button(&text),
                    None => ui.button(&text),
                };
                return clicked.then_some(EventKind::Clicked);
            }
            "campo" | "senha" | "busca" => {
                let tag = n.tag.clone();
                let w = self.width(ui, n, 200.0);
                let empty = n.get("dica-vazia").unwrap_or("").to_string();
                let Some(State::Text(v)) = self.state.get_mut(&i) else { return None };
                let changed = match tag.as_str() {
                    "campo" => ui.text_field(v, w),
                    "busca" => ui.search_field(v, &empty, w),
                    _ => {
                        let r = ui.alloc(w, 22.0);
                        ui.password_field_in(r, v, false)
                    }
                };
                return changed.then_some(EventKind::Changed);
            }
            "texto" => {
                let w = self.width(ui, n, ui.available_width());
                let h = self.height(n, 120.0);
                let r = ui.alloc(w, h);
                let Some(State::Buf(b)) = self.state.get_mut(&i) else { return None };
                return ui.text_area(b, r).then_some(EventKind::Changed);
            }
            "caixa" => {
                let Some(State::Bool(v)) = self.state.get_mut(&i) else { return None };
                return ui.checkbox(v, &text).then_some(EventKind::Changed);
            }
            "opcoes" | "menu" => {
                let items: Vec<String> = n.get("itens").unwrap_or("").split('|').map(str::to_string).collect();
                let popup = n.tag == "menu";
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
            "deslizante" => {
                let (min, max) = (n.num("min").unwrap_or(0.0), n.num("max").unwrap_or(1.0));
                let w = self.width(ui, n, 160.0);
                let Some(State::Num(v)) = self.state.get_mut(&i) else { return None };
                return ui.slider(v, min, max, w).then_some(EventKind::Changed);
            }
            "lista" => {
                let items: Vec<String> = n.get("itens").unwrap_or("").split('|').filter(|s| !s.is_empty()).map(str::to_string).collect();
                let w = self.width(ui, n, ui.available_width());
                let h = self.height(n, 160.0);
                let Some(State::Pick(v)) = self.state.get_mut(&i) else { return None };
                return ui.list(v, &items, w, h).then_some(EventKind::Changed);
            }
            "progresso" => {
                let v = n.num("valor");
                let w = self.width(ui, n, 200.0);
                ui.progress(v, w);
            }
            "separador" => ui.separator(),
            "espaco" => ui.space(n.num("tamanho").unwrap_or(8.0)),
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
        "tema.acento" => Some(t.accent),
        "tema.texto" => Some(t.text),
        "tema.texto-apagado" => Some(t.text_dim),
        "tema.separador" => Some(t.separator),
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
  <caixa id="avisos" texto="Receber avisos" marcado="sim"/>
  <linha><botao id="salvar" texto="Salvar" padrao="sim"/></linha>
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
        assert_eq!(linha.tag, "linha");
        assert_eq!(&src[linha.inner_end..linha.inner_end + 8], "</linha>");
        let sep = &f.nodes()[2 + 1];
        assert_eq!(sep.tag, "separador");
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
        assert!(f.set("avisos", "marcado", "nao"));
        assert!(!f.checked("avisos"));
        assert!(f.set_text("salvar", "Gravar"));
        assert_eq!(f.text("salvar"), "Gravar");
        assert!(!f.set("nada", "texto", "x"));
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
}
