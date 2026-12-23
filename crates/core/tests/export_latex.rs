//! The LaTeX project export (`paperz_core::export::latex`).

use std::collections::BTreeMap;

use paperz_core::export::ExportLanguage;
use paperz_core::export::latex::{
    LatexNames, LatexOptions, REVIEW_MARK, UNTRANSLATED_MARK, escape, latex, pdflatex_can_typeset,
};
use paperz_core::latex::{DirSource, LatexMeta, parse_project};
use paperz_core::library::StoredTranslation;
use paperz_core::schema::{
    Block, Document, Placeholder, PlaceholderKind, Reference, SCHEMA_VERSION, Section, Source,
    SourceKind,
};
use paperz_core::translation::{TranslationOrigin, TranslationStatus};

const XE_FONTS: &str = "\\usepackage{fontspec}\n";

fn stored(text: &str, status: TranslationStatus) -> StoredTranslation {
    StoredTranslation {
        text: text.into(),
        origin: TranslationOrigin::Machine,
        model: None,
        prompt_version: None,
        mode: None,
        status,
    }
}

fn options(language: ExportLanguage) -> LatexOptions {
    LatexOptions {
        language,
        font_preamble: XE_FONTS.into(),
        names: (language != ExportLanguage::Original).then(LatexNames::vietnamese),
    }
}

fn placeholder(kind: PlaceholderKind, value: &str) -> Placeholder {
    Placeholder {
        kind,
        value: value.into(),
    }
}

fn paragraph(id: &str, text: &str) -> Block {
    Block::Paragraph {
        id: id.into(),
        text: text.into(),
        page: None,
    }
}

fn doc(kind: SourceKind, blocks: Vec<Block>, placeholders: Vec<(&str, Placeholder)>) -> Document {
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: "sha256:t".into(),
        source: Source {
            kind,
            reference: "x".into(),
        },
        title: "A & B: 100% {fun}".into(),
        authors: vec!["Ann_Lee".into(), "Bo #2".into()],
        sections: vec![Section {
            id: "s1".into(),
            heading: "Intro".into(),
            level: 1,
            blocks,
        }],
        placeholders: placeholders
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect(),
        references: vec![
            Reference {
                key: "vaswani2017".into(),
                text: "Vaswani et al. Attention is all you need & more.".into(),
            },
            Reference {
                key: "bad key".into(),
                text: "Odd.".into(),
            },
        ],
    }
}

fn all(_: &str) -> bool {
    true
}

#[test]
fn escapes_every_special_character() {
    assert_eq!(
        escape("\\ { } $ & # ^ _ % ~"),
        "\\textbackslash{} \\{ \\} \\$ \\& \\# \\textasciicircum{} \\_ \\% \\textasciitilde{}"
    );
    assert_eq!(escape("a\u{7}b\nc"), "ab\nc");
    let d = doc(SourceKind::ArxivLatex, vec![], vec![]);
    let out = latex(
        &d,
        &BTreeMap::new(),
        &options(ExportLanguage::Original),
        all,
    )
    .main_tex;
    assert!(out.contains("\\title{A \\& B: 100\\% \\{fun\\}}"));
    assert!(out.contains("\\author{Ann\\_Lee \\and Bo \\#2}"));
    assert!(
        out.contains("\\bibitem{vaswani2017} Vaswani et al. Attention is all you need \\& more.")
    );
    // A key LaTeX cannot read is replaced.
    assert!(out.contains("\\bibitem{ref-2} Odd."));
}

