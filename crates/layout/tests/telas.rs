//! As telas de teste do motor: uma por linha da tabela de equivalência com o Android
//! (openspec glove-forms-studio, design.md) e as telas de referência em cada largura.

use glove_layout::build::{BuildProblem, Source, build};
use glove_layout::{Measure, Problem, Rect};

/// Uma tela lida de um XML, como a glove-ui lê o `.gform`.
struct Xml {
    tags: Vec<String>,
    attrs: Vec<Vec<(String, String)>>,
    children: Vec<Vec<usize>>,
}

impl Xml {
    fn parse(s: &str) -> Xml {
        let doc = roxmltree::Document::parse(s).unwrap();
        let mut x = Xml { tags: vec![], attrs: vec![], children: vec![] };
        x.read(doc.root_element());
        x
    }
    fn read(&mut self, n: roxmltree::Node) -> usize {
        let i = self.tags.len();
        self.tags.push(n.tag_name().name().to_string());
        self.attrs.push(n.attributes().map(|a| (a.name().to_string(), a.value().to_string())).collect());
        self.children.push(vec![]);
        for c in n.children().filter(|c| c.is_element()) {
            let k = self.read(c);
            self.children[i].push(k);
        }
        i
    }
    fn id(&self, id: &str) -> usize {
        (0..self.tags.len()).find(|&i| self.attr(i, "id") == Some(id)).unwrap_or_else(|| panic!("sem o id {id}"))
    }
}

impl Source for Xml {
    fn len(&self) -> usize {
        self.tags.len()
    }
    fn tag(&self, i: usize) -> &str {
        &self.tags[i]
    }
    fn attr(&self, i: usize, k: &str) -> Option<&str> {
        self.attrs[i].iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    fn children(&self, i: usize) -> &[usize] {
        &self.children[i]
    }
}

/// The test measure: text at 8 points a letter and 20 high (wrapping at the width given);
/// the field, the password and the search take the whole width and are 30 high; the button,
/// its text plus 32, and 30 high.
struct M<'a>(&'a Xml);

impl Measure for M<'_> {
    fn measure(&mut self, i: usize, max_w: f32) -> (f32, f32) {
        let x = self.0;
        let t = x.attr(i, "text").unwrap_or("").chars().count() as f32 * 8.0;
        match x.tag(i) {
            "field" | "password" | "search" => (max_w.min(10000.0), 30.0),
            "button" => (t + 32.0, 30.0),
            "image" => (64.0, 64.0),
            _ => {
                if t <= max_w || max_w <= 0.0 {
                    (t, 20.0)
                } else {
                    let lines = (t / max_w).ceil();
                    (max_w, 20.0 * lines)
                }
            }
        }
    }
}

fn solve(s: &str, w: f32, h: f32) -> (Xml, Vec<Rect>, Vec<Problem>) {
    let x = Xml::parse(s);
    let b = build(&x, 0);
    assert!(b.problems.is_empty(), "problemas no arquivo: {:?}", b.problems);
    let sol = b.layout.solve(w, h, &mut M(&x));
    (x, sol.rects, sol.problems)
}

fn r(x: &Xml, rects: &[Rect], id: &str) -> (f32, f32, f32, f32) {
    let q = rects[x.id(id)];
    (q.x.round(), q.y.round(), q.w.round(), q.h.round())
}

const LOGIN: &str = r#"
<screen title="Entrar" width="420" height="560" padding="0">
  <constraints padding="24" width="fill" height="fill">
    <image id="logo" src="logo.png" width="96" height="96"
            top="parent.top" left="parent.left" right="parent.right" margin-top="32"/>
    <field id="usuario" width="match"
           top="logo.bottom" left="parent.left" right="parent.right" margin-top="32"/>
    <password id="senha" width="match"
           top="usuario.bottom" left="usuario.left" right="usuario.right" margin-top="12"/>
    <button id="entrar" text="Entrar" width="match"
           bottom="parent.bottom" left="parent.left" right="parent.right"/>
  </constraints>
</screen>"#;

#[test]
fn a_tela_de_login_em_cada_largura() {
    for w in [360.0, 600.0, 840.0, 1280.0, 1920.0] {
        let h = 800.0;
        let (x, rects, problems) = solve(LOGIN, w, h);
        assert!(problems.is_empty(), "{problems:?}");
        let inner = w - 48.0;
        // O logo no meio, 32 abaixo do topo (com o recuo de 24).
        assert_eq!(r(&x, &rects, "logo"), (((w - 96.0) / 2.0).round(), 56.0, 96.0, 96.0), "logo em {w}");
        // Os campos de uma borda à outra, um embaixo do outro.
        assert_eq!(r(&x, &rects, "usuario"), (24.0, 184.0, inner, 30.0), "usuario em {w}");
        assert_eq!(r(&x, &rects, "senha"), (24.0, 226.0, inner, 30.0), "senha em {w}");
        // O botão preso embaixo.
        assert_eq!(r(&x, &rects, "entrar"), (24.0, h - 24.0 - 30.0, inner, 30.0), "entrar em {w}");
    }
}

