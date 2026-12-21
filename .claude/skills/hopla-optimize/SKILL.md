---
name: hopla-optimize
description: Find and apply the HOPLA catalog recipe for a Cargo build finding, with consent, engine-owned rollback and verification. Use after /hopla-audit or when asked to speed up Rust builds.
---
1. `hopla audit <path>`: each finding names a recipe and its computed status.
2. `hopla apply <id> --path <path>`: dry run, prints the exact diff. Show it; wait for consent.
3. `verified`: `hopla apply <id> --path <path> --yes` (it builds and tests, and undoes the change on failure). `tested`: say the gain is unproven; add `--allow-unproven` only if the user agrees. Lower statuses are refused by the engine.
4. Never edit the files yourself. Undo: `hopla rollback <id> --path <path>` (refuses if files changed since; `--force` only with consent).
5. Claim gains only from catalog evidence ("measured on <project>"), never for the user's project without `/hopla-benchmark`.
