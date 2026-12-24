//! XLIFF 2.1 export and import of a paper's translations, for translation tools outside
//! PaperZ. The library stays the source of truth: the file is only another place to edit.
//!
//! [`write`] gives one `<file>` for the paper (`original` = its doc ID), one `<group>` per
//! section and one `<unit>` per translatable unit (a heading, paragraph, caption or figure
//! label; never an equation or code block), with one segment. A placeholder becomes `<ph>`,
//! its original content in `<originalData>`; a formatting pair becomes `<pc>`. Both may be
//! neither copied nor deleted. A translation is the target, `state="translated"` with
//! `subState` `paperz:machine` or `paperz:human`; a unit without one has no target and
//! `state="initial"`. The `mda` metadata of a unit carries, read-only, the boxes its original
//! took on the PDF's pages, and the target as written, so that the importer can tell what the
//! translator changed.
//!
//! [`read`] gives back each unit's target with `⟦…⟧` tokens. It does not check them against
//! the paper: the caller saves through `edits::save_human_translation`, which does.

use std::collections::{BTreeMap, HashMap};

use schemars::JsonSchema;
use serde::Serialize;

use crate::jats::dom::{self, Element, Node};
use crate::layout::{Layout, UnitLayout};
use crate::library::StoredTranslation;
use crate::placeholder::{self, Mark, PlaceholderId, style};
use crate::schema::{Document, PlaceholderKind, Section};
use crate::translation::TranslationOrigin;

pub const XLIFF_NS: &str = "urn:oasis:names:tc:xliff:document:2.0";
pub const MDA_NS: &str = "urn:oasis:names:tc:xliff:metadata:2.0";
pub const SOURCE_LANGUAGE: &str = "en";
pub const TARGET_LANGUAGE: &str = "vi";
const HUMAN: &str = "paperz:human";
const MACHINE: &str = "paperz:machine";
/// The metadata group holding the target as written.
const EXPORTED: &str = "paperz:exported";
const LAYOUT: &str = "paperz:layout";
const REGION: &str = "paperz:region";

/// The XLIFF of `doc` with its current `translations` (by unit ID), and the places of its
/// units on the PDF's pages when the paper was read from a PDF.
pub fn write(
    doc: &Document,
    translations: &BTreeMap<String, StoredTranslation>,
    layout: Option<&Layout>,
) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<xliff xmlns=\"{XLIFF_NS}\" xmlns:mda=\"{MDA_NS}\" version=\"2.1\" \
         srcLang=\"{SOURCE_LANGUAGE}\" trgLang=\"{TARGET_LANGUAGE}\">\n"
    ));
    out.push_str(&format!(
        "  <file id=\"f1\" original=\"{}\">\n",
        attr(&doc.doc_id)
    ));
    if layout.is_some() {
        out.push_str(&format!(
            "    <mda:metadata>\n      <mda:metaGroup category=\"{LAYOUT}\">\n        \
             <mda:meta type=\"unit\">pt</mda:meta>\n        \
             <mda:meta type=\"origin\">top-left</mda:meta>\n        \
             <mda:meta type=\"rotation\">degrees counter-clockwise</mda:meta>\n      \
             </mda:metaGroup>\n    </mda:metadata>\n"
        ));
    }
    if !doc.title.trim().is_empty() {
        out.push_str(&format!(
            "    <notes>\n      <note category=\"title\">{}</note>\n    </notes>\n",
            text(&doc.title)
        ));
    }
    for (n, section) in doc.sections.iter().enumerate() {
        let units = units(section);
        if units.is_empty() {
            continue;
        }
        let name = if section.heading.trim().is_empty() {
            String::new()
        } else {
            format!(
                " name=\"{}\"",
                attr(&placeholder::strip(&section.heading, "…"))
            )
        };
        out.push_str(&format!("    <group id=\"g{}\"{name}>\n", n + 1));
        for (id, source) in units {
            let place = layout.and_then(|l| l.unit(&id));
            write_unit(&mut out, doc, &id, source, translations.get(&id), place);
        }
        out.push_str("    </group>\n");
    }
    out.push_str("  </file>\n</xliff>\n");
    out
}