#[test]
fn preso_embaixo_e_embaixo_de_outro() {
    let s = r#"<constraints>
        <button id="a" text="A" top="parent.top" start="parent.start"/>
        <button id="b" text="B" top="a.bottom" start="a.start" margin-top="10"/>
        <button id="c" text="C" bottom="parent.bottom" end="parent.end" margin-bottom="5" margin-end="7"/>
    </constraints>"#;
    let (x, rects, _) = solve(s, 400.0, 300.0);
    assert_eq!(r(&x, &rects, "a"), (0.0, 0.0, 40.0, 30.0));
    assert_eq!(r(&x, &rects, "b"), (0.0, 40.0, 40.0, 30.0));
    assert_eq!(r(&x, &rects, "c"), (353.0, 265.0, 40.0, 30.0));
}

#[test]
fn o_vies_entre_duas_ancoras() {
    let s = r#"<constraints>
        <button id="a" text="A" start="parent.start" end="parent.end" bias-h="0.25" top="parent.top"/>
    </constraints>"#;
    let (x, rects, _) = solve(s, 440.0, 100.0);
    assert_eq!(r(&x, &rects, "a").0, 100.0);
}

#[test]
fn as_cadeias() {
    let base = |estilo: &str| {
        format!(
            r#"<constraints>
            <button id="a" text="AA" width="50" top="parent.top" start="parent.start" end="b.start" chain-h="{estilo}"/>
            <button id="b" text="BB" width="50" top="parent.top" start="a.end" end="c.start"/>
            <button id="c" text="CC" width="50" top="parent.top" start="b.end" end="parent.end"/>
        </constraints>"#
        )
    };
    let xs = |estilo: &str| {
        let (x, rects, _) = solve(&base(estilo), 350.0, 100.0);
        ["a", "b", "c"].map(|id| r(&x, &rects, id).0)
    };
    // 200 livres: espalhada põe 50 em cada um dos 4 vãos.
    assert_eq!(xs("spread"), [50.0, 150.0, 250.0]);
    assert_eq!(xs("spread-inside"), [0.0, 150.0, 300.0]);
    assert_eq!(xs("packed"), [100.0, 150.0, 200.0]);
}

#[test]
fn a_cadeia_com_pesos() {
    let s = r#"<constraints>
        <field id="a" width="match" weight-h="1" top="parent.top" start="parent.start" end="b.start"/>
        <field id="b" width="match" weight-h="3" top="parent.top" start="a.end" end="parent.end" margin-start="20"/>
    </constraints>"#;
    let (x, rects, _) = solve(s, 420.0, 100.0);
    assert_eq!(r(&x, &rects, "a"), (0.0, 0.0, 100.0, 30.0));
    assert_eq!(r(&x, &rects, "b"), (120.0, 0.0, 300.0, 30.0));
}

#[test]
fn as_guias_e_a_barreira() {
    let s = r#"<constraints>
        <guide id="g" orientation="vertical" position="30%"/>
        <guide id="d" orientation="vertical" position="-40"/>
        <label id="nome" text="Nome" top="parent.top" start="parent.start"/>
        <label id="endereco" text="Endereço completo" top="nome.bottom" start="parent.start"/>
        <barrier id="b" side="end" ids="nome,endereco"/>
        <field id="campo" width="match" top="parent.top" start="b.end" end="d.start" margin-start="8"/>
        <button id="x" text="X" top="campo.bottom" start="g.start"/>
    </constraints>"#;
    let (x, rects, _) = solve(s, 500.0, 300.0);
    // A barreira no fim do rótulo mais largo (17 letras: 136).
    assert_eq!(r(&x, &rects, "campo"), (144.0, 0.0, 500.0 - 40.0 - 144.0, 30.0));
    assert_eq!(r(&x, &rects, "x").0, 150.0);
}

#[test]
fn some_e_a_margem_de_quando_some() {
    let s = |vis: &str| {
        format!(
            r#"<constraints>
            <button id="a" text="A" top="parent.top" start="parent.start" visible="{vis}"/>
            <button id="b" text="B" top="parent.top" start="a.end" margin-start="10" gone-margin-start="2"/>
        </constraints>"#
        )
    };
    let (x, rects, _) = solve(&s("yes"), 300.0, 100.0);
    assert_eq!(r(&x, &rects, "b").0, 50.0);
    let (x, rects, _) = solve(&s("invisible"), 300.0, 100.0);
    assert_eq!(r(&x, &rects, "b").0, 50.0);
    let (x, rects, _) = solve(&s("gone"), 300.0, 100.0);
    assert_eq!(r(&x, &rects, "b").0, 2.0);
    assert_eq!(r(&x, &rects, "a").2, 0.0);
}