#[test]
fn placeholders_restore_safely() {
    let d = doc(
        SourceKind::ArxivLatex,
        vec![paragraph(
            "s1.b1",
            "See ⟦M1⟧ ⟦C1⟧ ⟦R1⟧ ⟦U1⟧ ⟦U2⟧ ⟦K1⟧ ⟦K2⟧ and 5%.",
        )],
        vec![
            ("M1", placeholder(PlaceholderKind::MathInline, "x^2_{i}")),
            (
                "C1",
                placeholder(PlaceholderKind::Citation, "\\citep[p.~3]{vaswani2017, b}"),
            ),
            ("R1", placeholder(PlaceholderKind::Ref, "\\ref{fig:a_b}")),
            ("U1", placeholder(PlaceholderKind::Url, "https://x.org/a")),
            (
                "U2",
                placeholder(PlaceholderKind::Url, "https://x.org/a_b%20c#d"),
            ),
            (
                "K1",
                placeholder(PlaceholderKind::CodeInline, "fast\\_attn"),
            ),
            ("K2", placeholder(PlaceholderKind::CodeInline, "a_b{}")),
        ],
    );
    let out = latex(
        &d,
        &BTreeMap::new(),
        &options(ExportLanguage::Original),
        all,
    )
    .main_tex;
    assert!(
        out.contains(
            "See \\(x^2_{i}\\) \\cite{vaswani2017,b} [fig:a\\_b] \\url{https://x.org/a} \
             \\texttt{https://x.org/a\\_b\\%20c\\#d} \\texttt{fast\\_attn} \\texttt{a\\_b\\{\\}} and 5\\%."
        ),
        "{out}"
    );
}

#[test]
fn markers_for_untranslated_and_review() {
    let d = doc(
        SourceKind::ArxivLatex,
        vec![
            paragraph("s1.b1", "One."),
            paragraph("s1.b2", "Two."),
            paragraph("s1.b3", "Three."),
        ],
        vec![],
    );
    let translations = BTreeMap::from([
        ("s1.h".to_owned(), stored("Mở đầu", TranslationStatus::Ok)),
        ("s1.b1".to_owned(), stored("Một.", TranslationStatus::Ok)),
        (
            "s1.b2".to_owned(),
            stored("Hai.", TranslationStatus::NeedsReview),
        ),
    ]);
    let out = latex(&d, &translations, &options(ExportLanguage::Translated), all);
    let tex = &out.main_tex;
    assert!(tex.contains("\\section{Mở đầu}"));
    assert!(tex.contains("\nMột.\n"));
    assert!(tex.contains(&format!("{REVIEW_MARK}\nHai.")));
    assert!(tex.contains(&format!("{UNTRANSLATED_MARK}\nThree.")));
    assert!(tex.contains("\\renewcommand{\\abstractname}{Tóm tắt}"));
    assert_eq!(out.untranslated, ["s1.b3"]);

    let both = latex(&d, &translations, &options(ExportLanguage::Bilingual), all).main_tex;
    assert!(both.contains("Một.\n\n{\\small\\itshape One.\\par}"));
    assert!(both.contains("\\section{Mở đầu}\n{\\small\\itshape Intro\\par}"));

    let english = latex(&d, &translations, &options(ExportLanguage::Original), all);
    assert!(!english.main_tex.contains("Một"));
    assert!(!english.main_tex.contains(UNTRANSLATED_MARK));
    assert!(english.untranslated.is_empty());
}

#[test]
fn environment_equations_stay_as_they_are() {
    let d = doc(
        SourceKind::ArxivLatex,
        vec![
            Block::Equation {
                id: "s1.b1".into(),
                latex: "a = b".into(),
                page: None,
            },
            Block::Equation {
                id: "s1.b2".into(),
                latex: "\\begin{align}a &= b\\\\ c &= d\\end{align}".into(),
                page: None,
            },
            Block::Code {
                id: "s1.b3".into(),
                lang: None,
                text: "x = 1 % y\n\\end{verbatim}".into(),
                page: None,
            },
        ],
        vec![],
    );
    let out = latex(
        &d,
        &BTreeMap::new(),
        &options(ExportLanguage::Original),
        all,
    )
    .main_tex;
    assert!(out.contains("\\[\na = b\n\\]"));
    assert!(out.contains("\n\\begin{align}a &= b\\\\ c &= d\\end{align}\n"));
    assert!(!out.contains("\\[\n\\begin{align}"));
    assert!(out.contains("\\begin{verbatim}\nx = 1 % y\n\\end {verbatim}\n\\end{verbatim}"));
}

