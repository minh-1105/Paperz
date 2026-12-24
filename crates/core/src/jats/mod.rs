//! Full-text JATS XML (PubMed Central, Europe PMC) to a [`Document`]
//! (architecture.md, section 5.1).
//!
//! The article's front matter gives the title, authors, abstract and keywords; the
//! body its sections, paragraphs, formulas, figures, tables and lists; the back its
//! acknowledgements, appendices and references. Text gets the same placeholders as
//! the LaTeX importer: inline formulas (`<tex-math>`, or MathML turned into LaTeX),
//! citations (`<xref ref-type="bibr">`, a run of them with its brackets as one
//! `\cite{…}` of reference IDs), links, inline code, and formatting pairs for bold,
//! italic and underline. Peer-review reports (`<sub-article>`) are left out.

pub(crate) mod dom;
mod import;
mod mathml;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::latex::tidy;
use crate::placeholder::{self, PlaceholderAllocator, style};
use crate::schema::{
    Block, Document, PlaceholderKind, Reference, SCHEMA_VERSION, Section, Source, SourceKind,
};
use dom::{Element, Node};
pub use import::{JatsImport, JatsImportError, JatsOrigin, import_pmc};

/// Parser name in `parse_cache`.
pub const PARSER_NAME: &str = "jats";
/// Bump in any change that alters what [`parse`] produces.
pub const PARSER_VERSION: &str = "1";

/// Where a parsed article comes from.
#[derive(Debug, Clone)]
pub struct JatsMeta {
    pub doc_id: String,
    /// The PMCID, e.g. `PMC1234567`.
    pub source_ref: String,
}

/// Something the parser could not handle fully.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JatsWarning {
    MissingTitle,
    /// The file has no body: the full text is not open, only the abstract.
    NoBody,
    /// Elements read only for their text.
    UnknownElements {
        names: Vec<String>,
    },
}