/// The translatable units of `section` in reading order, with their source text.
fn units(section: &Section) -> Vec<(String, &str)> {
    let heading = section
        .translatable_heading()
        .map(|text| (section.heading_id(), text));
    let blocks = section.blocks.iter().flat_map(|b| {
        let own = b.translatable_text().map(|text| (b.id().to_owned(), text));
        let labels = b.labels().iter().map(|l| (l.id.clone(), l.text.as_str()));
        own.into_iter().chain(labels)
    });
    heading.into_iter().chain(blocks).collect()
}

fn write_unit(
    out: &mut String,
    doc: &Document,
    id: &str,
    source: &str,
    translation: Option<&StoredTranslation>,
    place: Option<&UnitLayout>,
) {
    out.push_str(&format!("      <unit id=\"{}\">\n", attr(id)));
    let regions = place.map_or(&[][..], |p| p.regions.as_slice());
    if !regions.is_empty() || translation.is_some() {
        out.push_str("        <mda:metadata>\n");
        if !regions.is_empty() {
            out.push_str(&format!(
                "          <mda:metaGroup category=\"{LAYOUT}\" appliesTo=\"source\">\n"
            ));
            for r in regions {
                out.push_str(&format!(
                    "            <mda:metaGroup category=\"{REGION}\">\
                     <mda:meta type=\"page\">{}</mda:meta>\
                     <mda:meta type=\"x0\">{:.2}</mda:meta>\
                     <mda:meta type=\"top\">{:.2}</mda:meta>\
                     <mda:meta type=\"x1\">{:.2}</mda:meta>\
                     <mda:meta type=\"bottom\">{:.2}</mda:meta>\
                     <mda:meta type=\"fontSize\">{:.2}</mda:meta>\
                     <mda:meta type=\"lines\">{}</mda:meta>",
                    r.page, r.x0, r.top, r.x1, r.bottom, r.size, r.lines
                ));
                if let Some(drawn) = place.and_then(|p| p.drawn.as_ref())
                    && drawn.rotation != 0
                {
                    out.push_str(&format!(
                        "<mda:meta type=\"rotation\">{}</mda:meta>",
                        drawn.rotation
                    ));
                }
                out.push_str("</mda:metaGroup>\n");
            }
            out.push_str("          </mda:metaGroup>\n");
        }
        if let Some(t) = translation {
            out.push_str(&format!(
                "          <mda:metaGroup category=\"{EXPORTED}\" appliesTo=\"target\">\
                 <mda:meta type=\"target\">{}</mda:meta></mda:metaGroup>\n",
                text(&t.text)
            ));
        }
        out.push_str("        </mda:metadata>\n");
    }
    let mut data = BTreeMap::new();
    let source_xml = inline(doc, source, &mut data);
    let target_xml = translation.map(|t| inline(doc, &t.text, &mut data));
    if !data.is_empty() {
        out.push_str("        <originalData>\n");
        for (id, value) in &data {
            out.push_str(&format!(
                "          <data id=\"{}\">{}</data>\n",
                attr(id),
                text(value)
            ));
        }
        out.push_str("        </originalData>\n");
    }
    match translation {
        Some(t) => {
            let sub = match t.origin {
                TranslationOrigin::Human => HUMAN,
                TranslationOrigin::Machine => MACHINE,
            };
            out.push_str(&format!(
                "        <segment state=\"translated\" subState=\"{sub}\">\n"
            ));
        }
        None => out.push_str("        <segment state=\"initial\">\n"),
    }
    out.push_str(&format!("          <source>{source_xml}</source>\n"));
    if let Some(target) = target_xml {
        out.push_str(&format!("          <target>{target}</target>\n"));
    }
    out.push_str("        </segment>\n      </unit>\n");
}

