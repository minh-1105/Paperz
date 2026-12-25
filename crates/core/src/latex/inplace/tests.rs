use std::collections::{BTreeMap, HashMap};

use super::*;
use crate::latex::{LatexMeta, parse_project};
use crate::translation::{TranslationOrigin, TranslationStatus};

fn ok<T, E: std::fmt::Debug>(r: Result<T, E>) -> T {
    r.unwrap_or_else(|e| panic!("{e:?}"))
}

fn project(files: &[(&str, &str)]) -> HashMap<String, String> {
    files
        .iter()
        .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
        .collect()
}

fn doc(files: &HashMap<String, String>) -> Document {
    let meta = LatexMeta {
        doc_id: "sha256:test".into(),
        source_ref: "test".into(),
    };
    ok(parse_project(files, "main.tex", meta)).document
}

/// Every unit's source text by block ID, to write translations against.
fn sources(doc: &Document) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for section in &doc.sections {
        if let Some(h) = section.translatable_heading() {
            out.insert(section.heading_id(), h.to_owned());
        }
        for block in &section.blocks {
            if let Some(t) = block.translatable_text() {
                out.insert(block.id().to_owned(), t.to_owned());
            }
        }
    }
    out
}

fn tr(text: &str) -> StoredTranslation {
    StoredTranslation {
        text: text.to_owned(),
        origin: TranslationOrigin::Machine,
        model: None,
        prompt_version: None,
        mode: None,
        status: TranslationStatus::Ok,
    }
}

/// Translations made by a rule on the source text: "VI[" + text + "]", tokens kept.
fn translate_all(doc: &Document) -> BTreeMap<String, StoredTranslation> {
    sources(doc)
        .into_iter()
        .map(|(id, text)| (id, tr(&format!("VI[{text}]"))))
        .collect()
}

fn run(
    files: &HashMap<String, String>,
    translations: &BTreeMap<String, StoredTranslation>,
    options: &InPlaceOptions,
) -> InPlace {
    let document = doc(files);
    ok(translate_in_place(
        files,
        "main.tex",
        &document,
        translations,
        options,
    ))
}

const PAPER: &str = "\\documentclass{article}\n\
\\newcommand{\\ours}{FastAttn}\n\
\\begin{document}\n\
\\title{T}\\maketitle\n\
\\section{Introduction}\\label{sec:intro}\n\
% a comment that stays\n\
We study $x^2$ with \\ours{} as in \\cite{a}.\\footnote{See \\url{https://x.org}.}\n\
% inside\n\
More text.\n\
\n\
\\begin{equation}\n\
E = mc^2 \\label{eq:1}\n\
\\end{equation}\n\
\\noindent Second paragraph, see Fig.~\\ref{fig:a}.\n\
\\begin{figure}\\centering\\includegraphics{a.png}\\caption{A plot.\\label{fig:a}}\\end{figure}\n\
\\end{document}\n";

#[test]
fn translates_units_and_keeps_everything_else() {
    let files = project(&[("main.tex", PAPER)]);
    let document = doc(&files);
    let out = run(
        &files,
        &translate_all(&document),
        &InPlaceOptions::default(),
    );
    let main = &out.files["main.tex"];
    assert!(
        main.contains("\\section{VI[Introduction]}\\label{sec:intro}"),
        "{main}"
    );
    assert!(main.contains("% a comment that stays\n"), "{main}");
    assert!(
        main.contains("VI[We study $x^2$ with FastAttn as in \\cite{a}. More text.]"),
        "{main}"
    );
    assert!(
        main.contains("\\footnote{VI[See \\url{https://x.org}.]}"),
        "{main}"
    );
    assert!(main.contains("E = mc^2 \\label{eq:1}"), "{main}");
    assert!(
        main.contains("\\noindent VI[Second paragraph, see Fig. \\ref{fig:a}.]"),
        "{main}"
    );
    assert!(
        main.contains("\\caption{VI[A plot.] \\label{fig:a}}"),
        "{main}"
    );
    assert!(main.starts_with("\\documentclass{article}\n\\newcommand{\\ours}{FastAttn}\n"));
    assert!(
        out.units.iter().all(|u| u.state == UnitState::Translated),
        "{:?}",
        out.units
    );
    assert_eq!(out.translated().len(), out.units.len());
}

