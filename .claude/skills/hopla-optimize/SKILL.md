---
name: hopla-optimize
description: Find and apply the HOPLA catalog recipe for a Cargo build finding, with consent, engine-owned rollback and verification. Use after /hopla-audit or when asked to speed up Rust builds.
---
1. `hopla catalog search <words>`, then `hopla catalog status`. Load one recipe only: `hopla catalog get <id>`.
2. `verified`: apply as specified. `tested` or lower: tell the user it is unproven, and apply only as an experiment.
3. Show the exact TOML change before writing. Wait for consent.
4. Apply exactly the recipe `apply` ops (Cargo.toml / .cargo/config.toml only). Keep a copy of the original files for rollback.
5. Run the recipe `verify` commands. On failure, restore the originals.
6. Offer `/hopla-benchmark`. Without evidence, say "expected", never "achieved".