impl std::fmt::Display for JatsWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JatsWarning::MissingTitle => f.write_str("the article has no title"),
            JatsWarning::NoBody => f.write_str("the article has no full text, only its abstract"),
            JatsWarning::UnknownElements { names } => {
                write!(f, "elements read only for their text: {}", names.join(", "))
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum JatsError {
    #[error("not valid XML: {0}")]
    Xml(String),
    #[error("not a JATS article (root element <{0}>)")]
    NotJats(String),
}

/// A parsed article.
#[derive(Debug, Clone)]
pub struct ParsedJats {
    pub document: Document,
    pub warnings: Vec<JatsWarning>,
    /// The file names the figures refer to (`xlink:href` of `<graphic>`), in order.
    pub graphics: Vec<String>,
}

/// Parses a JATS article.
pub fn parse(xml: &str, meta: JatsMeta) -> Result<ParsedJats, JatsError> {
    let root = dom::parse(xml).map_err(JatsError::Xml)?;
    let article = if root.name == "article" {
        &root
    } else {
        root.find("article")
            .ok_or_else(|| JatsError::NotJats(root.name.clone()))?
    };
    let mut builder = Builder::default();
    let front = article.child("front");
    let article_meta = front.and_then(|f| f.child("article-meta"));
    let title = article_meta
        .and_then(|m| m.find("title-group"))
        .and_then(|g| g.child("article-title"))
        .map(|t| squash(&plain(t)))
        .unwrap_or_default();
    let authors = article_meta.map(authors).unwrap_or_default();

    builder.collect_references(article);
    if let Some(floats) = article.child("floats-group") {
        for float in floats.elements() {
            if let Some(id) = float.attr("id") {
                builder.floats.insert(id.to_owned(), float.clone());
            }
        }
    }
    if let Some(m) = article_meta {
        builder.abstract_section(m);
    }
    let body = article.child("body");
    if let Some(body) = body {
        builder.container(body, 0);
    }
    if let Some(back) = article.child("back") {
        builder.back(back);
    }
    builder.place_remaining_floats();

    let mut warnings = Vec::new();
    if title.is_empty() {
        warnings.push(JatsWarning::MissingTitle);
    }
    if body.is_none() {
        warnings.push(JatsWarning::NoBody);
    }
    if !builder.unknown.is_empty() {
        warnings.push(JatsWarning::UnknownElements {
            names: builder.unknown.iter().cloned().collect(),
        });
    }
    let document = Document {
        schema_version: SCHEMA_VERSION,
        doc_id: meta.doc_id,
        source: Source {
            kind: SourceKind::Jats,
            reference: meta.source_ref,
        },
        title,
        authors,
        sections: builder.sections,
        placeholders: builder.alloc.into_placeholders(),
        references: builder.references,
    };
    Ok(ParsedJats {
        document,
        warnings,
        graphics: builder.graphics,
    })
}

/// Elements that make blocks of their own when found inside a `<p>`.
const BLOCK_IN_P: &[&str] = &[
    "disp-formula",
    "disp-formula-group",
    "fig",
    "fig-group",
    "table-wrap",
    "table-wrap-group",
    "list",
    "def-list",
    "disp-quote",
    "boxed-text",
    "preformat",
    "statement",
    "supplementary-material",
];

/// Elements whose text is read as it is, without a warning.
const TRANSPARENT: &[&str] = &[
    "named-content",
    "styled-content",
    "span",
    "abbrev",
    "roman",
    "sans-serif",
    "sc",
    "overline",
    "strike",
    "ruby",
    "label",
    "x",
    "chem-struct",
    "term",
    "def",
    "phone",
    "funding-source",
    "award-id",
    "institution",
    "country",
    "related-article",
    "related-object",
    "string-name",
    "given-names",
    "surname",
    "glyph-data",
    "hr",
    "monospace-like",
];

/// Elements skipped with their content.
const SKIPPED: &[&str] = &[
    "label",
    "title",
    "sec-meta",
    "object-id",
    "ref-list",
    "media",
    "alt-text",
    "long-desc",
    "permissions",
    "attrib",
    "inline-graphic",
    "private-char",
    "target",
    "sub-article",
    "response",
    "processing-meta",
];

#[derive(Default)]
struct Builder {
    alloc: PlaceholderAllocator,
    sections: Vec<Section>,
    references: Vec<Reference>,
    /// Position of each reference ID in `references`.
    ref_index: HashMap<String, usize>,
    /// Figures and tables from `<floats-group>`, by ID, placed after the paragraph
    /// that first refers to them.
    floats: HashMap<String, Element>,
    placed: HashSet<String>,
    graphics: Vec<String>,
    unknown: BTreeSet<String>,
    /// Footnotes met inside the paragraph being converted, written after it.
    notes: Vec<String>,
    /// The placeholder of the citation run just read.
    pending_citation: Option<String>,
}

impl Builder {
    // ----- structure -----

    fn new_section(&mut self, heading: String, level: u8) {
        let id = format!("s{}", self.sections.len() + 1);
        self.sections.push(Section {
            id,
            heading,
            level: level.clamp(1, 6),
            blocks: Vec::new(),
        });
    }

    fn push_block(&mut self, make: impl FnOnce(String) -> Block) {
        if self.sections.is_empty() {
            self.new_section(String::new(), 1);
        }
        if let Some(section) = self.sections.last_mut() {
            let id = format!("{}.b{}", section.id, section.blocks.len() + 1);
            section.blocks.push(make(id));
        }
    }

    fn abstract_section(&mut self, meta: &Element) {
        let abstracts: Vec<&Element> = meta
            .children_named("abstract")
            .filter(|a| {
                !a.attr("abstract-type").is_some_and(|t| {
                    matches!(t, "graphical" | "teaser" | "toc" | "short" | "web-summary")
                })
            })
            .collect();
        let keywords: Vec<String> = meta
            .children_named("kwd-group")
            .take(1)
            .flat_map(|g| g.children_named("kwd"))
            .map(|k| squash(&plain(k)))
            .filter(|k| !k.is_empty())
            .collect();
        let Some(first) = abstracts.first() else {
            return;
        };
        let heading = first
            .child("title")
            .map(|t| self.inline_text(t))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "Abstract".to_owned());
        self.new_section(heading, 1);
        for el in first.elements() {
            match el.name.as_str() {
                "title" | "label" => {}
                // A structured abstract: each part's title in bold before its text.
                "sec" => {
                    let title = el.child("title").map(|t| self.inline_text(t));
                    let mut lead = title.filter(|t| !t.is_empty()).map(|t| {
                        let token = self.alloc.insert(PlaceholderKind::Format, style::BOLD);
                        format!("{token}{t}{}", close_token(&token))
                    });
                    for part in el.elements() {
                        match part.name.as_str() {
                            "title" | "label" => {}
                            "p" => self.paragraph(part, lead.take()),
                            _ => self.block(part, 1),
                        }
                    }
                }
                _ => self.block(el, 1),
            }
        }
        if !keywords.is_empty() {
            let text = format!("Keywords: {}", keywords.join("; "));
            self.push_block(|id| Block::Paragraph {
                id,
                text,
                page: None,
            });
        }
    }

    fn back(&mut self, back: &Element) {
        for el in back.elements() {
            match el.name.as_str() {
                "ack" => self.titled(el, "Acknowledgements"),
                "app-group" => {
                    for app in el.elements() {
                        if app.name == "app" {
                            self.titled(app, "Appendix");
                        } else {
                            self.block(app, 1);
                        }
                    }
                }
                "app" => self.titled(el, "Appendix"),
                "sec" => self.section(el, 1),
                "notes" | "fn-group" | "glossary" => self.titled(el, "Notes"),
                "ref-list" | "title" | "label" => {}
                _ => self.block(el, 1),
            }
        }
    }

    /// A back-matter part as a section, headed by its title or `default`.
    fn titled(&mut self, el: &Element, default: &str) {
        let heading = el
            .child("title")
            .map(|t| self.inline_text(t))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| default.to_owned());
        self.new_section(heading, 1);
        self.container(el, 1);
    }

    fn section(&mut self, sec: &Element, level: u8) {
        let heading = sec
            .child("title")
            .map(|t| self.inline_text(t))
            .unwrap_or_default();
        self.new_section(heading, level);
        self.container(sec, level);
    }

    /// The blocks inside `el` (a body, section, list item, box…).
    fn container(&mut self, el: &Element, level: u8) {
        for child in el.elements() {
            self.block(child, level);
        }
    }

    fn block(&mut self, el: &Element, level: u8) {
        match el.name.as_str() {
            "sec" => self.section(el, level.saturating_add(1)),
            "p" => self.paragraph(el, None),
            "disp-formula" => self.equation(el),
            "fig" => self.figure(el),
            "table-wrap" => self.table(el),
            "list" => self.list(el, 0),
            "def-list" => {
                for item in el.children_named("def-item") {
                    let term = item.child("term").map(|t| self.inline_text(t));
                    let mut lead = term.filter(|t| !t.is_empty()).map(|t| format!("{t}:"));
                    for def in item.children_named("def") {
                        for p in def.children_named("p") {
                            self.paragraph(p, lead.take());
                        }
                    }
                }
            }
            "preformat" | "code" => {
                let text = el.text();
                if !text.trim().is_empty() {
                    let lang = el.attr("language").map(str::to_owned);
                    self.push_block(|id| Block::Code {
                        id,
                        lang,
                        text,
                        page: None,
                    });
                }
            }
            "supplementary-material" => {
                if let Some(caption) = el.child("caption") {
                    self.container(caption, level);
                }
            }
            "fn" => self.container(el, level),
            "graphic" => {
                let asset = el.attr("href").map(str::to_owned);
                if let Some(a) = &asset {
                    self.graphics.push(a.clone());
                }
                self.push_block(|id| Block::Figure {
                    id,
                    caption: None,
                    asset,
                    page: None,
                    labels: Vec::new(),
                });
            }
            "alternatives" => {
                if let Some(first) = el.elements().next() {
                    self.block(first, level);
                }
            }
            name if SKIPPED.contains(&name) => {}
            // disp-formula-group, fig-group, table-wrap-group, disp-quote, boxed-text,
            // statement, notes, glossary, caption and anything unknown: their blocks.
            name => {
                if !matches!(
                    name,
                    "disp-formula-group"
                        | "fig-group"
                        | "table-wrap-group"
                        | "disp-quote"
                        | "boxed-text"
                        | "statement"
                        | "notes"
                        | "glossary"
                        | "caption"
                        | "fn-group"
                        | "verse-group"
                        | "speech"
                        | "app"
                        | "ack"
                        | "body"
                        | "list-item"
                ) && !TRANSPARENT.contains(&name)
                {
                    self.unknown.insert(name.to_owned());
                }
                if el.elements().next().is_none() {
                    // Text only: a paragraph of it.
                    self.paragraph(el, None);
                } else {
                    self.container(el, level);
                }
            }
        }
    }

    /// A `<p>`: its text as paragraphs, split around the blocks nested in it.
    fn paragraph(&mut self, p: &Element, lead: Option<String>) {
        let mut lead = lead;
        let mut run: Vec<&Node> = Vec::new();
        for node in &p.children {
            match node {
                Node::Element(e) if BLOCK_IN_P.contains(&e.name.as_str()) => {
                    self.flush_paragraph(&run, lead.take());
                    run.clear();
                    self.block(e, 1);
                }
                _ => run.push(node),
            }
        }
        self.flush_paragraph(&run, lead.take());
    }

    fn flush_paragraph(&mut self, run: &[&Node], lead: Option<String>) {
        let text = tidy(&self.inline_nodes(run));
        let text = match lead {
            Some(lead) if !text.is_empty() => format!("{lead} {text}"),
            Some(lead) => lead,
            None => text,
        };
        if !text.is_empty() {
            self.push_block(|id| Block::Paragraph {
                id,
                text,
                page: None,
            });
        }
        for note in std::mem::take(&mut self.notes) {
            self.push_block(|id| Block::Paragraph {
                id,
                text: note,
                page: None,
            });
        }
        // Floats this text refers to first come right after it.
        let mut refs = Vec::new();
        for node in run {
            if let Node::Element(e) = node {
                if e.name == "xref" {
                    refs.push(e);
                } else {
                    e.find_all("xref", &mut refs);
                }
            }
        }
        for xref in refs {
            for rid in xref.attr("rid").unwrap_or_default().split_whitespace() {
                if let Some(float) = self.floats.get(rid).cloned() {
                    if self.placed.insert(rid.to_owned()) {
                        self.float(&float);
                    }
                }
            }
        }
    }

    fn place_remaining_floats(&mut self) {
        let mut ids: Vec<String> = self
            .floats
            .keys()
            .filter(|id| !self.placed.contains(*id))
            .cloned()
            .collect();
        ids.sort();
        for id in ids {
            if let Some(float) = self.floats.get(&id).cloned() {
                self.placed.insert(id);
                self.float(&float);
            }
        }
    }

    fn float(&mut self, el: &Element) {
        match el.name.as_str() {
            "fig" => self.figure(el),
            "table-wrap" => self.table(el),
            _ => self.block(el, 1),
        }
    }

    fn equation(&mut self, el: &Element) {
        let latex = formula_latex(el);
        if !latex.is_empty() {
            self.push_block(|id| Block::Equation {
                id,
                latex,
                page: None,
            });
        }
    }

    /// Caption text: the caption's title and paragraphs, without the label.
    fn caption(&mut self, el: &Element) -> Option<String> {
        let caption = el.child("caption")?;
        let parts: Vec<String> = caption
            .elements()
            .filter(|c| c.name == "title" || c.name == "p")
            .map(|c| self.inline_text(c))
            .filter(|t| !t.is_empty())
            .collect();
        let text = parts.join(" ");
        (!text.is_empty()).then_some(text)
    }

    fn figure(&mut self, el: &Element) {
        if el
            .attr("id")
            .is_some_and(|id| self.floats.contains_key(id) && !self.placed.contains(id))
        {
            // Its place is after the paragraph that refers to it.
            return;
        }
        let caption = self.caption(el);
        let asset = el
            .find("graphic")
            .and_then(|g| g.attr("href"))
            .map(str::to_owned);
        if let Some(a) = &asset {
            self.graphics.push(a.clone());
        }
        self.push_block(|id| Block::Figure {
            id,
            caption,
            asset,
            page: None,
            labels: Vec::new(),
        });
    }

    fn table(&mut self, el: &Element) {
        if el
            .attr("id")
            .is_some_and(|id| self.floats.contains_key(id) && !self.placed.contains(id))
        {
            return;
        }
        let caption = self.caption(el);
        match el.find("table") {
            Some(table) => {
                let markdown = table_markdown(table);
                self.push_block(|id| Block::Table {
                    id,
                    markdown,
                    caption,
                    page: None,
                    labels: Vec::new(),
                });
            }
            // A table given as a picture.
            None => {
                let asset = el
                    .find("graphic")
                    .and_then(|g| g.attr("href"))
                    .map(str::to_owned);
                if let Some(a) = &asset {
                    self.graphics.push(a.clone());
                }
                self.push_block(|id| Block::Figure {
                    id,
                    caption,
                    asset,
                    page: None,
                    labels: Vec::new(),
                });
            }
        }
        if let Some(foot) = el.child("table-wrap-foot") {
            self.container(foot, 1);
        }
    }

    fn list(&mut self, list: &Element, depth: usize) {
        let ordered = list
            .attr("list-type")
            .is_some_and(|t| t.starts_with("order") || t.contains("alpha") || t.contains("roman"));
        let indent = "  ".repeat(depth);
        let mut n = 0;
        for item in list.children_named("list-item") {
            n += 1;
            let label = item.child("label").map(|l| squash(&l.text()));
            let marker = match label {
                Some(l) if !l.is_empty() => l,
                _ if ordered => format!("{n}."),
                _ => "•".to_owned(),
            };
            let mut lead = Some(format!("{indent}{marker}"));
            for child in item.elements() {
                match child.name.as_str() {
                    "label" => {}
                    "p" => self.paragraph(child, lead.take()),
                    "list" => self.list(child, depth + 1),
                    _ => self.block(child, 1),
                }
            }
        }
    }

    // ----- references -----

    fn collect_references(&mut self, article: &Element) {
        let Some(back) = article.child("back") else {
            return;
        };
        let mut refs = Vec::new();
        back.find_all("ref", &mut refs);
        for (i, r) in refs.into_iter().enumerate() {
            let key = r
                .attr("id")
                .map_or_else(|| format!("ref{}", i + 1), str::to_owned);
            let text = reference_text(r);
            self.ref_index.insert(key.clone(), self.references.len());
            self.references.push(Reference { key, text });
        }
    }

    // ----- inline text -----

    /// The text of `el` with placeholders, tidied.
    fn inline_text(&mut self, el: &Element) -> String {
        let nodes: Vec<&Node> = el.children.iter().collect();
        tidy(&self.inline_nodes(&nodes))
    }

    fn inline_nodes(&mut self, nodes: &[&Node]) -> String {
        let mut out = String::new();
        let mut skip_close: Option<char> = None;
        let mut i = 0;
        while i < nodes.len() {
            match nodes[i] {
                Node::Text(t) => {
                    let mut t = t.as_str();
                    if let Some(close) = skip_close.take() {
                        let trimmed = t.trim_start();
                        if let Some(rest) = trimmed.strip_prefix(close) {
                            t = rest;
                        }
                    }
                    out.push_str(t);
                    i += 1;
                }
                Node::Element(e) if is_citation(e) => {
                    let end = self.citation_run(nodes, i);
                    // The run's brackets go with it: `[⟦C1⟧]` reads as `⟦C1⟧`.
                    let trimmed = out.trim_end_matches(char::is_whitespace);
                    let opener = trimmed.chars().last();
                    let close = match opener {
                        Some('[') => Some(']'),
                        Some('(') => Some(')'),
                        _ => None,
                    };
                    let token = self.pending_citation.take();
                    if let (Some(close), Some(Node::Text(next))) = (close, nodes.get(end)) {
                        if next.trim_start().starts_with(close) {
                            let keep = trimmed.len() - 1;
                            out.truncate(keep);
                            skip_close = Some(close);
                        }
                    }
                    if let Some(token) = token {
                        out.push(' ');
                        out.push_str(&token);
                        out.push(' ');
                    }
                    i = end;
                }
                Node::Element(e) => {
                    self.inline_element(e, &mut out);
                    i += 1;
                }
            }
        }
        out
    }

    fn inline_element(&mut self, e: &Element, out: &mut String) {
        let children: Vec<&Node> = e.children.iter().collect();
        match e.name.as_str() {
            "italic" | "bold" | "underline" => {
                let style = match e.name.as_str() {
                    "bold" => style::BOLD,
                    "underline" => style::UNDERLINE,
                    _ => style::ITALIC,
                };
                let inner = self.inline_nodes(&children);
                let words = placeholder::strip(&inner, "")
                    .chars()
                    .any(char::is_alphanumeric);
                if words {
                    let token = self.alloc.insert(PlaceholderKind::Format, style);
                    out.push_str(&token);
                    out.push_str(&inner);
                    out.push_str(&close_token(&token));
                } else {
                    out.push_str(&inner);
                }
            }
            "sup" | "sub" => {
                let only_citations = e.elements().next().is_some()
                    && e.elements().all(is_citation)
                    && e.children.iter().all(|n| match n {
                        Node::Text(t) => t.chars().all(is_citation_separator),
                        Node::Element(_) => true,
                    });
                if only_citations {
                    out.push_str(&self.inline_nodes(&children));
                } else {
                    self.script(&plain(e), e.name == "sup", out);
                }
            }
            "inline-formula" | "disp-formula" | "tex-math" | "math" => {
                let latex = formula_latex(e);
                self.math(&latex, out);
            }
            "alternatives" => {
                let pick = e
                    .child("tex-math")
                    .or_else(|| e.child("math"))
                    .or_else(|| e.elements().next());
                if let Some(pick) = pick {
                    self.inline_element(pick, out);
                }
            }
            "ext-link" | "uri" | "email" | "self-uri" => {
                let text = squash(&e.text());
                let url = e.attr("href").map_or_else(|| text.clone(), str::to_owned);
                if url.is_empty() {
                    return;
                }
                let token = self.alloc.insert(PlaceholderKind::Url, url.trim());
                if text.is_empty() || text == url.trim() {
                    out.push_str(&format!(" {token} "));
                } else {
                    out.push_str(&self.inline_nodes(&children));
                    out.push_str(&format!(" ({token})"));
                }
            }
            "monospace" | "code" => {
                let code = e.text();
                if !code.trim().is_empty() {
                    let token = self.alloc.insert(PlaceholderKind::CodeInline, code.trim());
                    out.push_str(&format!(" {token} "));
                }
            }
            "xref" => out.push_str(&self.inline_nodes(&children)),
            "fn" => {
                for p in e.children_named("p") {
                    let note = self.inline_text(p);
                    if !note.is_empty() {
                        self.notes.push(note);
                    }
                }
            }
            "break" => out.push(' '),
            name if SKIPPED.contains(&name) && name != "label" => {}
            name => {
                if !TRANSPARENT.contains(&name) {
                    self.unknown.insert(name.to_owned());
                }
                out.push_str(&self.inline_nodes(&children));
            }
        }
    }

    fn math(&mut self, latex: &str, out: &mut String) {
        let latex = latex.trim();
        if latex.is_empty() {
            return;
        }
        let token = self.alloc.insert(PlaceholderKind::MathInline, latex);
        out.push_str(&format!(" {token} "));
    }

    /// A superscript or subscript: Unicode when every character has a form, math otherwise.
    fn script(&mut self, text: &str, sup: bool, out: &mut String) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let mapped: Option<String> = text.chars().map(|c| script_char(c, sup)).collect();
        match mapped {
            Some(s) => out.push_str(&s),
            None => {
                let mark = if sup { '^' } else { '_' };
                let latex = format!("{{}}{mark}{{\\text{{{}}}}}", escape_tex(text));
                self.math(&latex, out);
            }
        }
    }
}