#[test]
fn units_without_a_usable_translation_stay_as_written() {
    let files = project(&[("main.tex", PAPER)]);
    let document = doc(&files);
    let all = translate_all(&document);
    let ids: Vec<String> = all.keys().cloned().collect();
    let heading = ids
        .iter()
        .find(|i| i.ends_with(".h"))
        .cloned()
        .unwrap_or_default();
    let mut translations = all.clone();
    // One with a placeholder dropped, one missing, one skipped.
    let para = ids
        .iter()
        .find(|i| sources(&document)[*i].starts_with("We study"))
        .cloned()
        .unwrap_or_default();
    translations.insert(para.clone(), tr("Chúng tôi nghiên cứu."));
    translations.remove(&heading);
    let second = ids
        .iter()
        .find(|i| sources(&document)[*i].starts_with("Second"))
        .cloned()
        .unwrap_or_default();
    let options = InPlaceOptions {
        skip: [second.clone()].into(),
        ..InPlaceOptions::default()
    };
    let out = run(&files, &translations, &options);
    let main = &out.files["main.tex"];
    assert!(main.contains("\\section{Introduction}"), "{main}");
    assert!(
        main.contains("We study $x^2$ with \\ours{} as in \\cite{a}."),
        "{main}"
    );
    assert!(main.contains("\\noindent Second paragraph"), "{main}");
    let state = |id: &str| {
        out.units
            .iter()
            .find(|u| u.block_id.as_deref() == Some(id))
            .map(|u| u.state)
    };
    assert_eq!(state(&heading), Some(UnitState::NoTranslation));
    assert_eq!(state(&para), Some(UnitState::Rejected));
    assert_eq!(state(&second), Some(UnitState::Skipped));
}

#[test]
fn translation_text_is_escaped_and_placeholders_restored_where_moved() {
    let files = project(&[(
        "main.tex",
        "\\documentclass{article}\\begin{document}\nUse $a$ and $b$ here.\n\\end{document}\n",
    )]);
    let document = doc(&files);
    let (id, source) = sources(&document).into_iter().next().unwrap_or_default();
    let tokens: Vec<String> = placeholder::tokens(&source)
        .iter()
        .map(|t| t.token())
        .collect();
    let text = format!("Dùng {} rồi {} ở đây: 50% & #1_x.", tokens[1], tokens[0]);
    let out = run(
        &files,
        &[(id, tr(&text))].into(),
        &InPlaceOptions::default(),
    );
    assert!(
        out.files["main.tex"].contains("Dùng $b$ rồi $a$ ở đây: 50\\% \\& \\#1\\_x."),
        "{}",
        out.files["main.tex"]
    );
}

#[test]
fn included_files_are_rewritten_too() {
    let files = project(&[
        (
            "main.tex",
            "\\documentclass{article}\n\\begin{document}\n\\input{sec/intro}\n\\end{document}\n",
        ),
        ("sec/intro.tex", "\\section{Intro}\nHello world.\n"),
    ]);
    let document = doc(&files);
    let out = run(
        &files,
        &translate_all(&document),
        &InPlaceOptions::default(),
    );
    assert_eq!(
        out.files["sec/intro.tex"],
        "\\section{VI[Intro]}\nVI[Hello world.]\n"
    );
    assert!(!out.files.contains_key("main.tex"));
    assert!(out.units.iter().all(|u| u.file == "sec/intro.tex"));
}

#[test]
fn preamble_goes_at_the_start_and_before_the_document() {
    // `\pdfoutput=1` on the first line, as arXiv asks for: the start text must come before
    // it, or XeLaTeX stops at a pdfTeX setting it does not have.
    let files = project(&[(
        "main.tex",
        "\\pdfoutput=1\n% header\n\\documentclass{article}\n\\begin{document}\nHi.\n\\end{document}\n",
    )]);
    let options = InPlaceOptions {
        at_start: "%TOP\n".into(),
        before_document: "%PRE\n".into(),
        ..InPlaceOptions::default()
    };
    let out = run(&files, &BTreeMap::new(), &options);
    assert_eq!(
        out.files["main.tex"],
        "%TOP\n\\pdfoutput=1\n% header\n\\documentclass{article}\n%PRE\n\\begin{document}\nHi.\n\\end{document}\n"
    );
}

#[test]
fn sub_figure_captions_match_without_their_letter() {
    let files = project(&[(
        "main.tex",
        "\\documentclass{article}\\begin{document}\n\\begin{figure}\n\
         \\subfloat[Left part]{\\includegraphics{a.png}}\n\
         \\subfloat[Right part]{\\includegraphics{b.png}}\n\
         \\caption{Both.}\n\\end{figure}\n\\end{document}\n",
    )]);
    let document = doc(&files);
    let out = run(
        &files,
        &translate_all(&document),
        &InPlaceOptions::default(),
    );
    let main = &out.files["main.tex"];
    // The Document says "(a) Left part"; the translation's "(a) " is not written, LaTeX
    // numbers sub-figures itself.
    assert!(main.contains("\\subfloat[VI[(a) Left part]]"), "{main}");
    assert!(main.contains("\\caption{VI[Both.]}"), "{main}");
}

