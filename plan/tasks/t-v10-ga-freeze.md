<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v10-ga-freeze"
kind = "task"
title = "Freeze v1.0.0 grammar, ABI, registry, fuzz, and GTM"
status = "todo"
priority = "p2"
epic = "e-v10-ga-public"
depends_on = ["t-v04-selfhost"]

[ext]
milestone = "v1.0.0"
satisfies_gates = ["G8", "G9", "G10", "G16", "G17"]
```

# Freeze v1.0.0 grammar, ABI, registry, fuzz, and GTM

Run `72 h` soak, `10M` fuzz runs, CycloneDX `1.6` SBOM, `sigstore`/`DSSE` attestations, and public GTM launch.
