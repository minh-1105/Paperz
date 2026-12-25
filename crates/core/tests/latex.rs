use std::collections::{BTreeSet, HashMap};

use paperz_core::latex::{
    DirSource, LatexError, LatexImport, LatexMeta, LatexWarning, parse_project, parse_str,
};
use paperz_core::placeholder::{restore, tokens};
use paperz_core::schema::{Block, Document, LabelKind, PlaceholderKind};

fn meta() -> LatexMeta {
    LatexMeta {
        doc_id: "sha256:test".into(),
        source_ref: "0000.00000".into(),
    }
}

fn parse(body: &str) -> LatexImport {
    let tex = format!(
        "\\documentclass{{article}}\n\\title{{T}}\n\\begin{{document}}\n{body}\n\\end{{document}}\n"
    );
    parse_str(&tex, meta()).unwrap_or_else(|e| panic!("parse: {e}"))
}

fn blocks(doc: &Document) -> Vec<&Block> {
    doc.sections.iter().flat_map(|s| &s.blocks).collect()
}

fn paragraphs(doc: &Document) -> Vec<&str> {
    blocks(doc)
        .into_iter()
        .filter_map(|b| match b {
            Block::Paragraph { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn value<'a>(doc: &'a Document, token: &str) -> &'a str {
    let key = token.trim_matches(['⟦', '⟧']);
    &doc.placeholders[key].value
}

fn fixture_project(name: &str) -> LatexImport {
    let root = format!(
        "{}/../../tests/fixtures/latex/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    parse_project(&DirSource::new(root), "main.tex", meta())
        .unwrap_or_else(|e| panic!("fixture {name}: {e}"))
}

fn fixture() -> LatexImport {
    fixture_project("synthetic-short")
}

// ---------- fixture ----------

#[test]
fn fixture_snapshot() {
    let import = fixture();
    insta::assert_json_snapshot!("synthetic_short_document", import.document);
    insta::assert_json_snapshot!("synthetic_short_warnings", import.warnings);
}

/// A real paper (CC-BY, see SOURCES.md): several files, apacite citations.
#[test]
fn real_paper_snapshot() {
    let import = fixture_project("arxiv-2406.02449");
    insta::assert_json_snapshot!("arxiv_2406_02449_document", import.document);
    insta::assert_json_snapshot!("arxiv_2406_02449_warnings", import.warnings);
}

#[test]
fn drawings_fixture_snapshot() {
    let import = fixture_project("synthetic-drawings");
    insta::assert_json_snapshot!("synthetic_drawings_document", import.document);
    insta::assert_json_snapshot!("synthetic_drawings_warnings", import.warnings);
}

#[test]
fn fixture_placeholders_are_consistent() {
    let doc = fixture().document;
    let mut used = BTreeSet::new();
    let texts = doc
        .sections
        .iter()
        .map(|s| s.heading.clone())
        .chain(
            blocks(&doc)
                .into_iter()
                .filter_map(|b| b.translatable_text().map(str::to_owned)),
        )
        .chain(
            blocks(&doc)
                .into_iter()
                .flat_map(|b| b.labels().iter().map(|l| l.text.clone())),
        );
    for text in texts {
        for id in tokens(&text) {
            used.insert(id.to_string());
        }
        // Every token can be restored, and no damaged token is produced.
        restore(&text, &doc.placeholders).unwrap_or_else(|e| panic!("{text:?}: {e}"));
    }
    let defined: BTreeSet<String> = doc.placeholders.keys().cloned().collect();
    assert_eq!(
        used, defined,
        "every placeholder is used and every used one is defined"
    );
}

#[test]
fn fixture_has_expected_structure() {
    let doc = fixture().document;
    assert_eq!(doc.title, "FastAttn: Linear-Time Attention");
    assert_eq!(doc.authors, ["Ada Example", "Alan Sample"]);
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
            ("Method", 1),
            ("Experiments", 1),
            ("Implementation", 2),
            ("Acknowledgments", 1),
        ]
    );
    assert_eq!(doc.references.len(), 1);
    assert_eq!(doc.references[0].key, "vaswani2017");
    assert!(
        !paragraphs(&doc)
            .iter()
            .any(|p| p.contains("cut from the paper")),
        "\\iffalse block must be removed"
    );
}

// ---------- structure ----------

#[test]
fn paragraphs_are_split_on_blank_lines() {
    let doc = parse("First line\ncontinues.\n\n  \nSecond.").document;
    assert_eq!(paragraphs(&doc), ["First line continues.", "Second."]);
}

#[test]
fn text_before_first_section_gets_untitled_section() {
    let doc = parse("Preface.\n\\section{One}\nBody.").document;
    assert_eq!(doc.sections[0].heading, "");
    assert_eq!(doc.sections[1].heading, "One");
    assert_eq!(doc.sections[1].blocks[0].id(), "s2.b1");
}

#[test]
fn block_ids_are_stable_and_sequential() {
    let doc = parse("\\section{A}\nx\n\ny\n\\section{B}\nz").document;
    let ids: Vec<&str> = blocks(&doc).iter().map(|b| b.id()).collect();
    assert_eq!(ids, ["s1.b1", "s1.b2", "s2.b1"]);
}

#[test]
fn section_levels() {
    let doc = parse("\\section{A}\\subsection{B}\\subsubsection*{C}\\paragraph{D} text").document;
    let levels: Vec<u8> = doc.sections.iter().map(|s| s.level).collect();
    assert_eq!(levels, [1, 2, 3, 4]);
}

#[test]
fn comments_do_not_split_paragraphs() {
    let doc = parse("one\n% a comment line\ntwo 50\\% done").document;
    assert_eq!(paragraphs(&doc), ["one two 50% done"]);
}

// ---------- placeholders ----------

#[test]
fn inline_math_becomes_placeholder() {
    let doc = parse("Cost $\\mathcal{O}(n)$ and \\(x^2\\).").document;
    let p = paragraphs(&doc)[0];
    assert_eq!(p, "Cost ⟦M1⟧ and ⟦M2⟧.");
    assert_eq!(value(&doc, "M1"), "\\mathcal{O}(n)");
    assert_eq!(value(&doc, "M2"), "x^2");
}

#[test]
fn citations_and_refs_become_placeholders() {
    let doc = parse("See~\\citep[p.~3]{a,b} and Fig.~\\ref{f} and \\cite{a,b}.").document;
    assert_eq!(paragraphs(&doc)[0], "See ⟦C1⟧ and Fig. ⟦R1⟧ and ⟦C2⟧.");
    assert_eq!(value(&doc, "C1"), "\\citep[p.~3]{a,b}");
    assert_eq!(doc.placeholders["R1"].kind, PlaceholderKind::Ref);
}

#[test]
fn repeated_citation_reuses_placeholder() {
    let doc = parse("\\cite{a} then \\cite{a}.").document;
    assert_eq!(paragraphs(&doc)[0], "⟦C1⟧ then ⟦C1⟧.");
}

#[test]
fn urls_and_code() {
    let doc = parse("At \\url{https://x.org}, \\href{https://y.org}{our site}, \\texttt{f\\_x} and \\verb|a%b|.").document;
    assert_eq!(
        paragraphs(&doc)[0],
        "At ⟦U1⟧, our site (⟦U2⟧), ⟦K1⟧ and ⟦K2⟧."
    );
    assert_eq!(value(&doc, "U2"), "https://y.org");
    assert_eq!(value(&doc, "K2"), "a%b");
}

// ---------- text cleanup ----------

#[test]
fn bold_italic_and_underline_become_pairs_of_marks() {
    let doc = parse(
        "A \\textbf{bold} and \\emph{\\textit{nested} } word, \\underline{under}. \\textit{Again}.",
    )
    .document;
    assert_eq!(
        paragraphs(&doc)[0],
        "A ⟦F1⟧bold⟦/F1⟧ and ⟦F2⟧⟦F2⟧nested⟦/F2⟧⟦/F2⟧ word, ⟦F3⟧under⟦/F3⟧. ⟦F2⟧Again⟦/F2⟧."
    );
    assert_eq!(value(&doc, "F1"), "bold");
    assert_eq!(value(&doc, "F2"), "italic");
    assert_eq!(value(&doc, "F3"), "underline");
}

#[test]
fn formatting_without_words_or_of_other_kinds_is_dropped() {
    let doc =
        parse("A \\textbf{$x$} and \\textsc{small} \\emph{} \\textbf{\\cite{a}} word.").document;
    assert_eq!(paragraphs(&doc)[0], "A ⟦M1⟧ and small ⟦C1⟧ word.");
}

#[test]
fn special_characters_and_quotes() {
    let doc = parse("``Quoted'' --- 1--2 \\& 5\\% \\$3 a~b.").document;
    assert_eq!(paragraphs(&doc)[0], "“Quoted” — 1–2 & 5% $3 a b.");
}

#[test]
fn accents_are_composed() {
    let doc = parse("Jos\\'e, Bj\\\"{o}rn, Fran\\c{c}ois, \\v{S}koda.").document;
    assert_eq!(paragraphs(&doc)[0], "José, Björn, François, Škoda.");
}

#[test]
fn simple_macros_are_expanded() {
    let tex = "\\newcommand{\\ours}{FastAttn}\n\\def\\etal{et al.}\n\\newcommand{\\f}[1]{#1}\n\\begin{document}\n\\ours{} by Smith \\etal\\ works.\n\\end{document}";
    let import = parse_str(tex, meta()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        paragraphs(&import.document)[0],
        "FastAttn by Smith et al. works."
    );
}

#[test]
fn footnotes_become_following_paragraphs() {
    let doc = parse("Main text.\\footnote{A note with $x$.} More.").document;
    assert_eq!(paragraphs(&doc), ["Main text. More.", "A note with ⟦M1⟧."]);
}

#[test]
fn skips_are_dropped_with_their_length() {
    let doc = parse(
        "\\newcommand{\\parhead}[1]{\\noindent {\\bfseries #1.}\\hskip 0.9em plus 0.3em minus 0.3em}\n\
         \\parhead{Models} Text here.\n\n\
         A\\hskip-2pt B\\kern .5\\linewidth C\\hskip 1cm plus 1fil D \\hskip plus E.",
    )
    .document;
    assert_eq!(paragraphs(&doc), ["Models. Text here.", "A B C D plus E."]);
}

#[test]
fn labels_are_dropped() {
    let doc = parse("\\section{Intro}\\label{sec:intro}\nText\\label{x}.").document;
    assert_eq!(paragraphs(&doc), ["Text."]);
}

#[test]
fn unknown_commands_are_reported() {
    let import = parse("Hello \\weird{world}.");
    assert_eq!(paragraphs(&import.document)[0], "Hello world.");
    assert!(import.warnings.contains(&LatexWarning::UnknownCommands {
        names: vec!["weird".into()]
    }));
}

// ---------- blocks ----------

#[test]
fn display_math_forms() {
    let doc = parse(
        "a\n\\[ x = 1 \\]\nb $$y=2$$ c\n\\begin{equation}\\label{e} z=3 \\end{equation}\n\\begin{align*} a&=b \\end{align*}",
    )
    .document;
    let eqs: Vec<&str> = blocks(&doc)
        .into_iter()
        .filter_map(|b| match b {
            Block::Equation { latex, .. } => Some(latex.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        eqs,
        ["x = 1", "y=2", "z=3", "\\begin{align*} a&=b \\end{align*}"]
    );
    assert_eq!(paragraphs(&doc), ["a", "b", "c"]);
}

#[test]
fn figure_with_caption_and_asset() {
    let doc = parse(
        "\\begin{figure*}[t]\\centering\\includegraphics[width=\\linewidth]{img/a.png}\\caption[Short]{Cost of $n$.\\label{f}}\\end{figure*}",
    )
    .document;
    assert_eq!(
        blocks(&doc)[0],
        &Block::Figure {
            id: "s1.b1".into(),
            caption: Some("Cost of ⟦M1⟧.".into()),
            asset: Some("img/a.png".into()),
            page: None,
            labels: Vec::new(),
        }
    );
}

fn figure(caption: Option<&str>, asset: Option<&str>) -> (Option<String>, Option<String>) {
    (caption.map(Into::into), asset.map(Into::into))
}

fn figures(doc: &Document) -> Vec<(Option<String>, Option<String>)> {
    blocks(doc)
        .into_iter()
        .filter_map(|b| match b {
            Block::Figure { caption, asset, .. } => Some((caption.clone(), asset.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn figure_with_several_images_becomes_one_block_per_image() {
    let doc = parse(
        "\\begin{figure}\\includegraphics{a.png}\\hfill\\includegraphics[width=3cm]{b.png}\\caption{Both.}\\end{figure}",
    )
    .document;
    assert_eq!(
        figures(&doc),
        [
            figure(None, Some("a.png")),
            figure(Some("Both."), Some("b.png"))
        ]
    );
    let ids: Vec<&str> = blocks(&doc).iter().map(|b| b.id()).collect();
    assert_eq!(ids, ["s1.b1", "s1.b2"]);
}

#[test]
fn subfigures_keep_their_own_captions() {
    let doc = parse(concat!(
        "\\begin{figure}\\centering\n",
        "\\begin{subfigure}[b]{0.4\\linewidth}\\includegraphics{a.pdf}\\caption{Loss $L$.}\\label{fa}\\end{subfigure}\n",
        "\\begin{subfigure}[b]{0.4\\linewidth}\\includegraphics{b.pdf}\\caption{Accuracy.}\\end{subfigure}\n",
        "\\caption{Training curves.}\\label{f}\n",
        "\\end{figure}\n\n",
        "\\begin{figure}\\subfloat[Left]{\\includegraphics{c.png}}\\subfloat{\\includegraphics{d.png}}",
        "\\subcaptionbox{Right\\label{x}}[3cm]{\\includegraphics{e.png}}\\caption{Main.}\\end{figure}\n\n",
        "\\begin{figure}\\begin{minipage}{.5\\linewidth}\\includegraphics{f.png}\\end{minipage}\\caption{Only main.}\\end{figure}",
    ))
    .document;
    assert_eq!(
        figures(&doc),
        [
            figure(Some("(a) Loss ⟦M1⟧."), Some("a.pdf")),
            figure(Some("(b) Accuracy."), Some("b.pdf")),
            figure(Some("Training curves."), None),
            figure(Some("(a) Left"), Some("c.png")),
            figure(None, Some("d.png")),
            figure(Some("(b) Right"), Some("e.png")),
            figure(Some("Main."), None),
            figure(Some("Only main."), Some("f.png")),
        ]
    );
}

#[test]
fn drawn_subfigures_keep_their_captions() {
    let doc = parse(concat!(
        "\\begin{figure}",
        "\\begin{subfigure}{3cm}\\begin{tikzpicture}\\node {x};\\end{tikzpicture}\\caption{Encoder.}\\end{subfigure}",
        "\\begin{subfigure}{3cm}\\input{missing}\\caption{Decoder.}\\end{subfigure}",
        "\\caption{Model.}\\end{figure}\n\n",
        "\\begin{figure}\\subfloat[Left]{\\begin{tikzpicture}\\end{tikzpicture}}",
        "\\subcaptionbox{Right}{\\includegraphics{b.png}}\\caption{Mixed.}\\end{figure}",
    ))
    .document;
    assert_eq!(
        figures(&doc),
        [
            figure(Some("(a) Encoder."), None),
            figure(Some("(b) Decoder."), None),
            figure(Some("Model."), None),
            figure(Some("(a) Left"), None),
            figure(Some("(b) Right"), Some("b.png")),
            figure(Some("Mixed."), None),
        ]
    );
}

#[test]
fn minipage_holding_only_the_caption_is_the_figure_caption() {
    let doc = parse(concat!(
        "\\begin{figure}\\begin{minipage}{3cm}\\includegraphics{a.png}\\end{minipage}",
        "\\begin{minipage}{3cm}\\caption{Beside.}\\end{minipage}\\end{figure}",
    ))
    .document;
    assert_eq!(figures(&doc), [figure(Some("Beside."), Some("a.png"))]);
}

#[test]
fn subfigures_inside_a_minipage_keep_every_caption() {
    let doc = parse(concat!(
        "\\begin{figure}\\begin{minipage}{6cm}",
        "\\subfloat[One]{\\includegraphics{a.png}}\\subfloat[Two]{\\begin{tikzpicture}\\end{tikzpicture}}",
        "\\end{minipage}\\caption{Both.}\\end{figure}",
    ))
    .document;
    assert_eq!(
        figures(&doc),
        [
            figure(Some("(a) One"), Some("a.png")),
            figure(Some("(b) Two"), None),
            figure(Some("Both."), None),
        ]
    );
}

#[test]
fn figure_without_images_keeps_its_caption() {
    let doc = parse("\\begin{figure}\\fbox{x}\\caption{Diagram.}\\end{figure}").document;
    assert_eq!(figures(&doc), [figure(Some("Diagram."), None)]);
}

#[test]
fn table_becomes_markdown() {
    let doc = parse(
        "\\begin{table}\\caption{Results}\\begin{tabular}{|l|c|}\\hline Model & Acc $\\%$ \\\\ \\hline A & 1.0 \\\\ \\multicolumn{2}{c}{note} \\\\ \\end{tabular}\\end{table}",
    )
    .document;
    let Block::Table {
        markdown, caption, ..
    } = blocks(&doc)[0]
    else {
        panic!("expected table");
    };
    assert_eq!(caption.as_deref(), Some("Results"));
    assert_eq!(
        markdown,
        "| Model | Acc $\\%$ |\n|---|---|\n| A | 1.0 |\n| note |  |"
    );
}

#[test]
fn code_listings_keep_text_and_language() {
    let doc = parse(
        "\\begin{lstlisting}[language=Python]\nx = 1  # 100% sure\n\\end{lstlisting}\n\\begin{minted}{rust}\nfn main() {}\n\\end{minted}\n\\begin{verbatim}\n  raw\n\\end{verbatim}",
    )
    .document;
    let code: Vec<(Option<&str>, &str)> = blocks(&doc)
        .into_iter()
        .filter_map(|b| match b {
            Block::Code { lang, text, .. } => Some((lang.as_deref(), text.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        code,
        [
            (Some("python"), "x = 1  # 100% sure"),
            (Some("rust"), "fn main() {}"),
            (None, "  raw"),
        ]
    );
}

#[test]
fn list_items_become_paragraphs() {
    let doc = parse(
        "\\begin{itemize}\\item One\n\\item Two\n\\begin{enumerate}\\item Nested\\end{enumerate}\\end{itemize}\n\\begin{description}\\item[Term] Meaning\\end{description}",
    )
    .document;
    assert_eq!(paragraphs(&doc), ["One", "Two", "Nested", "Term: Meaning"]);
}

#[test]
fn abstract_is_its_own_section() {
    let doc = parse("\\begin{abstract}Short.\\end{abstract}\nAfter.\n\\section{A}").document;
    let headings: Vec<&str> = doc.sections.iter().map(|s| s.heading.as_str()).collect();
    assert_eq!(headings, ["Abstract", "", "A"]);
}

#[test]
fn inline_bibliography() {
    let doc = parse(
        "\\begin{thebibliography}{9}\\bibitem{a} A. Author.\\newblock Title one.\n\\bibitem[B99]{b} B. Author. {\\em Venue}, 1999.\\end{thebibliography}",
    )
    .document;
    let refs: Vec<(&str, &str)> = doc
        .references
        .iter()
        .map(|r| (r.key.as_str(), r.text.as_str()))
        .collect();
    assert_eq!(
        refs,
        [
            ("a", "A. Author. Title one."),
            ("b", "B. Author. Venue, 1999.")
        ]
    );
}

#[test]
fn missing_bbl_is_reported() {
    let import = parse("Text.\n\\bibliography{refs}");
    assert!(import.warnings.contains(&LatexWarning::MissingBibliography));
}

// ---------- files ----------

fn project(files: &[(&str, &str)]) -> HashMap<String, String> {
    files
        .iter()
        .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
        .collect()
}

#[test]
fn inputs_are_resolved_relative_to_main_directory() {
    let files = project(&[
        (
            "paper/main.tex",
            "\\begin{document}\\input{sec/a}\n\n\\include{sec/b.tex}\\end{document}",
        ),
        ("paper/sec/a.tex", "From A."),
        ("paper/sec/b.tex", "From B. % hidden"),
    ]);
    let import = parse_project(&files, "paper/main.tex", meta()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(paragraphs(&import.document), ["From A.", "From B."]);
}

#[test]
fn acronyms_expand_to_long_form_first_then_short() {
    let doc = parse(concat!(
        "\\newacronym[longplural=Large Language Models]{llm}{LLM}{Large Language Model}\n",
        "\\section{S}A \\gls{llm} helps. The \\gls{llm} and \\glspl{llm} agree.",
        " \\acrfull{llm} again.",
    ))
    .document;
    assert_eq!(
        paragraphs(&doc),
        [
            "A Large Language Model (LLM) helps. The LLM and LLMs agree. \
          Large Language Model (LLM) again."
        ]
    );
}

#[test]
fn acronyms_of_a_local_package_and_its_glossary_file_are_read() {
    let files = project(&[
        (
            "main.tex",
            concat!(
                "\\documentclass{article}\\usepackage{helpers/style}\\begin{document}",
                "\\section{S}We fine-tune \\glspl{llm}; each \\gls{llm} is small.",
                "\\end{document}",
            ),
        ),
        (
            "helpers/style.sty",
            "\\RequirePackage{glossaries}\\input{helpers/glossary}",
        ),
        (
            "helpers/glossary.tex",
            "\\newacronym[plural=LLMs, longplural=Large Language Models]{llm}{LLM}{Large Language Model}",
        ),
    ]);
    let import = parse_project(&files, "main.tex", meta()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        paragraphs(&import.document),
        ["We fine-tune Large Language Models (LLMs); each LLM is small."]
    );
}

#[test]
fn an_input_that_is_a_whole_document_gives_only_its_body() {
    let files = project(&[
        (
            "main.tex",
            concat!(
                "\\documentclass{article}\\usepackage{standalone}\\begin{document}",
                "\\section{A}Before.\n\n\\begin{figure}\\input{fig}\\caption{Pic.}\\end{figure}",
                "\n\n\\section{B}After.\\end{document}",
            ),
        ),
        (
            "fig.tex",
            concat!(
                "\\documentclass[border=0pt]{standalone}\n\\usepackage{tikz}\n",
                "\\begin{document}\\begin{tikzpicture}\\node {Box};\\end{tikzpicture}",
                "\\end{document}\n",
            ),
        ),
    ]);
    let import = parse_project(&files, "main.tex", meta()).unwrap_or_else(|e| panic!("{e}"));
    let headings: Vec<&str> = import
        .document
        .sections
        .iter()
        .map(|s| s.heading.as_str())
        .collect();
    assert_eq!(headings, ["A", "B"]);
    assert_eq!(paragraphs(&import.document), ["Before.", "After."]);
    assert_eq!(label_texts(&import.document), [vec!["Box"]]);
    assert!(
        !import
            .warnings
            .iter()
            .any(|w| matches!(w, LatexWarning::UnclosedEnvironment { .. })),
        "{:?}",
        import.warnings
    );
}

#[test]
fn missing_and_unsafe_inputs_are_reported() {
    let files = project(&[(
        "main.tex",
        "\\begin{document}x \\input{nope} \\input{../../etc/passwd}\\end{document}",
    )]);
    let import = parse_project(&files, "main.tex", meta()).unwrap_or_else(|e| panic!("{e}"));
    assert!(import.warnings.contains(&LatexWarning::MissingInput {
        path: "nope".into()
    }));
    assert!(import.warnings.contains(&LatexWarning::UnsafePath {
        path: "../../etc/passwd".into()
    }));
}

#[test]
fn include_cycles_are_broken() {
    let files = project(&[
        ("main.tex", "\\begin{document}\\input{a}\\end{document}"),
        ("a.tex", "A \\input{b}"),
        ("b.tex", "B \\input{a}"),
    ]);
    let import = parse_project(&files, "main.tex", meta()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(paragraphs(&import.document), ["A B"]);
    assert!(import.warnings.contains(&LatexWarning::IncludeCycle {
        path: "a.tex".into()
    }));
}

#[test]
fn errors_for_missing_main_and_body() {
    let files = project(&[("main.tex", "\\documentclass{article}")]);
    assert_eq!(
        parse_project(&files, "main.tex", meta()).err(),
        Some(LatexError::NoDocumentBody)
    );
    assert!(matches!(
        parse_project(&files, "other.tex", meta()),
        Err(LatexError::MissingMain { .. })
    ));
}

#[test]
fn missing_title_is_reported() {
    let import =
        parse_str("\\begin{document}x\\end{document}", meta()).unwrap_or_else(|e| panic!("{e}"));
    assert!(import.warnings.contains(&LatexWarning::MissingTitle));
}

// ---------- found on real arXiv papers ----------

fn authors_of(preamble: &str) -> Vec<String> {
    let tex = format!(
        "\\documentclass{{article}}\n{preamble}\n\\begin{{document}}\nText.\n\\end{{document}}\n"
    );
    paperz_core::latex::parse_str(&tex, meta())
        .unwrap_or_else(|e| panic!("{e}"))
        .document
        .authors
}

#[test]
fn authors_separated_by_capitalized_and() {
    // NeurIPS style (1706.03762).
    let authors = authors_of(
        r"\author{
  \AND
  Ashish Vaswani\thanks{Equal contribution.}\\
  Google Brain\\
  \texttt{avaswani@google.com}\\
  \And
  Noam Shazeer\footnotemark[1]\\
  Google Brain\\
  \AND
  Niki Parmar\footnotemark[1] \\ Google Research
}",
    );
    assert_eq!(authors, ["Ashish Vaswani", "Noam Shazeer", "Niki Parmar"]);
}

#[test]
fn authors_separated_by_quad_on_one_line() {
    // ACL style (1810.04805).
    let authors = authors_of(
        r"\author{Jacob Devlin \quad Ming-Wei Chang \quad Kenton Lee \\
  Google AI Language \\
  {\tt \{jacobdevlin,mingweichang\}@google.com} \\}",
    );
    assert_eq!(authors, ["Jacob Devlin", "Ming-Wei Chang", "Kenton Lee"]);
}

#[test]
fn authors_over_several_lines_with_marks() {
    // ICLR style (2106.09685).
    let authors = authors_of(
        r"\author{%
  Edward Hu\thanks{Equal contribution.}
  \qquad Yelong Shen$^*$
  \qquad \textbf{Zeyuan Allen-Zhu} \\
  \textbf{Yuanzhi Li}
  \qquad \textbf{Lu Wang}\\
  Microsoft Corporation \\
  \texttt{\{edwardhu, yeshe\}@microsoft.com}}",
    );
    assert_eq!(
        authors,
        [
            "Edward Hu",
            "Yelong Shen",
            "Zeyuan Allen-Zhu",
            "Yuanzhi Li",
            "Lu Wang"
        ]
    );
}

#[test]
fn lowercase_and_still_splits_and_affiliations_are_dropped() {
    let authors = authors_of(r"\author{Ada Example \\ Example University \and Alan Sample}");
    assert_eq!(authors, ["Ada Example", "Alan Sample"]);
}

#[test]
fn authors_separated_by_commas_and_the_word_and() {
    let names = ["Ada Example", "Jan van Sample", "Łukasz Third"];
    for list in [
        r"Ada Example, Jan van Sample, Łukasz Third \\ Example University",
        r"Ada Example, Jan van Sample, and Łukasz Third",
        r"Ada Example, Jan van Sample and Łukasz Third",
        r"Ada Example$^{1,2}$, Jan van Sample\textsuperscript{1,2}, Łukasz Third$^2$",
        // The list goes on after a line that ends with a comma.
        r"Ada Example, Jan van Sample, \\ Łukasz Third \\ Example University, Example City",
    ] {
        assert_eq!(authors_of(&format!("\\author{{{list}}}")), names, "{list}");
    }
}

#[test]
fn name_suffixes_stay_with_the_name() {
    assert_eq!(
        authors_of(r"\author{Ada Example, Jr., Alan Sample, PhD}"),
        ["Ada Example, Jr.", "Alan Sample, PhD"]
    );
}

#[test]
fn commas_before_an_affiliation_do_not_make_authors() {
    for line in [
        "Ada Example, Example University",
        "Ada Example, Department of Physics and Astronomy",
        "Ada Example, MIT",
        "The Example Team",
    ] {
        assert_eq!(authors_of(&format!("\\author{{{line}}}")), [line]);
    }
}

#[test]
fn style_file_abbreviations_and_control_space_keep_their_text() {
    let import = parse("Deep nets (\\eg, ResNets) work,\\ie\\ they train.\\\nNext \\etal{} too.");
    assert_eq!(
        paragraphs(&import.document),
        ["Deep nets (e.g., ResNets) work,i.e. they train. Next et al. too."]
    );
    // Not reported as unknown commands.
    assert!(
        !import
            .warnings
            .iter()
            .any(|w| matches!(w, paperz_core::latex::LatexWarning::UnknownCommands { .. }))
    );
}

#[test]
fn paper_defined_abbreviation_wins() {
    let tex = "\\documentclass{article}\n\\newcommand{\\eg}{for example}\n\\begin{document}\nSee \\eg{} this.\n\\end{document}\n";
    let import = paperz_core::latex::parse_str(tex, meta()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(paragraphs(&import.document), ["See for example this."]);
}

#[test]
fn authors_inside_bold_groups_and_tilde_runs() {
    // 2201.11903 and 1409.0473.
    let authors = authors_of(
        r"\author{%
  \vspace{2.5mm}
  Jason Wei \hspace{6mm} Xuezhi Wang \\
  \vspace{3mm}
  \textbf{Brian Ichter \hspace{5mm} Denny Zhou} \\
  Google Research, Brain Team \\
}",
    );
    assert_eq!(
        authors,
        ["Jason Wei", "Xuezhi Wang", "Brian Ichter", "Denny Zhou"]
    );
    let authors = authors_of(
        r"\author{
Dzmitry Bahdanau \\
Jacobs University Bremen, Germany
\And
KyungHyun Cho~ ~ ~ ~Yoshua Bengio\thanks{CIFAR Senior Fellow} \\
Universit\'{e} de Montr\'{e}al
}",
    );
    assert_eq!(
        authors,
        ["Dzmitry Bahdanau", "KyungHyun Cho", "Yoshua Bengio"]
    );
}

#[test]
fn macros_with_arguments_are_expanded_in_text_and_math() {
    // Patterns from 1512.03385 (\ve in math) and 2106.09685 (\cZ defined in the body).
    let tex = r"\documentclass{article}
\newcommand{\ve}[1]{\mathbf{#1}}
\newcommand{\method}[1][fast]{the #1 method}
\begin{document}
\newcommand{\cZ}{\mathcal{Z}}
We map $\ve{x}$ to $\cZ$ with \method{} and \method[slow].
\end{document}
";
    let import = parse_str(tex, meta()).unwrap_or_else(|e| panic!("{e}"));
    let doc = &import.document;
    let text = paragraphs(doc)[0];
    assert_eq!(
        restore(text, &doc.placeholders).unwrap_or_else(|e| panic!("{e}")),
        r"We map \mathbf{x} to \mathcal{Z} with the fast method and the slow method."
    );
    // Definitions in the body are consumed, not reported as unknown commands.
    assert!(!import.warnings.iter().any(|w| matches!(
        w,
        LatexWarning::UnknownCommands { names } if names.iter().any(|n| n == "newcommand")
    )));
}

#[test]
fn unsupported_and_runaway_macros_are_reported() {
    let tex = r"\documentclass{article}
\def\loop{\loop}
\def\delim#1.{#1}
\begin{document}
Text \loop end.
\end{document}
";
    let import = parse_str(tex, meta()).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        import
            .warnings
            .contains(&LatexWarning::MacroExpansionLimit {
                name: "loop".into()
            })
    );
    assert!(import.warnings.contains(&LatexWarning::UnsupportedMacros {
        names: vec!["delim".into()]
    }));
}

// ---------- drawings ----------

#[test]
fn drawing_setup_commands_leave_no_text() {
    let doc = parse(concat!(
        "Before.\n\n\\pgfplotsset{compat=1.11,\n\n  /pgfplots/bar/.style={draw={red}}}\n",
        "\\tikzset{every node/.style={font=\\small}}\\usetikzlibrary{patterns}",
        "\\usepgfplotslibrary{groupplots}\\graphicspath{{img/}}\n\nAfter.",
    ))
    .document;
    assert_eq!(paragraphs(&doc), ["Before.", "After."]);
}

#[test]
fn drawings_are_reported_and_their_source_is_not_text() {
    let import = parse(concat!(
        "Before. \\begin{tikzpicture}\\node {Leaked label};\\end{tikzpicture} After.\n\n",
        "\\begin{figure}\\begin{tikzpicture}\\begin{axis}\\addplot {x};\\end{axis}",
        "\\end{tikzpicture}\\caption{Plot.}\\end{figure}",
    ));
    assert_eq!(paragraphs(&import.document), ["Before.", "After."]);
    // The loose drawing has words, so it is a figure of its own with one label.
    assert_eq!(
        figures(&import.document),
        [figure(None, None), figure(Some("Plot."), None)]
    );
    assert_eq!(
        label_texts(&import.document),
        [vec!["Leaked label"], vec![]]
    );
    assert!(
        import
            .warnings
            .contains(&LatexWarning::DrawingsSkipped { count: 2 })
    );
}

/// The label texts of each figure, in order.
fn label_texts(doc: &Document) -> Vec<Vec<&str>> {
    blocks(doc)
        .into_iter()
        .filter(|b| matches!(b, Block::Figure { .. }))
        .map(|b| b.labels().iter().map(|l| l.text.as_str()).collect())
        .collect()
}

#[test]
fn drawing_words_become_labels_of_their_figure() {
    let doc = parse(concat!(
        "\\section{S}\\begin{figure}\\centering\\begin{tikzpicture}\n",
        "\\node[draw] (e) {Encoder}; \\node[right=of e] (d) {\\textbf{Decoder}};\n",
        "\\draw[->] (e) -- node[above] {state $h_t$} (d);\n",
        "\\node at (0,-1) {$x$}; \\node {0.5}; \\node {ReLU};\n",
        "\\end{tikzpicture}\\caption{Model.}\\end{figure}",
    ))
    .document;
    assert_eq!(figures(&doc), [figure(Some("Model."), None)]);
    let labels = blocks(&doc)[0].labels();
    let ids: Vec<&str> = labels.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["s1.b1.l1", "s1.b1.l2", "s1.b1.l3"]);
    assert!(
        labels
            .iter()
            .all(|l| l.kind == LabelKind::Tikz && l.bbox.is_none())
    );
    assert_eq!(labels[0].text, "Encoder");
    // Formatting and math become placeholders, as in paragraphs.
    let state = &labels[2].text;
    assert!(state.starts_with("state ⟦"), "{state}");
    let math: Vec<String> = tokens(state).iter().map(ToString::to_string).collect();
    assert_eq!(math.len(), 1);
    assert_eq!(value(&doc, &math[0]), "h_t");
    assert!(!tokens(&labels[1].text).is_empty());
}

#[test]
fn labels_that_are_not_words_leave_no_placeholders() {
    let doc = parse(concat!(
        "\\begin{figure}\\begin{tikzpicture}\\node {$x_t$}; \\node {\\cite{a}};",
        "\\node {\\weird{10}};\\end{tikzpicture}\\caption{Plot.}\\end{figure}",
    ));
    assert_eq!(label_texts(&doc.document), [Vec::<&str>::new()]);
    assert!(doc.document.placeholders.is_empty());
    assert!(
        !doc.warnings
            .iter()
            .any(|w| matches!(w, LatexWarning::UnknownCommands { .. }))
    );
}

#[test]
fn a_call_of_an_unknown_drawing_macro_with_settings_is_no_label() {
    let doc = parse(concat!(
        "\\begin{figure}\\begin{tikzpicture}",
        "\\node {\\inputtokens{adapter color}[5][.7]}; \\node {Adapter};",
        "\\end{tikzpicture}\\caption{Plot.}\\end{figure}",
    ));
    assert_eq!(label_texts(&doc.document), [vec!["Adapter"]]);
}

#[test]
fn pgfplots_axis_texts_and_legends_are_labels() {
    let doc = parse(concat!(
        "\\begin{figure}\\begin{tikzpicture}\\begin{axis}[title={Training loss},",
        " xlabel=Epoch, ylabel={Loss (\\%)}, legend entries={Ours, Baseline}]\n",
        "\\addplot {x}; \\addlegendentry{Fine-tuned model}\n\\end{axis}\\end{tikzpicture}",
        "\\caption{Curves.}\\end{figure}",
    ))
    .document;
    assert_eq!(
        label_texts(&doc),
        [vec![
            "Training loss",
            "Epoch",
            "Loss (%)",
            "Ours",
            "Baseline",
            "Fine-tuned model"
        ]]
    );
}

#[test]
fn drawn_subfigures_carry_their_own_labels() {
    let doc = parse(concat!(
        "\\begin{figure}",
        "\\begin{subfigure}{3cm}\\begin{tikzpicture}\\node {Input};\\end{tikzpicture}",
        "\\caption{Left.}\\end{subfigure}",
        "\\subfloat[Right]{\\includegraphics{b.png}}",
        "\\begin{tikzpicture}\\node {Output};\\end{tikzpicture}",
        "\\caption{Both.}\\end{figure}",
    ))
    .document;
    assert_eq!(
        figures(&doc),
        [
            figure(Some("(a) Left."), None),
            figure(Some("(b) Right"), Some("b.png")),
            figure(Some("Both."), None),
        ]
    );
    assert_eq!(label_texts(&doc), [vec!["Input"], vec![], vec!["Output"]]);
}

#[test]
fn a_drawing_without_words_beside_an_image_adds_no_block() {
    let doc = parse(concat!(
        "\\begin{figure}\\includegraphics{a.png}",
        "\\begin{tikzpicture}\\node {$x$};\\draw (0,0) -- (1,1);\\end{tikzpicture}",
        "\\caption{One.}\\end{figure}",
    ))
    .document;
    assert_eq!(figures(&doc), [figure(Some("One."), Some("a.png"))]);
}

#[test]
fn picture_and_forest_texts_are_labels() {
    let doc = parse(concat!(
        "\\begin{figure}\\begin{picture}(10,10)\\put(0,0){\\makebox(0,0){Light source}}",
        "\\put(5,5){\\line(1,0){3}}\\end{picture}",
        "\\begin{forest}[Sentence [Noun phrase] [VP]]\\end{forest}",
        "\\caption{Trees.}\\end{figure}",
    ))
    .document;
    assert_eq!(
        label_texts(&doc),
        [vec!["Light source"], vec!["Sentence", "Noun phrase"]]
    );
}

// ---------- figure files ----------

fn assets(files: &[(&str, &str)], main: &str) -> (Vec<Option<String>>, Vec<LatexWarning>) {
    let import = parse_project(&project(files), main, meta()).unwrap_or_else(|e| panic!("{e}"));
    let assets = figures(&import.document).into_iter().map(|f| f.1).collect();
    (assets, import.warnings)
}

#[test]
fn figure_files_are_found_without_extension_and_relative_to_the_main_file() {
    let (assets, warnings) = assets(
        &[
            (
                "paper/main.tex",
                concat!(
                    "\\title{T}\\begin{document}\\begin{figure}\\includegraphics{fig/net-21}",
                    "\\includegraphics{./fig/v1.2}\\includegraphics{{fig/v1.2}.png}\\end{figure}\\end{document}"
                ),
            ),
            ("paper/fig/net-21.png", ""),
            ("paper/fig/v1.2.png", ""),
        ],
        "paper/main.tex",
    );
    assert_eq!(
        assets,
        [
            Some("paper/fig/net-21.png".to_owned()),
            Some("paper/fig/v1.2.png".to_owned()),
            Some("paper/fig/v1.2.png".to_owned())
        ]
    );
    assert_eq!(warnings, []);
}

#[test]
fn graphicspath_directories_are_searched() {
    let (assets, warnings) = assets(
        &[
            (
                "main.tex",
                "\\title{T}\\graphicspath{ {./figures/} {more/} }\\begin{document}\\begin{figure}\\includegraphics{a}\\includegraphics{b.pdf}\\end{figure}\\end{document}",
            ),
            ("figures/a.pdf", ""),
            ("more/b.pdf", ""),
        ],
        "main.tex",
    );
    assert_eq!(
        assets,
        [
            Some("figures/a.pdf".to_owned()),
            Some("more/b.pdf".to_owned())
        ]
    );
    assert_eq!(warnings, []);
}

#[test]
fn missing_figure_files_keep_their_path_and_are_reported() {
    let (assets, warnings) = assets(
        &[(
            "main.tex",
            "\\title{T}\\begin{document}\\begin{figure}\\includegraphics{gone}\\includegraphics{../up.png}\\end{figure}\\end{document}",
        )],
        "main.tex",
    );
    assert_eq!(
        assets,
        [Some("gone".to_owned()), Some("../up.png".to_owned())]
    );
    assert_eq!(
        warnings,
        [
            LatexWarning::MissingGraphic {
                path: "gone".into()
            },
            LatexWarning::MissingGraphic {
                path: "../up.png".into()
            }
        ]
    );
}

// ---------- found with real papers ----------

#[test]
fn apacite_and_acl_citations_become_placeholders() {
    let doc = parse(
        "As \\citeA{a} and \\newcite{b} show (see \\citeNP{c}), \\cite<e.g., weights; >[p.~2]{d} agree.",
    )
    .document;
    assert_eq!(
        paragraphs(&doc),
        ["As ⟦C1⟧ and ⟦C2⟧ show (see ⟦C3⟧), ⟦C4⟧ agree."]
    );
    assert_eq!(value(&doc, "C4"), "\\cite<e.g., weights; >[p.~2]{d}");
}

#[test]
fn a_less_than_sign_after_a_citation_is_text() {
    let doc = parse("\\cite{a} < 3 and 4 > 2.").document;
    assert_eq!(paragraphs(&doc), ["⟦C1⟧ < 3 and 4 > 2."]);
}

#[test]
fn number_options_and_font_names_are_not_text() {
    let import = parse(
        "{\\fontfamily{phv}\\fontsize{9}{11}\\selectfont Score} \\num[round-mode=places,]{0.95}.",
    );
    assert_eq!(paragraphs(&import.document), ["Score 0.95."]);
    assert!(
        !import
            .warnings
            .iter()
            .any(|w| matches!(w, LatexWarning::UnknownCommands { .. }))
    );
}

#[test]
fn apacite_bibliography_entries_are_readable() {
    let doc = parse(concat!(
        "\\begin{thebibliography}{}\n\\bibitem [x]{k}\n\\APACinsertmetastar {k}",
        "\\begin{APACrefauthors}Doe, J\\BPBI T.\\BCBT {}\\ \\BBA {} Roe, A.\\end{APACrefauthors}",
        "\\unskip\\ \\newblock \\APACrefYearMonthDay{2013}{}{}. \\newblock ",
        "{\\BBOQ}\\APACrefatitle {A Title} {A title}.{\\BBCQ} \\newblock ",
        "\\APACjournalVolNumPages{Journal}{35}{}{17--18}. \\PrintBackRefs{\\CurrentBib}\n",
        "\\end{thebibliography}",
    ))
    .document;
    assert_eq!(
        doc.references[0].text,
        "Doe, J. T. & Roe, A. 2013. “A Title.” Journal, 35, 17–18."
    );
}

#[test]
fn a_braced_title_after_newblock_is_kept() {
    let doc = parse(
        "\\begin{thebibliography}{1}\\bibitem{k} A. Doe. 2023.\n\\newblock {GPT-4 report}.\n\\newblock \\emph{arXiv}.\\end{thebibliography}",
    )
    .document;
    assert_eq!(doc.references[0].text, "A. Doe. 2023. GPT-4 report. arXiv.");
}