#[test]
fn sub_caption_prefix_in_the_translation_is_dropped() {
    let files = project(&[(
        "main.tex",
        "\\documentclass{article}\\begin{document}\n\\begin{figure}\n\
         \\subfloat[Left]{\\includegraphics{a.png}}\n\\end{figure}\n\\end{document}\n",
    )]);
    let document = doc(&files);
    let translations = sources(&document)
        .into_keys()
        .map(|id| (id, tr("(a) Trái")))
        .collect();
    let out = run(&files, &translations, &InPlaceOptions::default());
    assert!(
        out.files["main.tex"].contains("\\subfloat[Trái]"),
        "{}",
        out.files["main.tex"]
    );
}

#[test]
fn lists_theorems_and_abstract_are_walked() {
    let files = project(&[(
        "main.tex",
        "\\documentclass{article}\\begin{document}\n\\begin{abstract}\nShort summary.\n\\end{abstract}\n\
         \\begin{itemize}\n\\item First point.\n\\item Second point.\n\\end{itemize}\n\
         \\begin{theorem}[Main]\nAll is well.\n\\end{theorem}\n\\end{document}\n",
    )]);
    let document = doc(&files);
    let out = run(
        &files,
        &translate_all(&document),
        &InPlaceOptions::default(),
    );
    let main = &out.files["main.tex"];
    for expected in [
        "VI[Short summary.]",
        "\\item VI[First point.]",
        "\\item VI[Second point.]",
        "\\begin{theorem}[Main]\nVI[All is well.]",
    ] {
        assert!(main.contains(expected), "{expected} in {main}");
    }
}

#[test]
fn normalize_ignores_placeholder_numbers_and_spacing() {
    assert_eq!(normalize("a ⟦M12⟧  b\n⟦C3⟧"), "a ⟦M⟧ b ⟦C⟧");
    assert_eq!(sub_caption_text("(b) x"), Some("x"));
    assert_eq!(sub_caption_text("(B) x"), None);
}

#[test]
fn a_footnote_on_its_own_is_translated() {
    let files = project(&[(
        "main.tex",
        "\\documentclass{article}\\begin{document}\nText.\n\n\\footnotetext{Draft two.}\n\\end{document}\n",
    )]);
    let document = doc(&files);
    let out = run(
        &files,
        &translate_all(&document),
        &InPlaceOptions::default(),
    );
    assert!(
        out.files["main.tex"].contains("\\footnotetext{VI[Draft two.]}"),
        "{}",
        out.files["main.tex"]
    );
    assert_eq!(out.units.len(), 2);
}

#[test]
fn formatting_pairs_are_written_back_as_the_source_had_them() {
    let files = project(&[(
        "main.tex",
        "\\documentclass{article}\n\\begin{document}\n\
         We \\textbf{propose} a \\emph{fast} method, \\textit{really} fast.\n\
         \\end{document}\n",
    )]);
    let document = doc(&files);
    let (id, source) = ok(sources(&document).into_iter().next().ok_or("no unit"));
    assert_eq!(
        source,
        "We ⟦F1⟧propose⟦/F1⟧ a ⟦F2⟧fast⟦/F2⟧ method, ⟦F2⟧really⟦/F2⟧ fast."
    );
    let translations = BTreeMap::from([(
        id.clone(),
        tr("Ta ⟦F1⟧đề xuất⟦/F1⟧ cách ⟦F2⟧nhanh⟦/F2⟧, ⟦F2⟧thật⟦/F2⟧ nhanh."),
    )]);
    let out = run(&files, &translations, &InPlaceOptions::default());
    let main = &out.files["main.tex"];
    assert!(
        main.contains("Ta \\textbf{đề xuất} cách \\emph{nhanh}, \\emph{thật} nhanh."),
        "{main}"
    );

    // A pair the translation broke leaves the unit in English.
    let broken = BTreeMap::from([(
        id,
        tr("Ta ⟦F1⟧đề xuất cách ⟦F2⟧nhanh⟦/F2⟧, ⟦F2⟧thật⟦/F2⟧ nhanh."),
    )]);
    let out = run(&files, &broken, &InPlaceOptions::default());
    assert_eq!(out.units[0].state, UnitState::Rejected);
}

