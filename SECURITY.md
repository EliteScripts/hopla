# Security

Report vulnerabilities through GitHub private vulnerability reporting, not public issues.

- `hopla audit` reads build configuration only. It writes and sends nothing.
- Recipes modify only `Cargo.toml` and `.cargo/config.toml` (HCS-022), declaratively (HCS-021), with an engine-owned byte backup (HCS-023).
- Third-party code is built only in a throwaway container: no host secrets, no network while measuring (HCS-041).
- Catalog content is untrusted until `verified`. Every recipe and evidence file is hashed in `catalog/index.json`.
- Automated AI uses API keys with provider-side spending caps, never personal subscriptions (HCS-051).
