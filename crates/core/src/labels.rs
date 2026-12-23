//! What becomes of the words inside figures when a translated paper is written: set in
//! the figure, listed in a key with the caption, or kept as they are. Shared by the two
//! writers ([`crate::export::overlay`], [`crate::latex::inplace`]) and the reader's view.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::export::overlay::label_place;
use crate::layout::Layout;
use crate::library::StoredTranslation;
use crate::schema::{Block, FigureLabel, LabelKind, Section};

/// Introduces the key of a figure's labels after its caption.
pub(crate) const KEY_TITLE: &str = "Chữ trong hình:";

/// What to do with the translations of figure labels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelMode {
    /// In the figure where they fit, in the key after the caption where they do not.
    #[default]
    Place,
    /// All in the key; the figure keeps its original words.
    KeyOnly,
    /// Not at all.
    Keep,
}

/// Where a translated label goes with [`LabelMode::Place`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelPlacement {
    /// In the figure, in place of the original.
    Figure,
    /// In the key after the caption: there is no room for it in the figure.
    Key,
    /// Nowhere: the figure keeps the original words, because the user chose so
    /// ([`is_kept`]) or because there is neither room nor a caption to hold a key.
    Kept,
}

/// Whether a label keeps its original words: its translation is the source text, because
/// the user chose so ([`crate::edits::set_label_kept`]) or because the words are the same in
/// Vietnamese (a name, a code).
pub fn is_kept(source: &str, translation: &StoredTranslation) -> bool {
    translation.text.trim() == source.trim()
}

/// For every figure block with labels, the block whose caption holds their key: its own,
/// or the next figure's when it has none (the images of one LaTeX figure are blocks in a
/// row, with the caption on the last). Figures without such a caption are left out, and so
/// are tables: a cell without room keeps its words.
pub fn key_captions(sections: &[Section]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for section in sections {
        for (index, block) in section.blocks.iter().enumerate() {
            if block.labels().is_empty() {
                continue;
            }
            let holder = section.blocks[index..]
                .iter()
                .take_while(|b| matches!(b, Block::Figure { .. }))
                .find(|b| b.translatable_text().is_some());
            if let Some(holder) = holder {
                out.insert(block.id().to_owned(), holder.id().to_owned());
            }
        }
    }
    out
}

/// Where `label`'s translation goes, `has_key` telling whether a caption can hold a key.
/// The words of a drawing are always rewritten in its code.
pub fn placement(
    label: &FigureLabel,
    translation: &StoredTranslation,
    layout: Option<&Layout>,
    has_key: bool,
) -> LabelPlacement {
    if is_kept(&label.text, translation) {
        return LabelPlacement::Kept;
    }
    if label.kind == LabelKind::Tikz {
        return LabelPlacement::Figure;
    }
    // Without a recorded place neither writer knows the label.
    let Some(unit) = layout.and_then(|l| l.unit(&label.id)) else {
        return LabelPlacement::Kept;
    };
    let fits = match (&unit.drawn, unit.regions.first()) {
        (Some(drawn), Some(region)) => label_place(region, drawn, &translation.text).is_some(),
        _ => return LabelPlacement::Kept,
    };
    match (fits, has_key) {
        (true, _) => LabelPlacement::Figure,
        (false, true) => LabelPlacement::Key,
        (false, false) => LabelPlacement::Kept,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Drawn, Region, UnitLayout};
    use crate::translation::{TranslationOrigin, TranslationStatus};

    fn translation(text: &str, origin: TranslationOrigin) -> StoredTranslation {
        StoredTranslation {
            text: text.into(),
            origin,
            model: None,
            prompt_version: None,
            mode: None,
            status: TranslationStatus::Ok,
        }
    }

    fn label(id: &str, kind: LabelKind) -> FigureLabel {
        FigureLabel {
            id: id.into(),
            text: "Epoch".into(),
            kind,
            bbox: None,
            size: None,
            rotation: None,
            align: None,
        }
    }

    fn figure(id: &str, caption: Option<&str>, labels: Vec<FigureLabel>) -> Block {
        Block::Figure {
            id: id.into(),
            caption: caption.map(Into::into),
            asset: None,
            page: None,
            labels,
        }
    }

    fn layout(id: &str) -> Layout {
        Layout {
            units: vec![UnitLayout {
                id: id.into(),
                regions: vec![Region {
                    page: 1,
                    x0: 0.0,
                    top: 0.0,
                    x1: 30.0,
                    bottom: 9.0,
                    size: 9.0,
                    indent: 0.0,
                    color: None,
                    lines: 1,
                    bold: false,
                }],
                label: None,
                drawn: Some(Drawn {
                    rotation: 0,
                    align: Default::default(),
                    before: 0.0,
                    after: 0.0,
                    in_form: false,
                    in_line: false,
                }),
            }],
            ..Layout::default()
        }
    }

    #[test]
    fn a_label_goes_where_it_fits() {
        let l = label("s1.b1.l1", LabelKind::Vector);
        let layout = layout(&l.id);
        let short = translation("Vòng", TranslationOrigin::Machine);
        let long = translation("Số vòng huấn luyện mô hình", TranslationOrigin::Machine);
        let at = |t, layout, key| placement(&l, t, layout, key);
        assert_eq!(at(&short, Some(&layout), true), LabelPlacement::Figure);
        assert_eq!(at(&long, Some(&layout), true), LabelPlacement::Key);
        assert_eq!(at(&long, Some(&layout), false), LabelPlacement::Kept);
        assert_eq!(at(&short, None, true), LabelPlacement::Kept);
        // The same words in Vietnamese: the figure has them already.
        let same = translation("Epoch", TranslationOrigin::Machine);
        assert_eq!(at(&same, Some(&layout), true), LabelPlacement::Kept);
        // A drawing's words are rewritten in its code, whatever their length.
        let drawn = label("s1.b1.l1", LabelKind::Tikz);
        assert_eq!(
            placement(&drawn, &long, None, false),
            LabelPlacement::Figure
        );
    }

    #[test]
    fn a_copy_of_the_source_keeps_a_label() {
        let l = label("s1.b1.l1", LabelKind::Tikz);
        let human = translation("Epoch", TranslationOrigin::Human);
        let machine = translation("Epoch", TranslationOrigin::Machine);
        assert_eq!(placement(&l, &human, None, true), LabelPlacement::Kept);
        assert_eq!(placement(&l, &machine, None, true), LabelPlacement::Kept);
    }

    #[test]
    fn a_key_goes_with_the_next_caption_of_the_same_run_of_figures() {
        let one = |id: &str| vec![label(&format!("{id}.l1"), LabelKind::Vector)];
        let section = Section {
            id: "s1".into(),
            heading: "R".into(),
            level: 1,
            blocks: vec![
                figure("s1.b1", None, one("s1.b1")),
                figure("s1.b2", Some("Both."), one("s1.b2")),
                figure("s1.b3", None, one("s1.b3")),
                Block::Paragraph {
                    id: "s1.b4".into(),
                    text: "Text.".into(),
                    page: None,
                },
                figure("s1.b5", Some("Other."), vec![]),
            ],
        };
        let expected: BTreeMap<String, String> = [("s1.b1", "s1.b2"), ("s1.b2", "s1.b2")]
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
            .into();
        assert_eq!(key_captions(&[section]), expected);
    }
}
