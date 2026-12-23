use paperz_core::schema::{
    Block, Document, LabelAlign, LabelKind, PlaceholderKind, SCHEMA_VERSION, SourceKind,
    document_json_schema, label_id,
};

const SAMPLE: &str = include_str!("data/sample_document.json");

fn sample() -> Document {
    serde_json::from_str(SAMPLE).unwrap_or_else(|e| panic!("sample document must parse: {e}"))
}

#[test]
fn schema_roundtrip() {
    let doc = sample();
    let json = serde_json::to_value(&doc).unwrap_or_else(|e| panic!("serialize: {e}"));
    let original: serde_json::Value =
        serde_json::from_str(SAMPLE).unwrap_or_else(|e| panic!("parse: {e}"));
    assert_eq!(json, original, "serialize(deserialize(x)) must equal x");

    let again: Document = serde_json::from_value(json).unwrap_or_else(|e| panic!("reparse: {e}"));
    assert_eq!(again, doc);
}

#[test]
fn sample_parses_into_expected_shape() {
    let doc = sample();
    assert_eq!(doc.schema_version, SCHEMA_VERSION);
    assert_eq!(doc.source.kind, SourceKind::ArxivLatex);
    assert_eq!(doc.source.reference, "2401.01234v2");

    let blocks = &doc.sections[0].blocks;
    let ids: Vec<&str> = blocks.iter().map(Block::id).collect();
    assert_eq!(ids, ["s1.b1", "s1.b2", "s1.b3", "s1.b4", "s1.b5"]);

    assert_eq!(doc.placeholders["M1"].kind, PlaceholderKind::MathInline);
    assert_eq!(doc.placeholders["C1"].kind, PlaceholderKind::Citation);
}

#[test]
fn equation_and_code_are_never_translatable() {
    let doc = sample();
    for block in &doc.sections[0].blocks {
        let translatable = block.translatable_text().is_some();
        match block {
            Block::Equation { .. } | Block::Code { .. } => assert!(!translatable, "{}", block.id()),
            Block::Paragraph { .. } => assert!(translatable, "{}", block.id()),
            Block::Figure { caption, .. } | Block::Table { caption, .. } => {
                assert_eq!(translatable, caption.is_some(), "{}", block.id())
            }
        }
    }
}

#[test]
fn figure_labels_parse_with_their_box() {
    let doc = sample();
    let figure = &doc.sections[0].blocks[2];
    let labels = figure.labels();
    assert_eq!(labels.len(), 2);
    assert_eq!(labels[0].id, label_id(figure.id(), 1));
    assert_eq!(labels[0].kind, LabelKind::Vector);
    assert_eq!(labels[0].align, Some(LabelAlign::Center));
    assert_eq!(labels[0].rotation, Some(90.0));
    assert_eq!(labels[0].bbox.as_ref().map(|b| b.page), Some(1));
    assert_eq!(labels[1].kind, LabelKind::Tikz);
    assert!(labels[1].bbox.is_none());
    // A table's cells are labels too.
    let cells = doc.sections[0].blocks[3].labels();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].text, "Model");
    // Other blocks have none, and a figure without labels writes no `labels` key.
    assert!(doc.sections[0].blocks[0].labels().is_empty());
    let bare: Block = serde_json::from_str(r#"{"id": "s1.b9", "type": "figure"}"#)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(bare.labels().is_empty());
    let json = serde_json::to_string(&bare).unwrap_or_else(|e| panic!("{e}"));
    assert!(!json.contains("labels"), "{json}");
}

#[test]
fn documents_of_older_schema_versions_still_load() {
    for version in [2, 3] {
        let old = SAMPLE.replace(
            "\"schema_version\": 4",
            &format!("\"schema_version\": {version}"),
        );
        let doc: Document = serde_json::from_str(&old).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(doc.schema_version, version);
    }
}

#[test]
fn placeholder_prefixes_are_distinct() {
    let kinds = [
        PlaceholderKind::MathInline,
        PlaceholderKind::Citation,
        PlaceholderKind::Ref,
        PlaceholderKind::Url,
        PlaceholderKind::CodeInline,
    ];
    let prefixes: std::collections::HashSet<char> = kinds.iter().map(|k| k.prefix()).collect();
    assert_eq!(prefixes.len(), kinds.len());
}

#[test]
fn unknown_block_type_is_rejected() {
    let bad = r#"{"id": "s1.b1", "type": "poem", "text": "…"}"#;
    assert!(serde_json::from_str::<Block>(bad).is_err());
}

#[test]
fn generated_schema_file_is_up_to_date() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schema/document.schema.json"
    );
    let on_disk = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {path}: {e}; run `cargo run -p xtask -- gen-schema`"));
    let on_disk: serde_json::Value =
        serde_json::from_str(&on_disk).unwrap_or_else(|e| panic!("parse {path}: {e}"));
    assert_eq!(
        on_disk,
        document_json_schema(),
        "schema/document.schema.json is stale; run `cargo run -p xtask -- gen-schema`"
    );
}