#[test]
fn o_grupo_some_com_todos() {
    let s = r#"<constraints>
        <button id="a" text="A" top="parent.top" start="parent.start"/>
        <button id="b" text="B" top="a.bottom" start="parent.start"/>
        <button id="c" text="C" top="b.bottom" start="parent.start"/>
        <group ids="a,b" visible="gone"/>
    </constraints>"#;
    let (x, rects, _) = solve(s, 300.0, 300.0);
    assert_eq!(r(&x, &rects, "c").1, 0.0);
}

#[test]
fn a_proporcao_e_os_limites() {
    let s = r#"<constraints>
        <image id="v" width="match" height="match" ratio="16:9" top="parent.top" start="parent.start" end="parent.end"/>
        <field id="c" width="match" max-width="200" top="v.bottom" start="parent.start" end="parent.end"/>
        <field id="p" width="50%" top="c.bottom" start="parent.start"/>
    </constraints>"#;
    let (x, rects, _) = solve(s, 640.0, 800.0);
    assert_eq!(r(&x, &rects, "v"), (0.0, 0.0, 640.0, 360.0));
    assert_eq!(r(&x, &rects, "c"), (220.0, 360.0, 200.0, 30.0));
    assert_eq!(r(&x, &rects, "p").2, 320.0);
}

#[test]
fn o_circulo_e_a_base() {
    let s = r#"<constraints>
        <button id="centro" text="C" width="40" height="40" top="parent.top" bottom="parent.bottom" start="parent.start" end="parent.end"/>
        <button id="lua" text="L" width="20" height="20" circle="centro" radius="100" angle="90"/>
        <label id="r" text="Nome" baseline="campo.baseline" start="parent.start"/>
        <field id="campo" width="200" top="parent.top" start="r.end" margin-top="50"/>
    </constraints>"#;
    let (x, rects, _) = solve(s, 400.0, 400.0);
    assert_eq!(r(&x, &rects, "lua"), (290.0, 190.0, 20.0, 20.0));
    // A base do campo (30 de altura: 21) e a do rótulo (20: 14).
    assert_eq!(r(&x, &rects, "r").1, 57.0);
}

#[test]
fn o_ciclo_vira_aviso() {
    let s = r#"<constraints>
        <button id="a" text="A" top="b.bottom" start="parent.start"/>
        <button id="b" text="B" top="a.bottom" start="parent.start"/>
    </constraints>"#;
    let (_, _, problems) = solve(s, 300.0, 300.0);
    assert!(problems.iter().any(|p| matches!(p, Problem::Cycle { axis: 1, .. })), "{problems:?}");
}

#[test]
fn sem_ancora_vira_aviso() {
    let s = r#"<constraints><button id="a" text="A" top="parent.top"/></constraints>"#;
    let (x, rects, problems) = solve(s, 300.0, 300.0);
    assert_eq!(problems, vec![Problem::NoAnchors { node: x.id("a"), axis: 0 }]);
    assert_eq!(r(&x, &rects, "a").0, 0.0);
}

