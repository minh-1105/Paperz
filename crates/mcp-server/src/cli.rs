//! The command line: running the server, and the commands with which the user sets up
//! the LLMs until the app has a settings screen. They are not MCP tools: an external
//! agent must not choose where paper text is sent.

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use anyhow::{Context, bail};
use paperz_core::library::Library;
use paperz_core::translation::TranslationMode;
use paperz_llm::{KeyStore, ModelRef, ProviderKind};
use paperz_pipeline::config;

pub const USAGE: &str = "\
usage: mcp-server --data-dir <dir> [--pdf-parser <program>]  run the MCP server
       mcp-server show-config --data-dir <dir>
       mcp-server set-model <draft|careful> <provider>::<model> --data-dir <dir>
       mcp-server set-model review <provider>::<model>|same --data-dir <dir>
                                     the model that reviews careful translations
       mcp-server set-ollama-url <url> --data-dir <dir>
       mcp-server set-key <provider>                        reads the key from stdin
       mcp-server delete-key <provider>
PAPERZ_DATA_DIR can be set instead of --data-dir.
--pdf-parser is the PDF sidecar, needed for arXiv papers without LaTeX source;
by default the pdf-parser next to mcp-server, as the installed app has it.
Providers: anthropic, openai, gemini, ollama (ollama needs no key).";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// The library, and the PDF sidecar if there is one.
    Serve(PathBuf, Option<PathBuf>),
    Configure(PathBuf, Setting),
    SetKey(ProviderKind),
    DeleteKey(ProviderKind),
}

/// Commands on the settings of one library.
#[derive(Debug, PartialEq, Eq)]
pub enum Setting {
    Show,
    Model(TranslationMode, ModelRef),
    /// `None`: the translation model reviews.
    ReviewModel(Option<ModelRef>),
    OllamaUrl(String),
}

/// Parses the arguments; `env_dir` is the value of `PAPERZ_DATA_DIR`.
pub fn parse(
    args: impl IntoIterator<Item = String>,
    env_dir: Option<OsString>,
) -> anyhow::Result<Command> {
    let mut args = args.into_iter();
    let mut words = Vec::new();
    let mut dir = None;
    let mut pdf_parser = None;
    while let Some(arg) = args.next() {
        let option = match arg.as_str() {
            "--data-dir" => &mut dir,
            "--pdf-parser" => &mut pdf_parser,
            _ => {
                words.push(arg);
                continue;
            }
        };
        match args.next() {
            Some(value) if !value.is_empty() && option.is_none() => {
                *option = Some(PathBuf::from(value));
            }
            _ => bail!(USAGE),
        }
    }
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let setting = match words[..] {
        ["set-key", provider] => return Ok(Command::SetKey(provider.parse()?)),
        ["delete-key", provider] => return Ok(Command::DeleteKey(provider.parse()?)),
        [] => None,
        ["show-config"] => Some(Setting::Show),
        ["set-model", "review", "same"] => Some(Setting::ReviewModel(None)),
        ["set-model", "review", model] => Some(Setting::ReviewModel(Some(model.parse()?))),
        ["set-model", mode, model] => {
            let Some(mode) = TranslationMode::from_db(mode) else {
                bail!("unknown mode {mode:?}: use draft or careful");
            };
            Some(Setting::Model(mode, model.parse()?))
        }
        ["set-ollama-url", url] => Some(Setting::OllamaUrl(url.to_owned())),
        _ => bail!(USAGE),
    };
    let dir: PathBuf = match dir.or_else(|| env_dir.filter(|d| !d.is_empty()).map(Into::into)) {
        Some(dir) => dir,
        None => bail!("no library directory given\n{USAGE}"),
    };
    match setting {
        None => Ok(Command::Serve(dir, pdf_parser)),
        Some(setting) if pdf_parser.is_none() => Ok(Command::Configure(dir, setting)),
        Some(_) => bail!(USAGE),
    }
}

/// Stores the key on the first line of `input`.
pub fn set_key(
    keys: &dyn KeyStore,
    provider: ProviderKind,
    input: impl BufRead,
) -> anyhow::Result<()> {
    let line = match input.lines().next() {
        Some(line) => line.context("cannot read the key from stdin")?,
        None => String::new(),
    };
    Ok(keys.set(provider, &line)?)
}