#[test]
fn translations_without_formatting_marks_are_written_without_formatting() {
    let files = project(&[(
        "main.tex",
        "\\documentclass{article}\n\\begin{document}\n\
         We \\textbf{propose} a method with $x$.\n\
         \\end{document}\n",
    )]);
    let mut document = doc(&files);
    // As imported before formatting was kept.
    for section in &mut document.sections {
        for block in &mut section.blocks {
            if let crate::schema::Block::Paragraph { text, .. } = block {
                *text = placeholder::without_format(text);
            }
        }
    }
    let (id, source) = ok(sources(&document).into_iter().next().ok_or("no unit"));
    assert_eq!(source, "We propose a method with ⟦M1⟧.");
    let translations = BTreeMap::from([(id, tr("Ta đề xuất cách với ⟦M1⟧."))]);
    let out = ok(translate_in_place(
        &files,
        "main.tex",
        &document,
        &translations,
        &InPlaceOptions::default(),
    ));
    assert_eq!(out.units[0].state, UnitState::Translated);
    assert!(
        out.files["main.tex"].contains("Ta đề xuất cách với $x$."),
        "{}",
        out.files["main.tex"]
    );
}

// ---------- drawings ----------

/// Every label's source text by label ID.
fn label_sources(doc: &Document) -> BTreeMap<String, String> {
    doc.sections
        .iter()
        .flat_map(|s| &s.blocks)
        .flat_map(|b| b.labels())
        .map(|l| (l.id.clone(), l.text.clone()))
        .collect()
}

/// Labels translated by the rule of [`translate_all`].
fn translate_labels(doc: &Document) -> BTreeMap<String, StoredTranslation> {
    label_sources(doc)
        .into_iter()
        .map(|(id, text)| (id, tr(&format!("VI[{text}]"))))
        .collect()
}

const DRAWING: &str = "\\documentclass{article}\n\
\\begin{document}\n\
\\begin{figure}\n\
\\begin{tikzpicture}\n\
\\node[draw] (e) {Encoder};\n\
\\draw (e) -- node[above] {state $h_t$} (d);\n\
\\node[label=below:Input tokens] {$x$};\n\
\\node {ReLU};\n\
\\begin{axis}[xlabel=Epoch, ylabel={Loss, total}, symbolic x coords={start,end},\n\
  legend entries={Ours, Baseline}]\n\
\\addplot coordinates {(start,1) (end,2)}; \\addlegendentry{Fine model}\n\
\\end{axis}\n\
\\end{tikzpicture}\n\
\\caption{Model.}\n\
\\end{figure}\n\
\\begin{forest}[Sentence [Noun phrase]]\\end{forest}\n\
\\begin{picture}(1,1)\\put(0,0){\\makebox(0,0){Light source}}\\end{picture}\n\
\\end{document}\n";

#[test]
fn drawing_words_are_rewritten_in_place() {
    let files = project(&[("main.tex", DRAWING)]);
    let document = doc(&files);
    let mut translations = translate_all(&document);
    translations.extend(translate_labels(&document));
    let out = run(&files, &translations, &InPlaceOptions::default());
    let main = &out.files["main.tex"];
    for expected in [
        "{VI[Encoder]}",
        "node[above] {VI[state $h_t$]}",
        "label=below:{VI[Input tokens]}",
        "\\node {ReLU}",
        "xlabel={VI[Epoch]}",
        "ylabel={VI[Loss, total]}",
        // Symbolic coordinates are names `\addplot` uses: never rewritten.
        "symbolic x coords={start,end}",
        "(start,1) (end,2)",
        "legend entries={{VI[Ours]}, {VI[Baseline]}}",
        "\\addlegendentry{VI[Fine model]}",
        // Coordinate names cannot be rewritten, so their translations go into the key.
        "\\caption{VI[Model.] Chữ trong hình: start: VI[start]; end: VI[end].}",
        "[{VI[Sentence]} [{VI[Noun phrase]}]]",
        "\\makebox(0,0){VI[Light source]}",
    ] {
        assert!(main.contains(expected), "{expected:?} in\n{main}");
    }
    // Every label is reported as translated, the symbolic coordinates as keyed.
    let labels: Vec<&InPlaceUnit> = out
        .units
        .iter()
        .filter(|u| u.block_id.as_deref().is_some_and(|id| id.contains(".l")))
        .collect();
    assert_eq!(labels.len(), label_sources(&document).len());
    let keyed = labels.iter().filter(|u| u.state == UnitState::Keyed);
    assert_eq!(keyed.count(), 2);
    assert_eq!(
        out.translated().len(),
        translations.len(),
        "{:?}",
        out.units
    );
    assert!(
        out.translated()
            .iter()
            .any(|id| id == &format!("{}.l1", document.sections[0].blocks[0].id()))
    );
}

