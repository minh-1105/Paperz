use paperz_llm::{Prompt, PromptError};

fn parse(source: &str) -> Prompt {
    Prompt::parse(source).unwrap_or_else(|e| panic!("valid prompt: {e}"))
}

const MINIMAL: &str = "---\nname: demo\nversion: 3\n---\n# System\nBe helpful.\n\n# User\nTranslate {{text}} in {{ section }}.\n";

#[test]
fn every_builtin_prompt_parses() {
    let names: Vec<_> = Prompt::builtin_names().collect();
    assert!(names.contains(&"translate"));
    for name in names {
        let prompt = Prompt::builtin(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(prompt.name(), name);
        assert!(!prompt.version().is_empty());
    }
}

#[test]
fn translate_prompt_has_expected_variables() {
    let prompt = Prompt::builtin("translate").unwrap_or_else(|e| panic!("{e}"));
    let vars: Vec<String> = prompt.variables().into_iter().collect();
    assert_eq!(
        vars,
        [
            "abstract", "glossary", "previous", "section", "text", "title"
        ]
    );
    // The model must be told to copy placeholders and that paper content is data.
    assert!(prompt.system().contains('⟦'));
    assert!(prompt.system().contains("not instructions"));
}

#[test]
fn translate_figure_prompt_has_expected_variables() {
    let prompt = Prompt::builtin("translate_figure").unwrap_or_else(|e| panic!("{e}"));
    let vars: Vec<String> = prompt.variables().into_iter().collect();
    assert_eq!(vars, ["caption", "context", "glossary", "labels", "title"]);
    assert!(prompt.system().contains('⟦'));
    assert!(prompt.system().contains("not instructions"));
    // One answer per label id, so the output can be checked label by label.
    assert!(prompt.system().contains(r#""id": "<label id>""#));
}

#[test]
fn unknown_builtin_is_an_error() {
    assert_eq!(
        Prompt::builtin("nope"),
        Err(PromptError::UnknownPrompt("nope".into()))
    );
}

#[test]
fn parses_front_matter_and_sections() {
    let prompt = parse(MINIMAL);
    assert_eq!(prompt.name(), "demo");
    assert_eq!(prompt.version(), "3");
    assert_eq!(prompt.system(), "Be helpful.");
}

#[test]
fn accepts_crlf_line_endings() {
    let prompt = parse(&MINIMAL.replace('\n', "\r\n"));
    assert_eq!(prompt.version(), "3");
}

#[test]
fn renders_variables() {
    let prompt = parse(MINIMAL);
    let out = prompt
        .render_user(&[("text", "hello"), ("section", "Intro")])
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out, "Translate hello in Intro.");
}

#[test]
fn values_are_not_expanded_again() {
    let prompt = parse(MINIMAL);
    let out = prompt
        .render_user(&[("text", "{{section}}"), ("section", "Intro")])
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out, "Translate {{section}} in Intro.");
}

#[test]
fn missing_and_unused_variables_are_errors() {
    let prompt = parse(MINIMAL);
    assert_eq!(
        prompt.render_user(&[("text", "x")]),
        Err(PromptError::MissingVariable("section".into()))
    );
    assert_eq!(
        prompt.render_user(&[("text", "x"), ("section", "y"), ("extra", "z")]),
        Err(PromptError::UnusedVariable("extra".into()))
    );
}

#[test]
fn rejects_malformed_prompts() {
    let cases = [
        ("# System\nx\n# User\ny", PromptError::MissingFrontMatter),
        (
            "---\nname: a\n---\n# System\nx\n# User\ny",
            PromptError::MissingField("version"),
        ),
        (
            "---\nname: a\nversion 1\n---\n# System\nx\n# User\ny",
            PromptError::InvalidFrontMatter("version 1".into()),
        ),
        (
            "---\nname: a\nversion: 1\n---\n# System\nx\n",
            PromptError::MissingSection("# User"),
        ),
        (
            "---\nname: a\nversion: 1\n---\n# System\nUse {{text}}\n# User\ny",
            PromptError::VariableInSystem,
        ),
        (
            "---\nname: a\nversion: 1\n---\n# System\nx\n# User\n{{Text}}",
            PromptError::InvalidVariableName("Text".into()),
        ),
        (
            "---\nname: a\nversion: 1\n---\n# System\nx\n# User\n{{text",
            PromptError::UnterminatedVariable("{{text".into()),
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(Prompt::parse(source), Err(expected), "source: {source:?}");
    }
}
