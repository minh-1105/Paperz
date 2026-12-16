//! Manual check of `latex::inplace` on real sources: parses a LaTeX project, "translates"
//! every unit with a marker (`VI[…]`, placeholders kept), rewrites the source in place and
//! reports how many units matched. With an output folder, writes the rewritten files there.
//!
//! `cargo run -p paperz-core --example in_place -- <source-dir> [main.tex] [out-dir]`

#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use paperz_core::latex::inplace::{InPlaceOptions, UnitState, translate_in_place};
use paperz_core::latex::{DirSource, LatexMeta, parse_project};
use paperz_core::library::StoredTranslation;
use paperz_core::translation::{TranslationOrigin, TranslationStatus};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(
        args.next()
            .ok_or("usage: in_place <source-dir> [main] [out]")?,
    );
    let main = args.next().unwrap_or_else(|| "main.tex".to_owned());
    let out_dir = args.next().map(PathBuf::from);
    let files = DirSource::new(&dir);
    let meta = LatexMeta {
        doc_id: "sha256:example".into(),
        source_ref: dir.display().to_string(),
    };
    let doc = parse_project(&files, &main, meta)?.document;
    let mut translations = BTreeMap::new();
    for section in &doc.sections {
        let units = section
            .translatable_heading()
            .map(|h| (section.heading_id(), h.to_owned()))
            .into_iter()
            .chain(section.blocks.iter().filter_map(|b| {
                b.translatable_text()
                    .map(|t| (b.id().to_owned(), t.to_owned()))
            }));
        for (id, text) in units {
            translations.insert(
                id,
                StoredTranslation {
                    text: format!("VI[{text}]"),
                    origin: TranslationOrigin::Machine,
                    model: None,
                    prompt_version: None,
                    mode: None,
                    status: TranslationStatus::Ok,
                },
            );
        }
    }
    let out = translate_in_place(
        &files,
        &main,
        &doc,
        &translations,
        &InPlaceOptions::default(),
    )?;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for unit in &out.units {
        *counts.entry(format!("{:?}", unit.state)).or_default() += 1;
        if unit.state != UnitState::Translated {
            println!("{:?} {}:{}", unit.state, unit.file, unit.line);
        }
    }
    let matched: std::collections::BTreeSet<&str> = out
        .units
        .iter()
        .filter_map(|u| u.block_id.as_deref())
        .collect();
    let missed: Vec<&String> = translations
        .keys()
        .filter(|id| !matched.contains(id.as_str()))
        .collect();
    println!("document units: {}", translations.len());
    println!("source units: {} {counts:?}", out.units.len());
    println!("document units never found in the source: {}", missed.len());
    for id in missed.iter().take(15) {
        let text = &translations[*id].text;
        println!("  {id}: {}", text.chars().take(90).collect::<String>());
    }
    if let Some(out_dir) = out_dir {
        for (file, text) in &out.files {
            let path = file
                .split('/')
                .fold(out_dir.clone(), |p, part| p.join(part));
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, text)?;
        }
    }
    Ok(())
}