#[test]
fn a_drawing_macro_call_and_acronyms_of_a_local_package_match_the_importer() {
    let files = project(&[
        (
            "main.tex",
            "\\documentclass{article}\\usepackage{style}\n\\begin{document}\n\
             \\section{S}We use \\glspl{llm}.\n\n\
             \\begin{figure}\\begin{tikzpicture}\\node {\\inputtokens{adapter color}[5][.7]};\
             \\node {Adapter};\\end{tikzpicture}\\caption{Model.}\\end{figure}\n\
             \\end{document}\n",
        ),
        ("style.sty", "\\newacronym{llm}{LLM}{Large Language Model}"),
    ]);
    let document = doc(&files);
    assert_eq!(
        label_sources(&document).into_values().collect::<Vec<_>>(),
        ["Adapter"]
    );
    let mut translations = translate_all(&document);
    translations.extend(translate_labels(&document));
    let out = run(&files, &translations, &InPlaceOptions::default());
    let main = &out.files["main.tex"];
    assert!(
        main.contains("\\inputtokens{adapter color}[5][.7]"),
        "{main}"
    );
    assert!(main.contains("{VI[Adapter]}"), "{main}");
    assert!(
        main.contains("VI[We use Large Language Models (LLMs).]"),
        "{main}"
    );
    assert_eq!(
        out.translated().len(),
        translations.len(),
        "{:?}",
        out.units
    );
}

#[test]
fn drawing_labels_can_be_skipped_and_keep_their_text_without_a_translation() {
    let files = project(&[("main.tex", DRAWING)]);
    let document = doc(&files);
    let mut translations = translate_labels(&document);
    let ids: Vec<String> = label_sources(&document).into_keys().collect();
    // The first label is skipped (a compile culprit), the second has no translation.
    let skip: std::collections::BTreeSet<String> = [ids[0].clone()].into();
    translations.remove(&ids[1]);
    let options = InPlaceOptions {
        skip,
        ..InPlaceOptions::default()
    };
    let out = run(&files, &translations, &options);
    let main = &out.files["main.tex"];
    let state = |id: &str| {
        out.units
            .iter()
            .find(|u| u.block_id.as_deref() == Some(id))
            .map(|u| u.state)
    };
    assert_eq!(state(&ids[0]), Some(UnitState::Skipped));
    assert_eq!(state(&ids[1]), Some(UnitState::NoTranslation));
    assert!(main.contains("\\node[draw] (e) {Encoder};"));
}

#[test]
fn a_label_translation_with_broken_placeholders_is_rejected() {
    let files = project(&[("main.tex", DRAWING)]);
    let document = doc(&files);
    let mut translations = translate_labels(&document);
    let (id, _) = label_sources(&document)
        .into_iter()
        .find(|(_, text)| text.starts_with("state"))
        .unwrap_or_else(|| panic!("no state label"));
    translations.insert(id.clone(), tr("trạng thái"));
    let out = run(&files, &translations, &InPlaceOptions::default());
    let unit = out
        .units
        .iter()
        .find(|u| u.block_id.as_deref() == Some(&id));
    assert_eq!(unit.map(|u| u.state), Some(UnitState::Rejected));
    assert!(out.files["main.tex"].contains("{state $h_t$}"));
}

#[test]
fn a_label_text_is_escaped() {
    let files = project(&[("main.tex", DRAWING)]);
    let document = doc(&files);
    let mut translations = BTreeMap::new();
    let (id, _) = label_sources(&document)
        .into_iter()
        .find(|(_, text)| text == "Encoder")
        .unwrap_or_else(|| panic!("no Encoder label"));
    translations.insert(id, tr("Bộ mã hoá 100% & _x_"));
    let out = run(&files, &translations, &InPlaceOptions::default());
    assert!(
        out.files["main.tex"].contains("{Bộ mã hoá 100\\% \\& \\_x\\_}"),
        "{}",
        out.files["main.tex"]
    );
}

// ---------- included figure files ----------

const FIGURE_PAPER: &str = "\\documentclass{article}\n\
\\usepackage{graphicx}\n\
\\begin{document}\n\
\\section{Results}\n\
\\begin{figure}\n\
\\centering\n\
\\includegraphics[width=0.8\\linewidth]{figs/loss}\n\
\\caption{The loss.}\n\
\\end{figure}\n\
\\end{document}\n";

type FigurePaper = (HashMap<String, String>, Document, Layout);