/// `content` (text with `⟦…⟧` tokens) as XLIFF inline content. The original of each
/// placeholder is added to `data`, by its data ID.
fn inline(doc: &Document, content: &str, data: &mut BTreeMap<String, String>) -> String {
    let marks = placeholder::marks(content);
    let paired = well_nested(&marks);
    let mut out = String::new();
    let mut rest = content;
    let mut seen: HashMap<PlaceholderId, u32> = HashMap::new();
    // The inline IDs of the open `sc` codes, when the pairs are not well nested.
    let mut open: Vec<(PlaceholderId, String)> = Vec::new();
    for mark in marks {
        let token = mark.token();
        let Some((before, after)) = rest.split_once(&token) else {
            continue;
        };
        out.push_str(&text(before));
        rest = after;
        let base = mark.id.to_string();
        if mark.closing {
            if paired {
                out.push_str("</pc>");
            } else if let Some(at) = open.iter().rposition(|(id, _)| *id == mark.id) {
                let (_, sc) = open.remove(at);
                out.push_str(&format!("<ec startRef=\"{}\"/>", attr(&sc)));
            } else {
                let id = inline_id(&mut seen, mark.id);
                out.push_str(&format!(
                    "<ec id=\"{}\" isolated=\"yes\" canCopy=\"no\" canDelete=\"no\"/>",
                    attr(&id)
                ));
            }
            continue;
        }
        let id = inline_id(&mut seen, mark.id);
        if mark.id.kind == PlaceholderKind::Format {
            let sub = doc
                .placeholders
                .get(&base)
                .and_then(|p| format_sub_type(&p.value))
                .map(|s| format!(" subType=\"{s}\""))
                .unwrap_or_default();
            if paired {
                out.push_str(&format!(
                    "<pc id=\"{}\" type=\"fmt\"{sub} canCopy=\"no\" canDelete=\"no\">",
                    attr(&id)
                ));
            } else {
                out.push_str(&format!(
                    "<sc id=\"{}\" type=\"fmt\"{sub} canCopy=\"no\" canDelete=\"no\"/>",
                    attr(&id)
                ));
                open.push((mark.id, id));
            }
            continue;
        }
        let data_ref = match doc.placeholders.get(&base) {
            Some(p) => {
                let data_id = format!("d{base}");
                data.insert(data_id.clone(), p.value.clone());
                format!(" dataRef=\"{}\"", attr(&data_id))
            }
            None => String::new(),
        };
        out.push_str(&format!(
            "<ph id=\"{}\"{data_ref} type=\"{}\" canCopy=\"no\" canDelete=\"no\"/>",
            attr(&id),
            ph_type(mark.id.kind)
        ));
    }
    out.push_str(&text(rest));
    out
}

/// Whether each closing mark closes the latest open pair and every pair is closed.
fn well_nested(marks: &[Mark]) -> bool {
    let mut stack = Vec::new();
    for m in marks.iter().filter(|m| m.id.kind.is_paired()) {
        if m.closing {
            if stack.pop() != Some(m.id) {
                return false;
            }
        } else {
            stack.push(m.id);
        }
    }
    stack.is_empty()
}

/// The inline ID of the next use of `id`: `M1`, then `M1_2`… (IDs are unique in a
/// `<source>` or `<target>`).
fn inline_id(seen: &mut HashMap<PlaceholderId, u32>, id: PlaceholderId) -> String {
    let n = seen.entry(id).or_insert(0);
    *n += 1;
    if *n == 1 {
        id.to_string()
    } else {
        format!("{id}_{n}")
    }
}

fn format_sub_type(value: &str) -> Option<&'static str> {
    match value {
        style::BOLD => Some("xlf:b"),
        style::ITALIC => Some("xlf:i"),
        style::UNDERLINE => Some("xlf:u"),
        _ => None,
    }
}

/// The XLIFF type of a standalone code: `link` for what points elsewhere, `other` for
/// formulas and code.
fn ph_type(kind: PlaceholderKind) -> &'static str {
    match kind {
        PlaceholderKind::Citation | PlaceholderKind::Ref | PlaceholderKind::Url => "link",
        _ => "other",
    }
}

