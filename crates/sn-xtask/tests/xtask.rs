use sn_xtask::docs::validate_markdown_doc;
use sn_xtask::plan::{PlanItem, PlanModel, detect_cycles, render_readme, validate_model};
use std::collections::BTreeMap;
use std::path::Path;

#[test]
fn docs_rejects_banned_ste_verbs_and_contractions() {
    let md = "# Sample\n\n* **Author:** Sarvex\n* **Version:** `0.0.1`\n* **Status:** Active\n* **Standard:** ASD-STE100 Issue 9\n\nWe don't utilize this flag to ensure speed.\n";
    let mut errors = Vec::new();
    validate_markdown_doc(
        Path::new("."),
        Path::new("design/sample.md"),
        "design/sample.md",
        md,
        "0.0.1",
        &mut errors,
    );
    assert!(errors.iter().any(|e| e.contains("don't")));
    assert!(errors.iter().any(|e| e.contains("utilize")));
    assert!(errors.iter().any(|e| e.contains("ensure")));
}

#[test]
fn docs_allows_banned_words_inside_code_and_urls() {
    let md = "# Sample\n\n* **Author:** Sarvex\n* **Version:** `0.0.1`\n* **Status:** Active\n* **Standard:** ASD-STE100 Issue 9\n\nUse `utilize` and see [doc](https://example.com/ensure-it's-fine).\n";
    let mut errors = Vec::new();
    validate_markdown_doc(
        Path::new("."),
        Path::new("design/sample.md"),
        "design/sample.md",
        md,
        "0.0.1",
        &mut errors,
    );
    assert!(errors.is_empty(), "unexpected errors: {errors:?}");
}

#[test]
fn docs_rejects_bare_arxiv_and_mermaid_html() {
    let md = "# Sample\n\n* **Author:** Sarvex\n* **Version:** `0.0.1`\n* **Status:** Active\n* **Standard:** ASD-STE100 Issue 9\n\nSee arXiv:2310.06770.\n\n```mermaid\nflowchart LR\n    A[\"line<br/>two\"] --> B[\"ok\"]\n```\n";
    let mut errors = Vec::new();
    validate_markdown_doc(
        Path::new("."),
        Path::new("design/sample.md"),
        "design/sample.md",
        md,
        "0.0.1",
        &mut errors,
    );
    assert!(errors.iter().any(|e| e.contains("arXiv:2310.06770")));
    assert!(errors.iter().any(|e| e.contains("<br/>")));
}

#[test]
fn plan_detects_dependency_cycle() {
    let mut adj = BTreeMap::new();
    adj.insert("a", vec!["b"]);
    adj.insert("b", vec!["c"]);
    adj.insert("c", vec!["a"]);
    let err = detect_cycles(&adj);
    assert!(err.is_err());
}

#[test]
fn plan_validates_and_renders_readme() {
    let model = PlanModel {
        epics: vec![PlanItem {
            key: "e-v01".to_owned(),
            kind: "epic".to_owned(),
            title: "Bootstrap".to_owned(),
            status: "todo".to_owned(),
            priority: "p0".to_owned(),
            epic: String::new(),
            milestone: "v0.1.0".to_owned(),
            depends_on: Vec::new(),
            satisfies_gates: Vec::new(),
            rel_path: "./epics/e-v01.md".to_owned(),
        }],
        tasks: vec![PlanItem {
            key: "t-ebnf".to_owned(),
            kind: "task".to_owned(),
            title: "Sync EBNF grammar".to_owned(),
            status: "todo".to_owned(),
            priority: "p0".to_owned(),
            epic: "e-v01".to_owned(),
            milestone: "v0.1.0".to_owned(),
            depends_on: Vec::new(),
            satisfies_gates: vec!["G2".to_owned()],
            rel_path: "./tasks/t-ebnf.md".to_owned(),
        }],
    };
    assert!(validate_model(&model).is_ok());
    let tpl = "<!-- srx:plan:start:summary -->\n<!-- srx:plan:end:summary -->\n<!-- srx:plan:start:epics -->\n<!-- srx:plan:end:epics -->\n<!-- srx:plan:start:dag -->\n<!-- srx:plan:end:dag -->\n<!-- srx:plan:start:kanban -->\n<!-- srx:plan:end:kanban -->\n";
    let out = render_readme(tpl, &model);
    assert!(out.is_ok());
    if let Ok(text) = out {
        assert!(text.contains("Sync EBNF grammar"));
        assert!(text.contains("flowchart TD"));
    }
}
