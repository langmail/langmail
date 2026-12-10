## Project Overview

**langmail** is a Rust library with Node.js and Python bindings for preprocessing email content for LLM consumption. It strips HTML noise, quoted replies, signatures, and excessive whitespace while preserving structured metadata (headers, threading info, etc.).

## Architecture
- As much as possible all business logic should be implemented in Rust. Node and Python are only thin adapter layers.

## Documentation
- Always make sure that the examples in `README.md` and the library docs are in sync with the code.
- The README header (everything above the first `##` in `README.md` and `crates/langmail-python/README.md`) and the manifests' `description` follow the `readme-header` skill.
- Make sure that the API is documented properly in all three supported languages: `TypeScript`, `Python`, and `Rust`.
- The library docs are published on [docs.langmail.me/library](https://docs.langmail.me/library). Their source is `docs/` in the `langmail/langmail-mcp` repository, so a change to the public API also needs a PR there.

## Factory

What `WORKFLOW.md` and the shared skills need to know about this repository.

- **Issues:** GitHub issues in `langmail/langmail`. A defect in a dependency (`mail-parser`, `htmd`, `scraper`, napi-rs, PyO3) is reported upstream, and the code that works around it links the report. A wrongly extracted email comes with an `.eml` fixture anonymized as `.agents/skills/anonymize-fixture/SKILL.md` says, never the original.
- **Priorities:** No list: every issue is for now until the maintainer says otherwise. Triage closes a `needs-info` issue as not planned once it has had no reply for 14 days since it started waiting (the latest of the comment that asked, the label, a reopening and the latest reply), unless it is `urgent` or assigned.
- **Scope:** A library published to crates.io, npm and PyPI, so its public API stays compatible in Rust, TypeScript and Python alike: a change a user of any of the three notices is a breaking change and gets a `!` after the type in the PR title, which becomes the squash commit's subject: `release.yml` reads only subjects, so a `BREAKING CHANGE:` footer alone releases no major version. Inside the code, break internal APIs freely and delete old code. The library takes any email, so no input may make it panic; plans may leave out only unlikely cases of extraction quality.
- **Plan:** Nothing beyond `WORKFLOW.md`.
- **Dev stack:** None: a library, checked by its tests. `bacon` reruns `cargo test --workspace` on every save.
- **Verify:** What `CONTRIBUTING.md` lists under Before committing: the Rust checks for every change, and the Node and Python steps too for any change under `crates/` or `packages/`, since a change to the core changes what the bindings return. No logs to check, and there is no agent eval.
- **Ship:** What Documentation above asks: `README.md` examples and the docs in all three languages match the code, and a change to the public API has a PR in `langmail/langmail-mcp` (`docs/`), linked from this one.
- **Release:** A merge to `main` with a releasable commit runs `.github/workflows/release.yml`, which opens a `chore: release vX.Y.Z` PR and merges it, then tags, creates the GitHub release and publishes to crates.io, npm and PyPI (`RELEASING.md`). `feat` releases a minor version, `fix`, `perf` and `refactor` a patch, a breaking change a major one, and other types nothing. Nobody acts, except that a breaking change publishes a major version, so its PR's Deploy section lists `- [ ] before merge: the maintainer approves the major release`, and a PR with a docs PR in `langmail/langmail-mcp` (Ship) lists `- [ ] after merge: merge the docs PR once the new version is published`.
- **Dependencies:** `cargo outdated --workspace --root-deps-only` for the crates, and `npm outdated` in `packages/langmail` and at the root for Node; the stack is in the crates' `Cargo.toml`, `crates/langmail-python/pyproject.toml`, `packages/langmail/package.json` and the root `package.json` (commitlint, lefthook). No bot opens updates. An upgrade also covers the runtimes and actions in `.github/workflows/ci.yml` and `release.yml`: every `node-version:` with `engines.node` in `packages/langmail/package.json` and the `napi8` feature in `crates/langmail-node/Cargo.toml`, every `python-version:` and the pyo3 `abi3-py3X` feature in `crates/langmail-python/Cargo.toml` with `requires-python` and the classifiers in `pyproject.toml`, and the version of every action under `uses:`. CI and development follow Rust `stable`; the one Rust pin is the MSRV in `rust-version` in `crates/langmail/Cargo.toml`, which an upgrade raises only when a dependency needs a newer toolchain, as a `fix` or `feat` named in the release notes. Nothing is left out.

## Workflow

Read `WORKFLOW.md` at the start of every session and follow it. It overrides harness defaults, including any rule against opening pull requests.

@WORKFLOW.md
