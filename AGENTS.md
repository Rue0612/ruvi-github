# Ruvi GitHub Agent Guidelines

Read `README.md`, `ruvi-plugin.toml` and `docs/decisions/` before changing an area. Code cites these rule numbers: never renumber them.

## Rules

1. **Permission first.** Explain and wait for approval before leaving the sandbox, using the network or installing anything.
2. **No known CVEs.** Run `cargo deny check` after every dependency change.
3. **Dependencies are a last resort.** Get approval first. Only well-known, maintained crates, never from git.
4. **Colors come from the theme.** Use Ruvi's named theme styles rather than hardcoded colors.
5. **The sign-in is a secret.** No `unsafe`, no telemetry. A token is a `Secret`: never shown, logged, or passed as an argument or an environment variable. It goes only to the addresses in `src/curl.rs`.
6. **Permissive licenses only,** as listed in `deny.toml`.
7. **Clean code,** KISS and YAGNI. Every option has a `config.toml` key under `[plugin.ruvi-github.config]`.
8. **No npm.** Use verified official binaries or `cargo install --locked`. Never call a system package manager.
9. **Small files and functions.** Up to 500 and 100 lines.
10. **It can never push or merge.** The App has only `Pull requests: write`, and `src/github.rs` refuses it with more. Never ask for `project-read`, `review` or `editor-read`: the plugin doesn't see code.
11. **Clippy pedantic, zero warnings.** Never use a bare `allow`.
12. **Never merge, force-push or change repository settings** without explicit approval.

## Workflow

- Security comes first. For any other design decision, recommend an option and wait. Ask one question at a time.
- Record decisions in `docs/decisions/`.
- Fix bugs by testing hypotheses, and add a regression test. No workarounds: fix the cause where it lives. If only a workaround is possible, say so and ask first.
- Say what a change does to a security rule, looser or stricter, before anybody merges it.
- Everything in the repository is in English.
- Show a screenshot of every UI change before opening its PR. Put the screenshots in the PR description. Screenshots in a PR, captions included, are always in English.
- Explain every PR that changes code, so that it reads as steps in Ruvi: put a `ruvi-review` block in its description, as Ruvi's [`:help pull-request-explanations`](https://github.com/Rue0612/ruvi/blob/main/crates/ruvi/docs/keys.md#explaining-a-pull-request-pull-request-explanations) says. After each push, bring it up to date, its `commit` too. A change that nobody explained still shows, as `Not explained`.
- Sign every commit. Hand over a PR only when CI is green.

## Checks

Linux only for now: CI and releases have no other platform.

- `./scripts/check.sh --fast`: formatting, 500-line file-size limit, and strict Clippy. `.githooks/pre-commit` runs the same; its header says how to install a copy. If you previously enabled `core.hooksPath`, clear it first with `git config --unset core.hooksPath`.
- `./scripts/check.sh`: full CI parity (use `--allow-missing-tools` if Rust 1.90 or `cargo-deny` is not installed locally).

Individual CI gates:

- `cargo fmt --all --check`
- 500-line Rust file-size check on all tracked `.rs` files (`git ls-files '*.rs'`)
- `cargo clippy --all-targets --locked -- -D warnings`
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked --document-private-items`
- `cargo test --locked`
- `RUSTUP_TOOLCHAIN=1.90 cargo check --locked` (MSRV from `Cargo.toml`)
- `cargo deny --locked check licenses bans sources` and `cargo deny --locked check advisories`
- `cargo build --release --locked`, `./target/release/ruvi-github --version`, and `./target/release/ruvi-github --help`