/// Applies `setting`, then writes the resulting configuration. Keys are never shown.
pub async fn configure(
    library: &Library,
    keys: &dyn KeyStore,
    setting: Setting,
    mut out: impl Write,
) -> anyhow::Result<()> {
    let store = library.store();
    match setting {
        Setting::Show => {}
        Setting::Model(mode, model) => config::set_model(store, mode, &model).await?,
        Setting::ReviewModel(model) => config::set_review_model(store, model.as_ref()).await?,
        Setting::OllamaUrl(url) => config::set_ollama_url(store, &url).await?,
    }
    for mode in [TranslationMode::Draft, TranslationMode::Careful] {
        let model = config::model(store, mode).await?;
        let model = model.map_or_else(|| "not set".to_owned(), |m| m.to_string());
        writeln!(out, "{:<13}{model}", format!("{}:", mode.as_str()))?;
    }
    let review = config::review_model(store).await?;
    let review = review.map_or_else(|| "same as careful".to_owned(), |m| m.to_string());
    writeln!(out, "{:<13}{review}", "review:")?;
    writeln!(
        out,
        "{:<13}{}",
        "ollama url:",
        config::ollama_url(store).await?
    )?;
    for kind in ProviderKind::ALL.into_iter().filter(|k| k.needs_key()) {
        let state = match keys.get(kind) {
            Ok(Some(_)) => "key set".to_owned(),
            Ok(None) => "no key".to_owned(),
            Err(e) => e.to_string(),
        };
        writeln!(out, "{:<13}{state}", format!("{kind}:"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use paperz_llm::MemoryKeys;

    use super::*;

    fn parsed(args: &[&str], env: Option<&str>) -> anyhow::Result<Command> {
        parse(args.iter().map(ToString::to_string), env.map(Into::into))
    }

    #[test]
    fn parses_every_command() {
        let model: ModelRef = "ollama::m".parse().unwrap_or_else(|e| panic!("{e}"));
        let review = Setting::ReviewModel(Some(model.clone()));
        let cases = [
            (
                &["set-model", "review", "ollama::m", "--data-dir", "d"][..],
                Command::Configure("d".into(), review),
            ),
            (
                &["set-model", "review", "same"],
                Command::Configure("env".into(), Setting::ReviewModel(None)),
            ),
            (&["--data-dir", "d"][..], Command::Serve("d".into(), None)),
            (&[], Command::Serve("env".into(), None)),
            (
                &["--pdf-parser", "p", "--data-dir", "d"],
                Command::Serve("d".into(), Some("p".into())),
            ),
            (
                &["set-key", "openai"],
                Command::SetKey(ProviderKind::OpenAi),
            ),
            (
                &["delete-key", "gemini"],
                Command::DeleteKey(ProviderKind::Gemini),
            ),
            (
                &["show-config"],
                Command::Configure("env".into(), Setting::Show),
            ),
            (
                &["set-model", "draft", "ollama::m", "--data-dir", "d"],
                Command::Configure("d".into(), Setting::Model(TranslationMode::Draft, model)),
            ),
            (
                &["set-ollama-url", "http://h"],
                Command::Configure("env".into(), Setting::OllamaUrl("http://h".into())),
            ),
        ];
        for (args, expected) in cases {
            let command = parsed(args, Some("env")).unwrap_or_else(|e| panic!("{args:?}: {e}"));
            assert_eq!(command, expected);
        }
    }

    #[test]
    fn rejects_bad_arguments() {
        for args in [
            &["show-config"][..],
            &["set-key"],
            // A key on the command line would end up in the shell history.
            &["set-key", "openai", "sk-1"],
            &["set-key", "groq"],
            &["set-model", "fast", "ollama::m", "--data-dir", "d"],
            &["set-model", "draft", "m", "--data-dir", "d"],
            &["--data-dir", "a", "--data-dir", "b"],
            &["--data-dir", "a", "--pdf-parser"],
            // It only means something to the server.
            &["show-config", "--data-dir", "a", "--pdf-parser", "p"],
        ] {
            assert!(parsed(args, None).is_err(), "{args:?}");
        }
    }

    #[tokio::test]
    async fn shows_the_configuration_without_keys() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let library = Library::open(dir.path())
            .await
            .unwrap_or_else(|e| panic!("open: {e}"));
        let keys = MemoryKeys::default();
        set_key(&keys, ProviderKind::Anthropic, &b" secret-1 \r\nrest"[..])
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            keys.get(ProviderKind::Anthropic),
            Ok(Some("secret-1".to_owned()))
        );
        assert!(set_key(&keys, ProviderKind::OpenAi, &b""[..]).is_err());

        let model = "ollama::m".parse().unwrap_or_else(|e| panic!("{e}"));
        let mut out = Vec::new();
        let setting = Setting::Model(TranslationMode::Draft, model);
        configure(&library, &keys, setting, &mut out)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            String::from_utf8_lossy(&out),
            "draft:       ollama::m\n\
             careful:     not set\n\
             review:      same as careful\n\
             ollama url:  http://localhost:11434/\n\
             anthropic:   key set\n\
             openai:      no key\n\
             gemini:      no key\n"
        );
    }
}
