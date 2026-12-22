---
name: review
description: Perform a cold multi-lens review against Shulni principles and invariants.
---

Inspect diffs read-only against `principles/` (`SN-P01` to `SN-P12`), `DEFERRED.md`, and `specs/`.
Check for lifetime leaks, hidden GC, C11 UB, `SN-INV-01` violations, and `edit-CAS` drift.
