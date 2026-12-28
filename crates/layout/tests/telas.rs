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

/// A medida de teste: o texto com 8 pontos por letra e 20 de altura (quebrando na largura dada);
/// o campo, a senha e a busca ocupam a largura toda e têm 30 de altura; o botão, o texto mais
/// 32 e 30 de altura.
struct M<'a>(&'a Xml);

impl Measure for M<'_> {
    fn measure(&mut self, i: usize, max_w: f32) -> (f32, f32) {
        let x = self.0;
        let t = x.attr(i, "texto").unwrap_or("").chars().count() as f32 * 8.0;
        match x.tag(i) {
            "campo" | "senha" | "busca" => (max_w.min(10000.0), 30.0),
            "botao" => (t + 32.0, 30.0),
            "imagem" => (64.0, 64.0),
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
<tela titulo="Entrar" largura="420" altura="560" recuo="0">
  <restricoes recuo="24" largura="preencher" altura="preencher">
    <imagem id="logo" fonte="logo.png" largura="96" altura="96"
            topo="pai.topo" esquerda="pai.esquerda" direita="pai.direita" margem-topo="32"/>
    <campo id="usuario" largura="restricao"
           topo="logo.baixo" esquerda="pai.esquerda" direita="pai.direita" margem-topo="32"/>
    <senha id="senha" largura="restricao"
           topo="usuario.baixo" esquerda="usuario.esquerda" direita="usuario.direita" margem-topo="12"/>
    <botao id="entrar" texto="Entrar" largura="restricao"
           baixo="pai.baixo" esquerda="pai.esquerda" direita="pai.direita"/>
  </restricoes>
</tela>"#;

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
    let s = r#"<restricoes>
        <botao id="a" texto="A" topo="pai.topo" inicio="pai.inicio"/>
        <botao id="b" texto="B" topo="a.baixo" inicio="a.inicio" margem-topo="10"/>
        <botao id="c" texto="C" baixo="pai.baixo" fim="pai.fim" margem-baixo="5" margem-fim="7"/>
    </restricoes>"#;
    let (x, rects, _) = solve(s, 400.0, 300.0);
    assert_eq!(r(&x, &rects, "a"), (0.0, 0.0, 40.0, 30.0));
    assert_eq!(r(&x, &rects, "b"), (0.0, 40.0, 40.0, 30.0));
    assert_eq!(r(&x, &rects, "c"), (353.0, 265.0, 40.0, 30.0));
}

#[test]
fn o_vies_entre_duas_ancoras() {
    let s = r#"<restricoes>
        <botao id="a" texto="A" inicio="pai.inicio" fim="pai.fim" vies-h="0.25" topo="pai.topo"/>
    </restricoes>"#;
    let (x, rects, _) = solve(s, 440.0, 100.0);
    assert_eq!(r(&x, &rects, "a").0, 100.0);
}

#[test]
fn as_cadeias() {
    let base = |estilo: &str| {
        format!(
            r#"<restricoes>
            <botao id="a" texto="AA" largura="50" topo="pai.topo" inicio="pai.inicio" fim="b.inicio" cadeia-h="{estilo}"/>
            <botao id="b" texto="BB" largura="50" topo="pai.topo" inicio="a.fim" fim="c.inicio"/>
            <botao id="c" texto="CC" largura="50" topo="pai.topo" inicio="b.fim" fim="pai.fim"/>
        </restricoes>"#
        )
    };
    let xs = |estilo: &str| {
        let (x, rects, _) = solve(&base(estilo), 350.0, 100.0);
        ["a", "b", "c"].map(|id| r(&x, &rects, id).0)
    };
    // 200 livres: espalhada põe 50 em cada um dos 4 vãos.
    assert_eq!(xs("espalhada"), [50.0, 150.0, 250.0]);
    assert_eq!(xs("dentro"), [0.0, 150.0, 300.0]);
    assert_eq!(xs("agrupada"), [100.0, 150.0, 200.0]);
}

#[test]
fn a_cadeia_com_pesos() {
    let s = r#"<restricoes>
        <campo id="a" largura="restricao" peso-h="1" topo="pai.topo" inicio="pai.inicio" fim="b.inicio"/>
        <campo id="b" largura="restricao" peso-h="3" topo="pai.topo" inicio="a.fim" fim="pai.fim" margem-inicio="20"/>
    </restricoes>"#;
    let (x, rects, _) = solve(s, 420.0, 100.0);
    assert_eq!(r(&x, &rects, "a"), (0.0, 0.0, 100.0, 30.0));
    assert_eq!(r(&x, &rects, "b"), (120.0, 0.0, 300.0, 30.0));
}

#[test]
fn as_guias_e_a_barreira() {
    let s = r#"<restricoes>
        <guia id="g" orientacao="vertical" pos="30%"/>
        <guia id="d" orientacao="vertical" pos="-40"/>
        <rotulo id="nome" texto="Nome" topo="pai.topo" inicio="pai.inicio"/>
        <rotulo id="endereco" texto="Endereço completo" topo="nome.baixo" inicio="pai.inicio"/>
        <barreira id="b" lado="fim" ids="nome,endereco"/>
        <campo id="campo" largura="restricao" topo="pai.topo" inicio="b.fim" fim="d.inicio" margem-inicio="8"/>
        <botao id="x" texto="X" topo="campo.baixo" inicio="g.inicio"/>
    </restricoes>"#;
    let (x, rects, _) = solve(s, 500.0, 300.0);
    // A barreira no fim do rótulo mais largo (17 letras: 136).
    assert_eq!(r(&x, &rects, "campo"), (144.0, 0.0, 500.0 - 40.0 - 144.0, 30.0));
    assert_eq!(r(&x, &rects, "x").0, 150.0);
}

#[test]
fn some_e_a_margem_de_quando_some() {
    let s = |vis: &str| {
        format!(
            r#"<restricoes>
            <botao id="a" texto="A" topo="pai.topo" inicio="pai.inicio" visivel="{vis}"/>
            <botao id="b" texto="B" topo="pai.topo" inicio="a.fim" margem-inicio="10" margem-se-sumir-inicio="2"/>
        </restricoes>"#
        )
    };
    let (x, rects, _) = solve(&s("sim"), 300.0, 100.0);
    assert_eq!(r(&x, &rects, "b").0, 50.0);
    let (x, rects, _) = solve(&s("invisivel"), 300.0, 100.0);
    assert_eq!(r(&x, &rects, "b").0, 50.0);
    let (x, rects, _) = solve(&s("some"), 300.0, 100.0);
    assert_eq!(r(&x, &rects, "b").0, 2.0);
    assert_eq!(r(&x, &rects, "a").2, 0.0);
}

#[test]
fn o_grupo_some_com_todos() {
    let s = r#"<restricoes>
        <botao id="a" texto="A" topo="pai.topo" inicio="pai.inicio"/>
        <botao id="b" texto="B" topo="a.baixo" inicio="pai.inicio"/>
        <botao id="c" texto="C" topo="b.baixo" inicio="pai.inicio"/>
        <grupo ids="a,b" visivel="some"/>
    </restricoes>"#;
    let (x, rects, _) = solve(s, 300.0, 300.0);
    assert_eq!(r(&x, &rects, "c").1, 0.0);
}

#[test]
fn a_proporcao_e_os_limites() {
    let s = r#"<restricoes>
        <imagem id="v" largura="restricao" altura="restricao" proporcao="16:9" topo="pai.topo" inicio="pai.inicio" fim="pai.fim"/>
        <campo id="c" largura="restricao" max-largura="200" topo="v.baixo" inicio="pai.inicio" fim="pai.fim"/>
        <campo id="p" largura="50%" topo="c.baixo" inicio="pai.inicio"/>
    </restricoes>"#;
    let (x, rects, _) = solve(s, 640.0, 800.0);
    assert_eq!(r(&x, &rects, "v"), (0.0, 0.0, 640.0, 360.0));
    assert_eq!(r(&x, &rects, "c"), (220.0, 360.0, 200.0, 30.0));
    assert_eq!(r(&x, &rects, "p").2, 320.0);
}

#[test]
fn o_circulo_e_a_base() {
    let s = r#"<restricoes>
        <botao id="centro" texto="C" largura="40" altura="40" topo="pai.topo" baixo="pai.baixo" inicio="pai.inicio" fim="pai.fim"/>
        <botao id="lua" texto="L" largura="20" altura="20" circulo="centro" raio="100" angulo="90"/>
        <rotulo id="r" texto="Nome" base="campo.base" inicio="pai.inicio"/>
        <campo id="campo" largura="200" topo="pai.topo" inicio="r.fim" margem-topo="50"/>
    </restricoes>"#;
    let (x, rects, _) = solve(s, 400.0, 400.0);
    assert_eq!(r(&x, &rects, "lua"), (290.0, 190.0, 20.0, 20.0));
    // A base do campo (30 de altura: 21) e a do rótulo (20: 14).
    assert_eq!(r(&x, &rects, "r").1, 57.0);
}

#[test]
fn o_ciclo_vira_aviso() {
    let s = r#"<restricoes>
        <botao id="a" texto="A" topo="b.baixo" inicio="pai.inicio"/>
        <botao id="b" texto="B" topo="a.baixo" inicio="pai.inicio"/>
    </restricoes>"#;
    let (_, _, problems) = solve(s, 300.0, 300.0);
    assert!(problems.iter().any(|p| matches!(p, Problem::Cycle { axis: 1, .. })), "{problems:?}");
}

#[test]
fn sem_ancora_vira_aviso() {
    let s = r#"<restricoes><botao id="a" texto="A" topo="pai.topo"/></restricoes>"#;
    let (x, rects, problems) = solve(s, 300.0, 300.0);
    assert_eq!(problems, vec![Problem::NoAnchors { node: x.id("a"), axis: 0 }]);
    assert_eq!(r(&x, &rects, "a").0, 0.0);
}

#[test]
fn os_erros_do_arquivo() {
    let x = Xml::parse(r#"<restricoes><botao id="a" topo="z.baixo" inicio="pai.topo" largura="muito"/><botao id="a"/></restricoes>"#);
    let p = build(&x, 0).problems;
    assert!(p.iter().any(|p| matches!(p, BuildProblem::UnknownId { id, .. } if id == "z")), "{p:?}");
    assert!(p.iter().any(|p| matches!(p, BuildProblem::WrongAxis { attr, .. } if attr == "inicio")), "{p:?}");
    assert!(p.iter().any(|p| matches!(p, BuildProblem::BadValue { attr, .. } if attr == "largura")), "{p:?}");
    assert!(p.iter().any(|p| matches!(p, BuildProblem::DuplicateId { .. })), "{p:?}");
}

#[test]
fn coluna_e_linha_com_peso_gravidade_e_alinhar() {
    let s = r#"<coluna recuo="10" espaco="10">
        <botao id="a" texto="A" alinhar="centro-h"/>
        <campo id="meio" altura="restricao" peso="1"/>
        <linha id="l" espaco="0" gravidade="fim" largura="preencher">
            <botao id="ok" texto="OK"/>
            <botao id="cancelar" texto="Não"/>
        </linha>
    </coluna>"#;
    let (x, rects, _) = solve(s, 300.0, 400.0);
    assert_eq!(r(&x, &rects, "a"), (130.0, 10.0, 40.0, 30.0));
    // 380 de altura menos 2 × 30 e 2 × 10 de espaço.
    assert_eq!(r(&x, &rects, "meio"), (10.0, 50.0, 280.0, 300.0));
    assert_eq!(r(&x, &rects, "cancelar"), (290.0 - 56.0, 360.0, 56.0, 30.0));
    assert_eq!(r(&x, &rects, "ok"), (290.0 - 56.0 - 48.0, 360.0, 48.0, 30.0));
}

#[test]
fn camadas_e_rolagem() {
    let s = r#"<camadas>
        <campo id="fundo" largura="preencher" altura="preencher"/>
        <botao id="fab" texto="+" alinhar="fim baixo" margem="16"/>
        <rolagem id="rol" largura="preencher" altura="100" espaco="0">
            <rotulo texto="1"/><rotulo texto="2"/><rotulo texto="3"/><rotulo texto="4"/><rotulo texto="5"/><rotulo id="ult" texto="6"/>
        </rolagem>
    </camadas>"#;
    let (x, rects, _) = solve(s, 300.0, 200.0);
    assert_eq!(r(&x, &rects, "fundo"), (0.0, 0.0, 300.0, 200.0));
    assert_eq!(r(&x, &rects, "fab"), (300.0 - 16.0 - 40.0, 200.0 - 16.0 - 30.0, 40.0, 30.0));
    // O conteúdo passa da rolagem.
    assert_eq!(r(&x, &rects, "ult").1, 100.0);
}

#[test]
fn o_fluxo_quebra_a_linha() {
    let s = r#"<restricoes>
        <fluxo id="f" ids="a,b,c" quebra="sim" espaco="10" largura="restricao" topo="pai.topo" inicio="pai.inicio" fim="pai.fim"/>
        <botao id="a" texto="AAAAAAAA"/>
        <botao id="b" texto="BBBBBBBB"/>
        <botao id="c" texto="CCCCCCCC"/>
        <rotulo id="depois" texto="x" topo="f.baixo" inicio="pai.inicio"/>
    </restricoes>"#;
    let (x, rects, problems) = solve(s, 210.0, 300.0);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(r(&x, &rects, "a"), (0.0, 0.0, 96.0, 30.0));
    assert_eq!(r(&x, &rects, "b"), (106.0, 0.0, 96.0, 30.0));
    assert_eq!(r(&x, &rects, "c"), (0.0, 40.0, 96.0, 30.0));
    assert_eq!(r(&x, &rects, "depois").1, 70.0);
}

#[test]
fn da_direita_para_a_esquerda() {
    let x = Xml::parse(r#"<restricoes><botao id="a" texto="A" topo="pai.topo" inicio="pai.inicio" margem-inicio="10"/></restricoes>"#);
    let mut b = build(&x, 0);
    b.layout.rtl = true;
    let rects = b.layout.solve(300.0, 100.0, &mut M(&x)).rects;
    assert_eq!(r(&x, &rects, "a").0, 250.0);
}

#[test]
fn o_restricoes_do_tamanho_do_conteudo() {
    let s = r#"<coluna espaco="0">
        <restricoes id="caixa" recuo="5">
            <botao id="a" texto="AA" topo="pai.topo" inicio="pai.inicio" margem="10"/>
            <botao id="b" texto="BB" topo="a.baixo" inicio="a.fim" margem-topo="4"/>
        </restricoes>
        <rotulo id="depois" texto="x"/>
    </coluna>"#;
    let (x, rects, _) = solve(s, 400.0, 400.0);
    // 5 + 10 + 48 + 48 + 5 de largura; 5 + 10 + 30 + 4 + 30 + 5 de altura.
    assert_eq!(r(&x, &rects, "caixa").3, 84.0);
    assert_eq!(r(&x, &rects, "depois").1, 84.0);
    assert_eq!(r(&x, &rects, "b"), (63.0, 49.0, 48.0, 30.0));
}

#[test]
fn duzentos_componentes_em_menos_de_meio_ms() {
    let mut s = String::from("<restricoes>");
    for i in 0..200 {
        if i == 0 {
            s.push_str(r#"<botao id="c0" texto="Item" topo="pai.topo" inicio="pai.inicio"/>"#);
        } else if i % 10 == 0 {
            s.push_str(&format!(r#"<botao id="c{i}" texto="Item {i}" topo="c{}.baixo" inicio="pai.inicio" margem-topo="4"/>"#, i - 10));
        } else {
            s.push_str(&format!(r#"<campo id="c{i}" largura="restricao" topo="c{p}.topo" inicio="c{p}.fim" fim="pai.fim" margem-inicio="4"/>"#, p = i - 1));
        }
    }
    s.push_str("</restricoes>");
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