/// `⟦F1⟧` → `⟦/F1⟧`.
fn close_token(token: &str) -> String {
    token.replacen('⟦', "⟦/", 1)
}

fn is_citation(e: &Element) -> bool {
    e.name == "xref" && e.attr("ref-type") == Some("bibr")
}

fn is_citation_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | ';' | '–' | '-' | '−' | '—')
}

impl Builder {
    /// Reads the run of citations starting at `nodes[start]` (citations and the
    /// separators between them) into one placeholder kept in `pending_citation`;
    /// returns the index after the run. A dash between two numbered citations stands
    /// for the ones between them.
    fn citation_run(&mut self, nodes: &[&Node], start: usize) -> usize {
        let mut keys: Vec<String> = Vec::new();
        let mut end = start;
        let mut range = false;
        let mut i = start;
        while i < nodes.len() {
            match nodes[i] {
                Node::Element(e) if is_citation(e) => {
                    for rid in e.attr("rid").unwrap_or_default().split_whitespace() {
                        if range {
                            if let (Some(&from), Some(&to)) = (
                                keys.last().and_then(|k| self.ref_index.get(k)),
                                self.ref_index.get(rid),
                            ) {
                                for k in from + 1..to {
                                    if let Some(r) = self.references.get(k) {
                                        keys.push(r.key.clone());
                                    }
                                }
                            }
                            range = false;
                        }
                        if !keys.iter().any(|k| k == rid) {
                            keys.push(rid.to_owned());
                        }
                    }
                    end = i + 1;
                }
                Node::Text(t) if t.chars().all(is_citation_separator) => {
                    range = t.contains(['–', '-', '−']);
                }
                _ => break,
            }
            i += 1;
        }
        if !keys.is_empty() {
            let value = format!("\\cite{{{}}}", keys.join(","));
            self.pending_citation = Some(self.alloc.insert(PlaceholderKind::Citation, &value));
        }
        end
    }
}