#[test]
fn figures_get_unique_names_and_missing_ones_a_note() {
    let figure = |id: &str, asset: &str| Block::Figure {
        id: id.into(),
        caption: Some("Plot.".into()),
        asset: Some(asset.into()),
        page: None,
        labels: Vec::new(),
    };
    let d = doc(
        SourceKind::ArxivLatex,
        vec![
            figure("s1.b1", "a/plot 1.png"),
            figure("s1.b2", "b/plot 1.png"),
            figure("s1.b3", "a/plot 1.png"),
            figure("s1.b4", "c/gone.pdf"),
            figure("s1.b5", "d/old.eps"),
        ],
        vec![],
    );
    let out = latex(
        &d,
        &BTreeMap::new(),
        &options(ExportLanguage::Original),
        |a| a != "c/gone.pdf",
    );
    let files: Vec<(&str, &str)> = out
        .figures
        .iter()
        .map(|f| (f.asset.as_str(), f.file.as_str()))
        .collect();
    assert_eq!(
        files,
        [
            ("a/plot 1.png", "figures/plot-1.png"),
            ("b/plot 1.png", "figures/plot-1-2.png")
        ]
    );
    let tex = &out.main_tex;
    assert_eq!(tex.matches("{figures/plot-1.png}").count(), 2);
    assert!(tex.contains("\\fbox{\\small gone.pdf}"));
    assert!(tex.contains("\\fbox{\\small old.eps}"));
    assert!(tex.contains("\\caption{Plot.}"));
}

#[test]
fn tables_become_booktabs() {
    let d = doc(
        SourceKind::ArxivLatex,
        vec![
            Block::Table {
                id: "s1.b1".into(),
                markdown: "| a | ⟦M1⟧ |\n|---|:-:|\n| 1 & 2 | x \\| y |\n| 3 |".into(),
                caption: Some("Numbers.".into()),
                page: None,
                labels: Vec::new(),
            },
            Block::Table {
                id: "s1.b2".into(),
                markdown: "not a table".into(),
                caption: None,
                page: None,
                labels: Vec::new(),
            },
        ],
        vec![("M1", placeholder(PlaceholderKind::MathInline, "\\alpha"))],
    );
    let out = latex(
        &d,
        &BTreeMap::new(),
        &options(ExportLanguage::Original),
        all,
    )
    .main_tex;
    assert!(out.contains("\\begin{tabular}{ll}\n\\toprule\na & \\(\\alpha\\) \\\\\n\\midrule\n1 \\& 2 & x | y \\\\\n3 &  \\\\\n\\bottomrule\n\\end{tabular}}"), "{out}");
    assert!(out.contains("\\begin{verbatim}\nnot a table\n\\end{verbatim}"));
}

#[test]
fn pdf_headings_lose_their_number_and_math_its_unicode() {
    let mut d = doc(
        SourceKind::PdfBasic,
        vec![paragraph("s1.b1", "⟦M1⟧")],
        vec![("M1", placeholder(PlaceholderKind::MathInline, "α≤∑_{i}x−1"))],
    );
    let headings = [
        ("2.1 Setup", "Setup"),
        ("3. Results", "Results"),
        ("A.2 Proofs", "Proofs"),
        ("IV Discussion", "Discussion"),
        ("2024 was a year", "was a year"),
        ("Related work", "Related work"),
        ("3", "3"),
    ];
    for (heading, expected) in headings {
        if let Some(s) = d.sections.first_mut() {
            s.heading = heading.into();
        }
        let out = latex(
            &d,
            &BTreeMap::new(),
            &options(ExportLanguage::Original),
            all,
        )
        .main_tex;
        assert!(
            out.contains(&format!("\\section{{{expected}}}")),
            "{heading}: {out}"
        );
        assert!(out.contains("\\(\\alpha \\leq \\sum _{i}x-1\\)"), "{out}");
    }
}

#[test]
fn pdflatex_typesets_latin_text_only() {
    assert!(pdflatex_can_typeset("Café — “naïve” résumé"));
    assert!(!pdflatex_can_typeset("x ≤ y"));
    assert!(!pdflatex_can_typeset("Tiếng Việt"));
}