/// `s` as element content: XML's specials escaped, characters XML 1.0 cannot hold as `<cp>`.
fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            c if !xml_char(c) => out.push_str(&format!("<cp hex=\"{:04X}\"/>", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// `s` as an attribute value; characters XML 1.0 cannot hold are left out.
fn attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            c if !xml_char(c) => {}
            c => out.push(c),
        }
    }
    out
}

fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// One `<file>` of an XLIFF document.
#[derive(Debug, Clone, PartialEq)]
pub struct XliffFile {
    /// Its `original`: for a file PaperZ wrote, the paper's doc ID.
    pub original: Option<String>,
    pub units: Vec<XliffUnit>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct XliffUnit {
    pub id: String,
    /// The target with `⟦…⟧` tokens; `None` if the unit has none.
    pub target: Result<Option<String>, XliffProblem>,
    /// The target the file was written with, if PaperZ wrote it with one.
    pub exported: Option<String>,
}

/// Why a unit's target cannot be read back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum XliffProblem {
    /// An inline code PaperZ did not write, or one whose ID was changed.
    UnknownCode { code: String },
    /// Some of the unit's segments have a target and others not.
    Incomplete,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum XliffError {
    #[error("not XML: {0}")]
    Xml(String),
    #[error("not an XLIFF 2 document")]
    NotXliff,
}

/// The units of every `<file>` of `xml`, an XLIFF 2.x document.
pub fn read(xml: &str) -> Result<Vec<XliffFile>, XliffError> {
    let root = dom::parse(xml).map_err(XliffError::Xml)?;
    if root.name != "xliff" || !root.attr("version").is_some_and(|v| v.starts_with("2.")) {
        return Err(XliffError::NotXliff);
    }
    Ok(root
        .children_named("file")
        .map(|file| {
            let mut found = Vec::new();
            file.find_all("unit", &mut found);
            XliffFile {
                original: file.attr("original").map(str::to_owned),
                units: found.into_iter().filter_map(read_unit).collect(),
            }
        })
        .collect())
}

fn read_unit(unit: &Element) -> Option<XliffUnit> {
    let id = unit.attr("id")?.to_owned();
    let exported = unit.child("metadata").and_then(|m| {
        let mut groups = Vec::new();
        m.find_all("metaGroup", &mut groups);
        groups
            .into_iter()
            .filter(|g| g.attr("category") == Some(EXPORTED))
            .flat_map(|g| g.children_named("meta"))
            .find(|meta| meta.attr("type") == Some("target"))
            .map(Element::text)
    });
    Some(XliffUnit {
        id,
        target: read_target(unit),
        exported,
    })
}

/// The unit's segments' targets joined in order, with what lies between them.
fn read_target(unit: &Element) -> Result<Option<String>, XliffProblem> {
    let mut out = String::new();
    let (mut with, mut without) = (0, 0);
    for part in unit.elements() {
        match part.name.as_str() {
            "segment" => match part.child("target") {
                Some(target) => {
                    with += 1;
                    read_inline(target, &mut out)?;
                }
                None => without += 1,
            },
            "ignorable" => {
                if let Some(content) = part.child("target").or_else(|| part.child("source")) {
                    read_inline(content, &mut out)?;
                }
            }
            _ => {}
        }
    }
    match (with, without) {
        (0, _) => Ok(None),
        (_, 0) => Ok(Some(out)),
        _ => Err(XliffProblem::Incomplete),
    }
}

fn read_inline(element: &Element, out: &mut String) -> Result<(), XliffProblem> {
    for node in &element.children {
        let e = match node {
            Node::Text(t) => {
                out.push_str(t);
                continue;
            }
            Node::Element(e) => e,
        };
        let unknown = || XliffProblem::UnknownCode {
            code: match e.attr("id").or_else(|| e.attr("startRef")) {
                Some(id) => format!("<{} {id}>", e.name),
                None => format!("<{}>", e.name),
            },
        };
        match e.name.as_str() {
            "ph" => {
                let id = code_id(e.attr("id"))
                    .or_else(|| code_id(e.attr("dataRef").and_then(|d| d.strip_prefix('d'))))
                    .filter(|id| id.kind != PlaceholderKind::Format)
                    .ok_or_else(unknown)?;
                out.push_str(&id.token());
            }
            "pc" => {
                let id = format_id(e.attr("id")).ok_or_else(unknown)?;
                out.push_str(&id.token());
                read_inline(e, out)?;
                out.push_str(&id.close_token());
            }
            "sc" => {
                let id = format_id(e.attr("id")).ok_or_else(unknown)?;
                out.push_str(&id.token());
            }
            "ec" => {
                let id =
                    format_id(e.attr("startRef").or_else(|| e.attr("id"))).ok_or_else(unknown)?;
                out.push_str(&id.close_token());
            }
            "cp" => {
                let c = e
                    .attr("hex")
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .and_then(char::from_u32)
                    .ok_or_else(unknown)?;
                out.push(c);
            }
            // An annotation keeps its text; segment markers have none.
            "mrk" => read_inline(e, out)?,
            "sm" | "em" => {}
            _ => return Err(unknown()),
        }
    }
    Ok(())
}

/// The placeholder an inline ID written by [`inline_id`] stands for.
fn code_id(id: Option<&str>) -> Option<PlaceholderId> {
    let id = id?;
    let base = id.split_once('_').map_or(id, |(base, _)| base);
    base.parse().ok()
}

fn format_id(id: Option<&str>) -> Option<PlaceholderId> {
    code_id(id).filter(|id| id.kind == PlaceholderKind::Format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Region;
    use crate::schema::{Block, Placeholder, Source, SourceKind};

    fn doc() -> Document {
        let mut placeholders = BTreeMap::new();
        let mut put = |id: &str, kind, value: &str| {
            placeholders.insert(
                id.to_owned(),
                Placeholder {
                    kind,
                    value: value.to_owned(),
                },
            );
        };
        put("M1", PlaceholderKind::MathInline, "\\(x < y\\)");
        put("C1", PlaceholderKind::Citation, "\\cite{a}");
        put("F1", PlaceholderKind::Format, style::BOLD);
        put("F2", PlaceholderKind::Format, style::ITALIC);
        let section = Section {
            id: "s1".to_owned(),
            heading: "Method & ⟦M1⟧".to_owned(),
            level: 1,
            blocks: vec![
                paragraph(
                    "s1.b1",
                    "We use ⟦M1⟧ as in ⟦C1⟧, a ⟦F1⟧bold ⟦F2⟧idea⟦/F2⟧⟦/F1⟧.",
                ),
                serde_json::from_value::<Block>(serde_json::json!({
                    "type": "equation", "id": "s1.b2", "latex": "x"
                }))
                .unwrap_or_else(|e| panic!("equation: {e}")),
                paragraph("s1.b3", "Untranslated\u{1}text"),
            ],
        };
        Document {
            schema_version: crate::schema::SCHEMA_VERSION,
            doc_id: "sha256:abc".into(),
            source: Source {
                kind: SourceKind::PdfFull,
                reference: "p.pdf".to_owned(),
            },
            title: "A paper".into(),
            authors: vec![],
            sections: vec![section],
            placeholders,
            references: vec![],
        }
    }

    fn paragraph(id: &str, text: &str) -> Block {
        serde_json::from_value(serde_json::json!({"type": "paragraph", "id": id, "text": text}))
            .unwrap_or_else(|e| panic!("paragraph: {e}"))
    }

    fn stored(text: &str, origin: TranslationOrigin) -> StoredTranslation {
        StoredTranslation {
            text: text.to_owned(),
            origin,
            model: None,
            prompt_version: None,
            mode: None,
            status: crate::translation::TranslationStatus::Ok,
        }
    }

    fn translations() -> BTreeMap<String, StoredTranslation> {
        BTreeMap::from([
            (
                "s1.h".to_owned(),
                stored("Phương pháp & ⟦M1⟧", TranslationOrigin::Machine),
            ),
            (
                "s1.b1".to_owned(),
                stored(
                    "Ta dùng ⟦M1⟧ như ⟦C1⟧, một ⟦F1⟧ý ⟦F2⟧hay⟦/F2⟧⟦/F1⟧ và ⟦M1⟧.",
                    TranslationOrigin::Human,
                ),
            ),
        ])
    }

    fn written() -> String {
        write(&doc(), &translations(), None)
    }

    #[test]
    fn units_become_xliff_with_codes_and_their_originals() {
        let xml = written();
        assert!(xml.contains("version=\"2.1\" srcLang=\"en\" trgLang=\"vi\""));
        assert!(xml.contains("<file id=\"f1\" original=\"sha256:abc\">"));
        assert!(xml.contains("<group id=\"g1\" name=\"Method &amp; …\">"));
        // The heading, then the paragraphs; never the equation.
        assert!(xml.contains("<unit id=\"s1.h\">"));
        assert!(!xml.contains("s1.b2"));
        assert!(xml.contains(
            "<source>We use <ph id=\"M1\" dataRef=\"dM1\" type=\"other\" canCopy=\"no\" \
             canDelete=\"no\"/> as in <ph id=\"C1\" dataRef=\"dC1\" type=\"link\" canCopy=\"no\" \
             canDelete=\"no\"/>, a <pc id=\"F1\" type=\"fmt\" subType=\"xlf:b\" canCopy=\"no\" \
             canDelete=\"no\">bold <pc id=\"F2\" type=\"fmt\" subType=\"xlf:i\" canCopy=\"no\" \
             canDelete=\"no\">idea</pc></pc>.</source>"
        ));
        assert!(xml.contains("<data id=\"dM1\">\\(x &lt; y\\)</data>"));
        // A formula used twice in the target has two inline IDs.
        assert!(xml.contains("và <ph id=\"M1_2\" dataRef=\"dM1\""));
        assert!(xml.contains("<segment state=\"translated\" subState=\"paperz:human\">"));
        assert!(xml.contains("<segment state=\"translated\" subState=\"paperz:machine\">"));
        assert!(xml.contains(
            "<mda:meta type=\"target\">Ta dùng ⟦M1⟧ như ⟦C1⟧, một ⟦F1⟧ý ⟦F2⟧hay⟦/F2⟧⟦/F1⟧ và ⟦M1⟧.</mda:meta>"
        ));
        // A unit without a translation has no target, and a character XML cannot hold is a `cp`.
        assert!(xml.contains(
            "<segment state=\"initial\">\n          <source>Untranslated<cp hex=\"0001\"/>text</source>\n        </segment>"
        ));
        assert!(!xml.contains("\r"));
    }

    #[test]
    fn what_was_written_reads_back_as_it_was() {
        let files = read(&written()).unwrap_or_else(|e| panic!("read: {e}"));
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].original.as_deref(), Some("sha256:abc"));
        let units = &files[0].units;
        let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["s1.h", "s1.b1", "s1.b3"]);
        for unit in units {
            let stored = translations().get(&unit.id).map(|t| t.text.clone());
            assert_eq!(unit.target, Ok(stored.clone()), "{}", unit.id);
            assert_eq!(unit.exported, stored, "{}", unit.id);
        }
    }

    #[test]
    fn the_places_of_a_pdf_paper_go_into_metadata() {
        let layout = Layout {
            pages: vec![],
            units: vec![UnitLayout {
                id: "s1.b1".into(),
                regions: vec![Region {
                    page: 2,
                    x0: 72.0,
                    top: 100.5,
                    x1: 300.0,
                    bottom: 180.25,
                    size: 10.0,
                    indent: 0.0,
                    lines: 5,
                    bold: false,
                    color: None,
                }],
                label: None,
                drawn: None,
            }],
            figures: vec![],
            contents: vec![],
        };
        let xml = write(&doc(), &translations(), Some(&layout));
        assert!(xml.contains("<mda:meta type=\"origin\">top-left</mda:meta>"));
        assert!(xml.contains(
            "<mda:metaGroup category=\"paperz:region\"><mda:meta type=\"page\">2</mda:meta>\
             <mda:meta type=\"x0\">72.00</mda:meta><mda:meta type=\"top\">100.50</mda:meta>\
             <mda:meta type=\"x1\">300.00</mda:meta><mda:meta type=\"bottom\">180.25</mda:meta>"
        ));
        // Read-only: the reader takes only the targets.
        let files = read(&xml).unwrap_or_else(|e| panic!("read: {e}"));
        assert_eq!(files[0].units.len(), 3);
    }

    #[test]
    fn targets_of_other_tools_read_as_tokens() {
        let xml = r#"<?xml version="1.0"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="vi">
 <file id="x" original="sha256:abc">
  <unit id="s1.b1">
   <segment><source>a</source><target>Một <sc id="F1"/>đậm<ec startRef="F1"/> <ph id="M1_2"/> <mrk id="m1" type="term">từ</mrk></target></segment>
   <ignorable><source> </source></ignorable>
   <segment><source>b</source><target>hai <ph id="x9" dataRef="dC1"/>&amp;<cp hex="1F600"/></target></segment>
  </unit>
  <unit id="s1.b3"><segment><source>a</source><target>x</target></segment><segment><source>b</source></segment></unit>
  <unit id="s1.b4"><segment><source>a</source><target>x <ph id="Q1"/></target></segment></unit>
  <unit id="s1.b5"><segment><source>a</source><target>x <pc id="M1">y</pc></target></segment></unit>
  <unit id="s1.b6"><segment><source>a</source></segment></unit>
 </file>
</xliff>"#;
        let files = read(xml).unwrap_or_else(|e| panic!("read: {e}"));
        let units = &files[0].units;
        assert_eq!(
            units[0].target,
            Ok(Some("Một ⟦F1⟧đậm⟦/F1⟧ ⟦M1⟧ từ hai ⟦C1⟧&😀".to_owned()))
        );
        assert_eq!(units[0].exported, None);
        assert_eq!(units[1].target, Err(XliffProblem::Incomplete));
        assert_eq!(
            units[2].target,
            Err(XliffProblem::UnknownCode {
                code: "<ph Q1>".into()
            })
        );
        assert_eq!(
            units[3].target,
            Err(XliffProblem::UnknownCode {
                code: "<pc M1>".into()
            })
        );
        assert_eq!(units[4].target, Ok(None));
    }

    #[test]
    fn other_files_are_refused() {
        assert_eq!(
            read("<xliff version=\"1.2\"><file/></xliff>"),
            Err(XliffError::NotXliff)
        );
        assert_eq!(read("<html/>"), Err(XliffError::NotXliff));
        assert!(matches!(read("<xliff version="), Err(XliffError::Xml(_))));
    }

    #[test]
    fn pairs_that_are_not_nested_are_written_as_start_and_end_codes() {
        let mut data = BTreeMap::new();
        let xml = inline(&doc(), "a ⟦F1⟧b ⟦F2⟧c⟦/F1⟧ d⟦/F2⟧", &mut data);
        assert_eq!(
            xml,
            "a <sc id=\"F1\" type=\"fmt\" subType=\"xlf:b\" canCopy=\"no\" canDelete=\"no\"/>b \
             <sc id=\"F2\" type=\"fmt\" subType=\"xlf:i\" canCopy=\"no\" canDelete=\"no\"/>c\
             <ec startRef=\"F1\"/> d<ec startRef=\"F2\"/>"
        );
        let back = format!(
            "<xliff version=\"2.1\"><file><unit id=\"u\"><segment><source/><target>{xml}</target></segment></unit></file></xliff>"
        );
        let files = read(&back).unwrap_or_else(|e| panic!("read: {e}"));
        assert_eq!(
            files[0].units[0].target,
            Ok(Some("a ⟦F1⟧b ⟦F2⟧c⟦/F1⟧ d⟦/F2⟧".to_owned()))
        );
    }
}
