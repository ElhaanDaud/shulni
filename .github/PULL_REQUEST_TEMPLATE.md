## Summary

State the single logical change in this pull request.

## Related Issue, Plan Task, or ADR

* Issue or task: Refs #<issue> (use `Refs #n`, never `Fixes #n`, so issues close only after `origin/main` CI turns green)
* ADR or spec:

## Compliance Checklist

* [ ] Commits are atomic, SSH-signed, and carry `Signed-off-by:` DCO 1.1 trailers ([DCO](../DCO)).
* [ ] Core code obeys sole `Apache-2.0` (`Apache-2.0 WITH LLVM-exception` applies strictly to `crates/sn-base`).
* [ ] Runtime crates preserve `#![forbid(unsafe_code)]`, `SN-INV-01`, and zero external dependencies in `sn-xtask`.
* [ ] Zero code, prompts, templates, or schemas come from excluded or all-rights-reserved repositories.
* [ ] Zero copyrighted ASD-STE100 dictionary files appear in this change.
* [ ] Prose follows ASD-STE100 Issue 9 rules and Mermaid diagrams use `flowchart TD` or `flowchart LR`.
* [ ] Every arXiv reference links to `https://arxiv.org/abs/<id>`.

## Verification

List commands run and observed results (`cargo xtask docs check`, `plan check`, `agents check`, `gates check`, `site check`).