#[test]
fn os_erros_do_arquivo() {
    let x = Xml::parse(r#"<constraints><button id="a" top="z.bottom" start="parent.top" width="muito"/><button id="a"/></constraints>"#);
    let p = build(&x, 0).problems;
    assert!(p.iter().any(|p| matches!(p, BuildProblem::UnknownId { id, .. } if id == "z")), "{p:?}");
    assert!(p.iter().any(|p| matches!(p, BuildProblem::WrongAxis { attr, .. } if attr == "start")), "{p:?}");
    assert!(p.iter().any(|p| matches!(p, BuildProblem::BadValue { attr, .. } if attr == "width")), "{p:?}");
    assert!(p.iter().any(|p| matches!(p, BuildProblem::DuplicateId { .. })), "{p:?}");
}

#[test]
fn coluna_e_linha_com_peso_gravidade_e_alinhar() {
    let s = r#"<column padding="10" spacing="10">
        <button id="a" text="A" align="center-h"/>
        <field id="meio" height="match" weight="1"/>
        <row id="l" spacing="0" gravity="end" width="fill">
            <button id="ok" text="OK"/>
            <button id="cancelar" text="Não"/>
        </row>
    </column>"#;
    let (x, rects, _) = solve(s, 300.0, 400.0);
    assert_eq!(r(&x, &rects, "a"), (130.0, 10.0, 40.0, 30.0));
    // 380 de altura menos 2 × 30 e 2 × 10 de espaço.
    assert_eq!(r(&x, &rects, "meio"), (10.0, 50.0, 280.0, 300.0));
    assert_eq!(r(&x, &rects, "cancelar"), (290.0 - 56.0, 360.0, 56.0, 30.0));
    assert_eq!(r(&x, &rects, "ok"), (290.0 - 56.0 - 48.0, 360.0, 48.0, 30.0));
}

#[test]
fn camadas_e_rolagem() {
    let s = r#"<stack>
        <field id="fundo" width="fill" height="fill"/>
        <button id="fab" text="+" align="end bottom" margin="16"/>
        <scroll id="rol" width="fill" height="100" spacing="0">
            <label text="1"/><label text="2"/><label text="3"/><label text="4"/><label text="5"/><label id="ult" text="6"/>
        </scroll>
    </stack>"#;
    let (x, rects, _) = solve(s, 300.0, 200.0);
    assert_eq!(r(&x, &rects, "fundo"), (0.0, 0.0, 300.0, 200.0));
    assert_eq!(r(&x, &rects, "fab"), (300.0 - 16.0 - 40.0, 200.0 - 16.0 - 30.0, 40.0, 30.0));
    // O conteúdo passa da rolagem.
    assert_eq!(r(&x, &rects, "ult").1, 100.0);
}

#[test]
fn o_fluxo_quebra_a_linha() {
    let s = r#"<constraints>
        <flow id="f" ids="a,b,c" wrap="yes" spacing="10" width="match" top="parent.top" start="parent.start" end="parent.end"/>
        <button id="a" text="AAAAAAAA"/>
        <button id="b" text="BBBBBBBB"/>
        <button id="c" text="CCCCCCCC"/>
        <label id="depois" text="x" top="f.bottom" start="parent.start"/>
    </constraints>"#;
    let (x, rects, problems) = solve(s, 210.0, 300.0);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(r(&x, &rects, "a"), (0.0, 0.0, 96.0, 30.0));
    assert_eq!(r(&x, &rects, "b"), (106.0, 0.0, 96.0, 30.0));
    assert_eq!(r(&x, &rects, "c"), (0.0, 40.0, 96.0, 30.0));
    assert_eq!(r(&x, &rects, "depois").1, 70.0);
}

#[test]
fn da_direita_para_a_esquerda() {
    let x = Xml::parse(r#"<constraints><button id="a" text="A" top="parent.top" start="parent.start" margin-start="10"/></constraints>"#);
    let mut b = build(&x, 0);
    b.layout.rtl = true;
    let rects = b.layout.solve(300.0, 100.0, &mut M(&x)).rects;
    assert_eq!(r(&x, &rects, "a").0, 250.0);
}

#[test]
fn o_restricoes_do_tamanho_do_conteudo() {
    let s = r#"<column spacing="0">
        <constraints id="caixa" padding="5">
            <button id="a" text="AA" top="parent.top" start="parent.start" margin="10"/>
            <button id="b" text="BB" top="a.bottom" start="a.end" margin-top="4"/>
        </constraints>
        <label id="depois" text="x"/>
    </column>"#;
    let (x, rects, _) = solve(s, 400.0, 400.0);
    // 5 + 10 + 48 + 48 + 5 de largura; 5 + 10 + 30 + 4 + 30 + 5 de altura.
    assert_eq!(r(&x, &rects, "caixa").3, 84.0);
    assert_eq!(r(&x, &rects, "depois").1, 84.0);
    assert_eq!(r(&x, &rects, "b"), (63.0, 49.0, 48.0, 30.0));
}

#[test]
fn duzentos_componentes_em_menos_de_meio_ms() {
    let mut s = String::from("<constraints>");
    for i in 0..200 {
        if i == 0 {
            s.push_str(r#"<button id="c0" text="Item" top="parent.top" start="parent.start"/>"#);
        } else if i % 10 == 0 {
            s.push_str(&format!(r#"<button id="c{i}" text="Item {i}" top="c{}.bottom" start="parent.start" margin-top="4"/>"#, i - 10));
        } else {
            s.push_str(&format!(r#"<field id="c{i}" width="match" top="c{p}.top" start="c{p}.end" end="parent.end" margin-start="4"/>"#, p = i - 1));
        }
    }
    s.push_str("</constraints>");
    let x = Xml::parse(&s);
    let b = build(&x, 0);
    assert!(b.problems.is_empty());
    let mut m = M(&x);
    let _ = b.layout.solve(1280.0, 800.0, &mut m);
    let t = std::time::Instant::now();
    let runs = 50;
    for w in 0..runs {
        let _ = b.layout.solve(1280.0 + w as f32, 800.0, &mut m);
    }
    let each = t.elapsed().as_secs_f64() * 1000.0 / runs as f64;
    // Sem as otimizações (o `cargo test` comum), o limite é mais folgado; o de verdade é o release.
    let limit = if cfg!(debug_assertions) { 5.0 } else { 0.5 };
    assert!(each < limit, "{each:.3} ms por disposição");
}
