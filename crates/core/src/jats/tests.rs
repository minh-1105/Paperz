use super::*;

fn meta() -> JatsMeta {
    JatsMeta {
        doc_id: "sha256:jats".into(),
        source_ref: "PMC1".into(),
    }
}

fn ok(xml: &str) -> ParsedJats {
    parse(xml, meta()).unwrap_or_else(|e| panic!("{e}"))
}

fn paragraphs(doc: &Document) -> Vec<&str> {
    doc.sections
        .iter()
        .flat_map(|s| &s.blocks)
        .filter_map(|b| match b {
            Block::Paragraph { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn value<'a>(doc: &'a Document, id: &str) -> &'a str {
    doc.placeholders
        .get(id)
        .map_or_else(|| panic!("no placeholder {id}"), |p| p.value.as_str())
}

const ARTICLE: &str = r#"<?xml version="1.0"?>
<!DOCTYPE article PUBLIC "-//NLM//DTD JATS" "JATS.dtd">
<article xmlns:mml="http://www.w3.org/1998/Math/MathML" xmlns:xlink="http://www.w3.org/1999/xlink">
<front><article-meta>
  <title-group><article-title>Fast <italic>in vitro</italic> assays</article-title></title-group>
  <contrib-group>
    <contrib contrib-type="author"><name><surname>Nguyen</surname><given-names>An</given-names></name></contrib>
    <contrib contrib-type="author"><collab>The Lab Group</collab></contrib>
    <contrib contrib-type="editor"><name><surname>Ed</surname><given-names>It</given-names></name></contrib>
  </contrib-group>
  <abstract><sec><title>Background</title><p>Assays are slow [<xref ref-type="bibr" rid="r1">1</xref>].</p></sec>
  <sec><title>Results</title><p>We cut the time by 50%.</p></sec></abstract>
  <abstract abstract-type="graphical"><p>Picture.</p></abstract>
  <kwd-group><kwd>assay</kwd><kwd>speed</kwd></kwd-group>
</article-meta></front>
<body>
<sec><title>Introduction</title>
  <p>Earlier work [<xref ref-type="bibr" rid="r1">1</xref>–<xref ref-type="bibr" rid="r3">3</xref>, <xref ref-type="bibr" rid="r4">4</xref>] used <bold>slow</bold> methods with
  <inline-formula><alternatives><tex-math>\documentclass{article}\begin{document}$x^2$\end{document}</tex-math><mml:math><mml:msup><mml:mi>x</mml:mi><mml:mn>2</mml:mn></mml:msup></mml:math></alternatives></inline-formula>
  steps and CO<sub>2</sub> at 10<sup>−3</sup> M (see <xref ref-type="fig" rid="f1">Figure 1</xref>).<fn><p>A note.</p></fn></p>
  <sec><title>Aims</title>
    <p>Data at <ext-link ext-link-type="uri" xlink:href="https://example.org/data">our site</ext-link>, code <monospace>run.py</monospace>, and <inline-formula><mml:math><mml:mfrac><mml:mi>a</mml:mi><mml:mi>b</mml:mi></mml:mfrac></mml:math></inline-formula>.<sup><xref ref-type="bibr" rid="r2">2</xref></sup></p>
    <list list-type="order"><list-item><p>First.</p></list-item><list-item><p>Second.</p></list-item></list>
  </sec>
</sec>
<sec><title>Methods</title>
  <p>The model is <disp-formula id="e1"><label>(1)</label><tex-math>$$y = ax + b$$</tex-math></disp-formula> fitted by least squares.</p>
  <table-wrap id="t1"><label>Table 1</label><caption><title>Results.</title><p>Means.</p></caption>
    <table><thead><tr><th>Group</th><th>Mean</th></tr></thead><tbody><tr><td>A</td><td><inline-formula><tex-math>\mu</tex-math></inline-formula></td></tr></tbody></table>
    <table-wrap-foot><fn><p>SD in brackets.</p></fn></table-wrap-foot></table-wrap>
</sec>
</body>
<back>
  <ack><p>We thank everyone.</p></ack>
  <ref-list>
    <ref id="r1"><mixed-citation>Smith J. A study. <italic>J Exp</italic>. 2020;1:1–2.</mixed-citation></ref>
    <ref id="r2"><element-citation><person-group><name><surname>Le</surname><given-names>B</given-names></name></person-group><article-title>Speed</article-title><source>Nature</source><year>2021</year><volume>5</volume><fpage>10</fpage><lpage>12</lpage></element-citation></ref>
    <ref id="r3"><mixed-citation>Three.</mixed-citation></ref>
    <ref id="r4"><mixed-citation>Four.</mixed-citation></ref>
  </ref-list>
</back>
<floats-group>
  <fig id="f1"><label>Figure 1</label><caption><p>A <italic>cell</italic>.</p></caption><graphic xlink:href="fig1"/></fig>
</floats-group>
<sub-article><front-stub><title-group><article-title>Referee report</article-title></title-group></front-stub><body><p>Reviewer text.</p></body></sub-article>
</article>"#;

#[test]
fn front_matter() {
    let parsed = ok(ARTICLE);
    let doc = &parsed.document;
    assert_eq!(doc.title, "Fast in vitro assays");
    assert_eq!(doc.authors, ["An Nguyen", "The Lab Group"]);
    assert_eq!(doc.source.kind, SourceKind::Jats);
    assert_eq!(doc.source.reference, "PMC1");
    let s1 = &doc.sections[0];
    assert_eq!(s1.heading, "Abstract");
    let texts: Vec<&str> = paragraphs(doc).into_iter().take(3).collect();
    assert_eq!(
        texts,
        [
            "⟦F1⟧Background⟦/F1⟧ Assays are slow ⟦C1⟧.",
            "⟦F1⟧Results⟦/F1⟧ We cut the time by 50%.",
            "Keywords: assay; speed",
        ]
    );
    assert_eq!(value(doc, "F1"), "bold");
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
}

#[test]
fn sections_and_inline_content() {
    let doc = ok(ARTICLE).document;
    let headings: Vec<(&str, u8)> = doc
        .sections
        .iter()
        .map(|s| (s.heading.as_str(), s.level))
        .collect();
    assert_eq!(
        headings,
        [
            ("Abstract", 1),
            ("Introduction", 1),
            ("Aims", 2),
            ("Methods", 1),
            ("Acknowledgements", 1)
        ]
    );
    let p = paragraphs(&doc);
    assert_eq!(
        p[3],
        "Earlier work ⟦C2⟧ used ⟦F1⟧slow⟦/F1⟧ methods with ⟦M1⟧ steps and CO₂ at 10⁻³ M (see Figure 1)."
    );
    assert_eq!(value(&doc, "C2"), "\\cite{r1,r2,r3,r4}");
    assert_eq!(value(&doc, "M1"), "x^2");
    assert_eq!(p[4], "A note.");
    assert_eq!(p[5], "Data at our site (⟦U1⟧), code ⟦K1⟧, and ⟦M2⟧. ⟦C3⟧");
    assert_eq!(value(&doc, "U1"), "https://example.org/data");
    assert_eq!(value(&doc, "M2"), "\\frac{a}{b}");
    assert_eq!(value(&doc, "C3"), "\\cite{r2}");
    assert_eq!(p[6], "1. First.");
    assert_eq!(p[7], "2. Second.");
}

#[test]
fn floats_follow_the_paragraph_that_cites_them() {
    let parsed = ok(ARTICLE);
    let intro = &parsed.document.sections[1];
    assert!(
        matches!(
            &intro.blocks[2],
            Block::Figure { caption: Some(c), asset: Some(a), .. } if c == "A ⟦F2⟧cell⟦/F2⟧." && a == "fig1"
        ),
        "{:?}",
        intro.blocks
    );
    assert_eq!(parsed.graphics, ["fig1"]);
}

#[test]
fn equations_tables_and_back_matter() {
    let doc = ok(ARTICLE).document;
    let methods = &doc.sections[3];
    let kinds: Vec<&str> = methods
        .blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph { .. } => "p",
            Block::Equation { .. } => "eq",
            Block::Table { .. } => "table",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["p", "eq", "p", "table", "p"]);
    assert!(matches!(&methods.blocks[1], Block::Equation { latex, .. } if latex == "y = ax + b"));
    assert!(matches!(
        &methods.blocks[3],
        Block::Table { markdown, caption: Some(c), .. }
            if markdown == "| Group | Mean |\n|---|---|\n| A | $\\mu$ |" && c == "Results. Means."
    ));
    assert_eq!(doc.sections[4].blocks.len(), 1);
    assert_eq!(doc.references.len(), 4);
    assert_eq!(
        doc.references[0].text,
        "Smith J. A study. J Exp. 2020;1:1–2."
    );
    assert_eq!(
        doc.references[1].text,
        "Le B. Speed. Nature. 2021. 5:10–12."
    );
    let all = paragraphs(&doc).join(" ");
    assert!(!all.contains("Reviewer"), "sub-articles are left out");
}

#[test]
fn not_jats_or_not_xml() {
    assert!(matches!(
        parse("<html/>", meta()),
        Err(JatsError::NotJats(_))
    ));
    assert!(matches!(
        parse("<article><p></article>", meta()),
        Err(JatsError::Xml(_))
    ));
    let abstract_only = ok(
        "<article><front><article-meta><title-group><article-title>T</article-title></title-group><abstract><p>Only.</p></abstract></article-meta></front></article>",
    );
    assert_eq!(abstract_only.warnings, [JatsWarning::NoBody]);
}
