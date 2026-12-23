---
name: triage
description: Triage failing C11 conformance, Miri, sn-site, or G0-G17 gate checks into plan tasks.
---

Read the exact failing test output, compiler diagnostic, or workflow log.
Classify the issue as `Mechanical`, `SignatureWidening`, `CapabilityChange`, `StaleHandle`, `SplitRequired`, or `PqcUnsafe`.
Link each actionable defect to a `plan/tasks/` item and its affected `.srx/gates.yaml` gate ID.
Record deferred items in `DEFERRED.md` with an explicit exit criterion and owner milestone.