/// The paper above, its Document with the labels the PDF parser would read from the
/// figure file, and their layout.
fn figure_paper(options: &str) -> FigurePaper {
    use crate::layout::{Drawn, DrawnAlign, FigureFile, Region, UnitLayout};
    use crate::schema::{FigureLabel, LabelBox};
    let main = FIGURE_PAPER.replace("width=0.8\\linewidth", options);
    let files = project(&[("main.tex", &main), ("figs/loss.pdf", "%PDF-1.5")]);
    let mut document = doc(&files);
    let mut layout = Layout::default();
    for block in document.sections.iter_mut().flat_map(|s| &mut s.blocks) {
        let Block::Figure {
            id,
            asset: Some(asset),
            labels,
            ..
        } = block
        else {
            continue;
        };
        assert_eq!(asset, "figs/loss.pdf");
        layout.figures.push(FigureFile {
            block: id.clone(),
            asset: asset.clone(),
            width: 200.0,
            height: 150.0,
        });
        for (n, (text, x0, top, rotation)) in
            [("Epoch", 90.0, 135.0, 0), ("Loss value", 5.0, 40.0, 90)]
                .into_iter()
                .enumerate()
        {
            let label_id = crate::schema::label_id(id, n + 1);
            let (x1, bottom) = if rotation == 0 {
                (x0 + 25.0, top + 8.0)
            } else {
                (x0 + 8.0, top + 45.0)
            };
            let region = Region {
                page: 1,
                x0,
                top,
                x1,
                bottom,
                size: 8.0,
                indent: 0.0,
                color: None,
                lines: 1,
                bold: false,
            };
            layout.units.push(UnitLayout {
                id: label_id.clone(),
                regions: vec![region],
                label: None,
                drawn: Some(Drawn {
                    rotation,
                    align: DrawnAlign::Center,
                    before: 40.0,
                    after: 40.0,
                    in_form: n == 1,
                    in_line: false,
                }),
            });
            labels.push(FigureLabel {
                id: label_id,
                text: text.to_owned(),
                kind: LabelKind::Vector,
                bbox: Some(LabelBox {
                    page: 1,
                    x0,
                    top,
                    x1,
                    bottom,
                }),
                size: Some(8.0),
                rotation: Some(f64::from(rotation)),
                align: None,
            });
        }
    }
    assert_eq!(layout.figures.len(), 1);
    (files, document, layout)
}

fn figure_labels(document: &Document) -> Vec<String> {
    document
        .sections
        .iter()
        .flat_map(|s| &s.blocks)
        .flat_map(|b| b.labels())
        .map(|l| l.id.clone())
        .collect()
}

#[test]
fn an_included_figure_becomes_its_stripped_copy_with_the_labels_on_top() {
    let (files, document, layout) = figure_paper("width=0.8\\linewidth");
    let ids = figure_labels(&document);
    let mut translations = BTreeMap::new();
    translations.insert(ids[0].clone(), tr("Số vòng & bước"));
    translations.insert(ids[1].clone(), tr("Giá trị mất mát"));
    let options = InPlaceOptions {
        figures: layout,
        ..InPlaceOptions::default()
    };
    let out = ok(translate_in_place(
        &files,
        "main.tex",
        &document,
        &translations,
        &options,
    ));
    let main = &out.files["main.tex"];
    assert!(!main.contains("\\includegraphics[width"), "{main}");
    assert!(
        main.contains(
            "\\pzfigure{width=0.8\\linewidth}{pz-figures/figs-loss.pdf}{20000}{200.00}{150.00}{%"
        ),
        "{main}"
    );
    // Centred on the original, turned as it was, the text escaped.
    assert!(
        main.contains(
            "\\put(102.50,11.00){\\makebox(0,0){\\pzflabel{105.00}{8.00}{5.60}{Số vòng \\& bước}}}"
        ),
        "{main}"
    );
    assert!(
        main.contains("{\\rotatebox{90}{\\makebox(0,0){\\pzflabel{"),
        "{main}"
    );
    // Only the label inside a form gets a cover, before the labels.
    assert_eq!(
        main.matches("\\textcolor{white}{\\rule{").count(),
        1,
        "{main}"
    );
    assert!(main.find("\\textcolor{white}") < main.find("\\pzflabel{105"));
    assert!(main.contains("\\newcommand\\pzfigure[6]"), "{main}");
    assert!(main.find("\\newcommand\\pzfigure") < main.find("\\begin{document}"));
    // The caption is still a unit of its own.
    assert!(main.contains("\\caption{The loss.}"), "{main}");
    assert_eq!(
        out.figures,
        vec![FigureStrip {
            asset: "figs/loss.pdf".into(),
            stripped: "pz-figures/figs-loss.pdf".into(),
            regions: layout_regions(&options.figures, &ids),
        }]
    );
    let states: Vec<(Option<String>, UnitState)> = out
        .units
        .iter()
        .filter(|u| u.block_id.as_ref().is_some_and(|id| id.contains(".l")))
        .map(|u| (u.block_id.clone(), u.state))
        .collect();
    assert_eq!(
        states,
        vec![
            (Some(ids[0].clone()), UnitState::Translated),
            (Some(ids[1].clone()), UnitState::Translated),
        ]
    );
}