/// LaTeX for a formula element: its `<tex-math>`, else its MathML, else its text.
fn formula_latex(e: &Element) -> String {
    if e.name == "tex-math" {
        return clean_tex(&e.text());
    }
    if e.name == "math" {
        return mathml::to_latex(e);
    }
    if let Some(tex) = e.find("tex-math") {
        return clean_tex(&tex.text());
    }
    if let Some(math) = e.find("math") {
        return mathml::to_latex(math);
    }
    squash(&e.text())
}

/// The formula inside a `<tex-math>`, which may be a whole LaTeX document
/// (`\documentclass…\begin{document}$x$\end{document}`) or delimited math.
fn clean_tex(tex: &str) -> String {
    let mut t = tex.trim();
    if let (Some(begin), Some(end)) = (t.find("\\begin{document}"), t.rfind("\\end{document}")) {
        let start = begin + "\\begin{document}".len();
        if start <= end {
            t = t[start..end].trim();
        }
    }
    for (open, close) in [("$$", "$$"), ("\\[", "\\]"), ("\\(", "\\)"), ("$", "$")] {
        if t.len() >= open.len() + close.len() && t.starts_with(open) && t.ends_with(close) {
            t = t[open.len()..t.len() - close.len()].trim();
            break;
        }
    }
    t.to_owned()
}