fn synthetic() -> Document {
    let root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/latex/synthetic-short"
    );
    let meta = LatexMeta {
        doc_id: "sha256:test".into(),
        source_ref: "0000.00000".into(),
    };
    parse_project(&DirSource::new(root), "main.tex", meta)
        .unwrap_or_else(|e| panic!("fixture: {e}"))
        .document
}

/// A translation of the first two translatable units of each section of `doc`.
fn some_translations(doc: &Document) -> BTreeMap<String, StoredTranslation> {
    let mut out = BTreeMap::new();
    for section in &doc.sections {
        let mut units: Vec<(String, &str)> = Vec::new();
        if let Some(h) = section.translatable_heading() {
            units.push((section.heading_id(), h));
        }
        for b in &section.blocks {
            if let Some(t) = b.translatable_text() {
                units.push((b.id().to_owned(), t));
            }
        }
        for (id, text) in units.into_iter().take(2) {
            // Keep the placeholders, so the translation restores.
            out.insert(id, stored(&format!("[VI] {text}"), TranslationStatus::Ok));
        }
    }
    out
}

#[test]
fn latex_import_snapshots() {
    let d = synthetic();
    let translations = some_translations(&d);
    for (name, language) in [
        ("latex_import_vietnamese", ExportLanguage::Translated),
        ("latex_import_bilingual", ExportLanguage::Bilingual),
        ("latex_import_english", ExportLanguage::Original),
    ] {
        let out = latex(&d, &translations, &options(language), all);
        insta::assert_snapshot!(name, out.main_tex);
    }
}

#[test]
fn pdf_import_snapshot() {
    let d = Document {
        title: "Two Columns".into(),
        authors: vec!["A. Writer".into()],
        source: Source {
            kind: SourceKind::PdfBasic,
            reference: "main.pdf".into(),
        },
        sections: vec![Section {
            id: "s1".into(),
            heading: "1 Introduction".into(),
            level: 1,
            blocks: vec![
                paragraph("s1.b1", "Results ⟦M1⟧ hold [web: ⟦U1⟧] ⟦C1⟧."),
                Block::Equation {
                    id: "s1.b2".into(),
                    latex: "\\text{x   y}".into(),
                    page: Some(1),
                },
                Block::Figure {
                    id: "s1.b3".into(),
                    caption: Some("A picture.".into()),
                    asset: Some("p1-fig1.png".into()),
                    page: Some(1),
                    labels: Vec::new(),
                },
            ],
        }],
        ..doc(
            SourceKind::PdfBasic,
            vec![],
            vec![
                (
                    "M1",
                    placeholder(PlaceholderKind::MathInline, "α ≤ \\sum_{i}"),
                ),
                (
                    "U1",
                    placeholder(PlaceholderKind::Url, "https://ex.org/a_b"),
                ),
                ("C1", placeholder(PlaceholderKind::Citation, "\\cite{1,2}")),
            ],
        )
    };
    let translations = BTreeMap::from([(
        "s1.b1".to_owned(),
        stored("Kết quả ⟦M1⟧ đúng [web: ⟦U1⟧] ⟦C1⟧.", TranslationStatus::Ok),
    )]);
    let out = latex(&d, &translations, &options(ExportLanguage::Translated), all);
    insta::assert_snapshot!("pdf_import_vietnamese", out.main_tex);
}

#[test]
fn formatting_pairs_become_commands() {
    let d = doc(
        SourceKind::ArxivLatex,
        vec![paragraph(
            "s1.b1",
            "A ⟦F1⟧bold⟦/F1⟧, ⟦F2⟧it_x⟦/F2⟧ and ⟦F3⟧under⟦/F3⟧.",
        )],
        vec![
            ("F1", placeholder(PlaceholderKind::Format, "bold")),
            ("F2", placeholder(PlaceholderKind::Format, "italic")),
            ("F3", placeholder(PlaceholderKind::Format, "underline")),
        ],
    );
    let out = latex(
        &d,
        &BTreeMap::new(),
        &options(ExportLanguage::Original),
        all,
    )
    .main_tex;
    assert!(
        out.contains("A \\textbf{bold}, \\emph{it\\_x} and \\underline{under}."),
        "{out}"
    );
}