fn layout_regions(layout: &Layout, ids: &[String]) -> Vec<crate::layout::Region> {
    ids.iter()
        .filter_map(|id| layout.unit(id))
        .map(|u| u.regions[0].clone())
        .collect()
}

#[test]
fn figure_labels_that_are_skipped_too_long_or_untranslated_stay_on_the_figure() {
    let (files, document, layout) = figure_paper("width=0.8\\linewidth");
    let ids = figure_labels(&document);
    let mut translations = BTreeMap::new();
    translations.insert(ids[0].clone(), tr(&"rất dài ".repeat(30)));
    let options = InPlaceOptions {
        figures: layout.clone(),
        ..InPlaceOptions::default()
    };
    let out = ok(translate_in_place(
        &files,
        "main.tex",
        &document,
        &translations,
        &options,
    ));
    assert!(
        !out.files
            .get("main.tex")
            .is_some_and(|m| m.contains("\\pzfigure"))
    );
    assert!(out.figures.is_empty());
    let state = |out: &InPlace, id: &str| {
        out.units
            .iter()
            .find(|u| u.block_id.as_deref() == Some(id))
            .map(|u| u.state)
    };
    assert_eq!(state(&out, &ids[0]), Some(UnitState::NoRoom));
    assert_eq!(state(&out, &ids[1]), Some(UnitState::NoTranslation));

    translations.insert(ids[0].clone(), tr("Số vòng"));
    translations.insert(ids[1].clone(), tr("Mất mát"));
    let options = InPlaceOptions {
        figures: layout,
        skip: [ids[1].clone()].into_iter().collect(),
        ..InPlaceOptions::default()
    };
    let out = ok(translate_in_place(
        &files,
        "main.tex",
        &document,
        &translations,
        &options,
    ));
    assert_eq!(state(&out, &ids[1]), Some(UnitState::Skipped));
    assert_eq!(out.figures.len(), 1);
    // Only the translated label is taken off the copy.
    assert_eq!(out.figures[0].regions.len(), 1);
    assert!(!out.files["main.tex"].contains("Mất mát"));
}

#[test]
fn a_turned_or_trimmed_figure_keeps_its_words() {
    for options in [
        "angle=90,width=3cm",
        "trim=1 2 3 4,clip",
        "width=3cm,height=2cm",
    ] {
        let (files, document, layout) = figure_paper(options);
        let ids = figure_labels(&document);
        let translations: BTreeMap<_, _> = ids.iter().map(|id| (id.clone(), tr("Chữ"))).collect();
        let options = InPlaceOptions {
            figures: layout,
            ..InPlaceOptions::default()
        };
        let out = ok(translate_in_place(
            &files,
            "main.tex",
            &document,
            &translations,
            &options,
        ));
        assert!(out.figures.is_empty());
        assert!(
            !out.files
                .get("main.tex")
                .is_some_and(|m| m.contains("\\pzfigure"))
        );
    }
}

#[test]
fn without_a_figure_layout_the_figure_stays() {
    let (files, document, _) = figure_paper("width=0.8\\linewidth");
    let translations: BTreeMap<_, _> = figure_labels(&document)
        .into_iter()
        .map(|id| (id, tr("Chữ")))
        .collect();
    let out = ok(translate_in_place(
        &files,
        "main.tex",
        &document,
        &translations,
        &InPlaceOptions::default(),
    ));
    assert!(out.figures.is_empty());
    assert!(out.units.iter().all(|u| u.state != UnitState::Translated));
}

// ---------- the key after the caption ----------

fn run_figure(
    (files, document, layout): &FigurePaper,
    translations: &BTreeMap<String, StoredTranslation>,
    labels: LabelMode,
) -> InPlace {
    let options = InPlaceOptions {
        figures: layout.clone(),
        labels,
        ..InPlaceOptions::default()
    };
    ok(translate_in_place(
        files,
        "main.tex",
        document,
        translations,
        &options,
    ))
}

fn label_states(out: &InPlace) -> Vec<UnitState> {
    out.units
        .iter()
        .filter(|u| u.block_id.as_ref().is_some_and(|id| id.contains(".l")))
        .map(|u| u.state)
        .collect()
}