/// Text of an element with formulas as `$…$`, for titles, tables and references.
fn plain(e: &Element) -> String {
    let mut out = String::new();
    for node in &e.children {
        match node {
            Node::Text(t) => out.push_str(t),
            Node::Element(c) => match c.name.as_str() {
                "inline-formula" | "tex-math" | "math" | "disp-formula" => {
                    let latex = formula_latex(c);
                    if !latex.is_empty() {
                        out.push_str(&format!("${latex}$"));
                    }
                }
                "alternatives" => {
                    if let Some(pick) = c.child("tex-math").or_else(|| c.child("math")) {
                        out.push_str(&format!("${}$", formula_latex(pick)));
                    } else {
                        out.push_str(&plain(c));
                    }
                }
                "break" => out.push(' '),
                "fn" | "inline-graphic" | "graphic" => {}
                // `<surname>Ahmed</surname><given-names>R</given-names>` → `Ahmed R`.
                "name" => {
                    let parts: Vec<String> = c
                        .elements()
                        .map(|p| squash(&plain(p)))
                        .filter(|p| !p.is_empty())
                        .collect();
                    out.push_str(&parts.join(" "));
                }
                _ => out.push_str(&plain(c)),
            },
        }
    }
    out
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn authors(meta: &Element) -> Vec<String> {
    let mut contribs = Vec::new();
    meta.find_all("contrib", &mut contribs);
    contribs
        .into_iter()
        .filter(|c| c.attr("contrib-type").is_none_or(|t| t == "author"))
        .filter_map(|c| {
            if let Some(name) = c.find("name") {
                let given = name.child("given-names").map(|g| squash(&g.text()));
                let surname = name.child("surname").map(|s| squash(&s.text()));
                let full = [given, surname]
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                return (!full.is_empty()).then_some(full);
            }
            c.find("collab")
                .or_else(|| c.find("string-name"))
                .map(|n| squash(&n.text()))
                .filter(|n| !n.is_empty())
        })
        .collect()
}

/// A reference as one line of text.
fn reference_text(r: &Element) -> String {
    let citation = r
        .find("mixed-citation")
        .or_else(|| r.find("element-citation"))
        .or_else(|| r.find("nlm-citation"));
    let Some(citation) = citation else {
        return squash(&plain(r));
    };
    if citation.name == "mixed-citation" {
        return squash(&plain(citation));
    }
    // A structured citation: authors, then the parts in order, separated by periods.
    let mut parts: Vec<String> = Vec::new();
    let mut pages = String::new();
    let mut volume = String::new();
    for el in citation.elements() {
        match el.name.as_str() {
            "person-group" => {
                let names: Vec<String> = el
                    .elements()
                    .map(|n| match (n.child("surname"), n.child("given-names")) {
                        (Some(s), Some(g)) => {
                            format!("{} {}", squash(&s.text()), squash(&g.text()))
                        }
                        _ => squash(&n.text()),
                    })
                    .filter(|n| !n.is_empty())
                    .collect();
                if !names.is_empty() {
                    parts.push(names.join(", "));
                }
            }
            "volume" => volume = squash(&el.text()),
            "issue" => volume = format!("{volume}({})", squash(&el.text())),
            "fpage" => pages = squash(&el.text()),
            "lpage" => pages = format!("{pages}–{}", squash(&el.text())),
            "pub-id" if el.attr("pub-id-type") == Some("doi") => {
                parts.push(format!("doi:{}", squash(&el.text())));
            }
            "comment" | "pub-id" | "object-id" | "ext-link" | "uri" | "date-in-citation" => {}
            _ => {
                let t = squash(&plain(el));
                if !t.is_empty() {
                    parts.push(t);
                }
            }
        }
    }
    match (volume.is_empty(), pages.is_empty()) {
        (false, false) => parts.push(format!("{volume}:{pages}")),
        (false, true) => parts.push(volume),
        (true, false) => parts.push(pages),
        (true, true) => {}
    }
    parts
        .into_iter()
        .map(|p| p.trim_end_matches('.').to_owned())
        .collect::<Vec<_>>()
        .join(". ")
        + "."
}

/// A table as Markdown: first row as the header, cells as plain text.
fn table_markdown(table: &Element) -> String {
    let mut rows: Vec<&Element> = Vec::new();
    table.find_all("tr", &mut rows);
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|tr| {
            tr.elements()
                .filter(|c| c.name == "td" || c.name == "th")
                .map(|c| squash(&plain(c)).replace('|', "\\|"))
                .collect()
        })
        .filter(|r: &Vec<String>| !r.is_empty())
        .collect();
    let width = cells.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 {
        return String::new();
    }
    let line = |row: &[String]| {
        let mut padded: Vec<&str> = row.iter().map(String::as_str).collect();
        padded.resize(width, "");
        format!("| {} |", padded.join(" | "))
    };
    let mut out = Vec::new();
    for (i, row) in cells.iter().enumerate() {
        out.push(line(row));
        if i == 0 {
            out.push(format!("|{}", "---|".repeat(width)));
        }
    }
    out.join("\n")
}