/// The figure paper with its caption and both labels translated.
fn translated_figure(
    options: &str,
    epoch: &str,
) -> (FigurePaper, BTreeMap<String, StoredTranslation>) {
    let paper = figure_paper(options);
    let ids = figure_labels(&paper.1);
    let translations = [
        (ids[0].clone(), tr(epoch)),
        (ids[1].clone(), tr("Mất mát")),
        (ids[0].trim_end_matches(".l1").to_owned(), tr("Hàm mất mát")),
    ]
    .into();
    (paper, translations)
}

#[test]
fn a_label_without_room_goes_into_the_key() {
    let long = "rất dài ".repeat(30);
    let (paper, translations) = translated_figure("width=3cm", &long);
    let out = run_figure(&paper, &translations, LabelMode::Place);
    let main = &out.files["main.tex"];
    let key = format!(
        "\\caption{{Hàm mất mát. Chữ trong hình: Epoch: {}.}}",
        long.trim()
    );
    assert!(main.contains(&key), "{main}");
    assert_eq!(
        label_states(&out),
        [UnitState::Keyed, UnitState::Translated]
    );
    assert_eq!(out.figures[0].regions.len(), 1);
}

#[test]
fn a_turned_figure_has_its_labels_in_the_key() {
    let (paper, translations) = translated_figure("angle=90,width=3cm", "Vòng");
    let out = run_figure(&paper, &translations, LabelMode::Place);
    let main = &out.files["main.tex"];
    assert!(
        main.contains("Chữ trong hình: Epoch: Vòng; Loss value: Mất mát.}"),
        "{main}"
    );
    assert!(main.contains("\\includegraphics[angle=90,width=3cm]"));
    assert!(out.figures.is_empty());
}

#[test]
fn label_modes_for_included_figures_and_drawings() {
    let (paper, translations) = translated_figure("width=3cm", "Vòng");
    let out = run_figure(&paper, &translations, LabelMode::KeyOnly);
    let main = &out.files["main.tex"];
    assert!(main.contains("\\includegraphics[width=3cm]"), "{main}");
    assert!(main.contains("Chữ trong hình: Epoch: Vòng; Loss value: Mất mát.}"));
    assert_eq!(label_states(&out), [UnitState::Keyed; 2]);
    assert!(out.figures.is_empty());

    let out = run_figure(&paper, &translations, LabelMode::Keep);
    let main = &out.files["main.tex"];
    assert!(main.contains("\\caption{Hàm mất mát}"), "{main}");
    assert_eq!(label_states(&out), [UnitState::Kept; 2]);

    let files = project(&[("main.tex", DRAWING)]);
    let document = doc(&files);
    let mut translations = translate_all(&document);
    translations.extend(translate_labels(&document));
    let options = |labels| InPlaceOptions {
        labels,
        ..InPlaceOptions::default()
    };
    let main = &run(&files, &translations, &options(LabelMode::KeyOnly)).files["main.tex"];
    assert!(main.contains("(e) {Encoder}"), "{main}");
    assert!(
        main.contains(
            "Chữ trong hình: Encoder: VI[Encoder]; state \\(h_t\\): VI[state \\(h_t\\)]; "
        ),
        "{main}"
    );
    let main = &run(&files, &translations, &options(LabelMode::Keep)).files["main.tex"];
    assert!(main.contains("(e) {Encoder}") && !main.contains("Chữ trong hình"));
}

#[test]
fn without_a_translated_caption_there_is_no_key() {
    let (paper, mut translations) = translated_figure("width=3cm", "Vòng");
    translations.retain(|id, _| id.contains(".l"));
    let out = run_figure(&paper, &translations, LabelMode::KeyOnly);
    assert_eq!(label_states(&out), [UnitState::Kept; 2]);
    assert!(out.translated().is_empty());
}

#[test]
fn a_label_you_keep_stays_in_every_mode() {
    let (paper, mut translations) = translated_figure("width=3cm", "Vòng");
    let first = figure_labels(&paper.1)[0].clone();
    let mut own = tr("Epoch");
    own.origin = crate::translation::TranslationOrigin::Human;
    translations.insert(first, own);
    for (mode, other) in [
        (LabelMode::Place, UnitState::Translated),
        (LabelMode::KeyOnly, UnitState::Keyed),
    ] {
        let out = run_figure(&paper, &translations, mode);
        assert_eq!(label_states(&out), [UnitState::Kept, other]);
        assert!(!out.files["main.tex"].contains("Epoch"));
    }
}