fn script_char(c: char, sup: bool) -> Option<char> {
    const SUP: [(char, char); 16] = [
        ('0', '⁰'),
        ('1', '¹'),
        ('2', '²'),
        ('3', '³'),
        ('4', '⁴'),
        ('5', '⁵'),
        ('6', '⁶'),
        ('7', '⁷'),
        ('8', '⁸'),
        ('9', '⁹'),
        ('+', '⁺'),
        ('-', '⁻'),
        ('−', '⁻'),
        ('(', '⁽'),
        (')', '⁾'),
        ('n', 'ⁿ'),
    ];
    const SUB: [(char, char); 15] = [
        ('0', '₀'),
        ('1', '₁'),
        ('2', '₂'),
        ('3', '₃'),
        ('4', '₄'),
        ('5', '₅'),
        ('6', '₆'),
        ('7', '₇'),
        ('8', '₈'),
        ('9', '₉'),
        ('+', '₊'),
        ('-', '₋'),
        ('−', '₋'),
        ('(', '₍'),
        (')', '₎'),
    ];
    let table: &[(char, char)] = if sup { &SUP } else { &SUB };
    table.iter().find(|(from, _)| *from == c).map(|(_, to)| *to)
}

fn escape_tex(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            '\\' => "\\backslash ".to_owned(),
            '{' | '}' | '%' | '#' | '&' | '_' | '$' => format!("\\{c}"),
            '^' => "\\^{}".to_owned(),
            '~' => "\\~{}".to_owned(),
            c => c.to_string(),
        })
        .collect()
}
