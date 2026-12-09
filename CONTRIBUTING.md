# Contributing to langmail

Thanks for your interest in contributing! This guide covers the dev setup and the checks you should run before opening a PR.

## Repository layout

- `crates/langmail/` — the core Rust library (MIME parsing, quote/signature stripping, HTML → Markdown, CTA extraction)
- `crates/langmail-node/` — Node.js bindings via [napi-rs](https://napi.rs/)
- `crates/langmail-python/` — Python bindings via [PyO3](https://pyo3.rs/) / [maturin](https://www.maturin.rs/)
- `packages/langmail/` — the published npm package (contains the committed, generated `index.js` + `index.d.ts`)
- The library docs live on [docs.langmail.me/library](https://docs.langmail.me/library); their source is `docs/` in [`langmail/langmail-mcp`](https://github.com/langmail/langmail-mcp)

## Dev setup

```bash
git clone https://github.com/langmail/langmail.git
cd langmail
cargo build --workspace
```

To work on the **Node bindings**, also:

```bash
cd packages/langmail
npm install
npm run build:debug
```

To work on the **Python bindings**, also (mirrors what CI does — venv at the repo root):

```bash
python -m venv .venv && source .venv/bin/activate
pip install maturin pytest mypy
cd crates/langmail-python && maturin develop
```

## Before committing

Run the same checks CI runs:

```bash
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace -- -D warnings
```

If you changed anything under `crates/` or `packages/`, also rebuild and test the Node package, and commit the regenerated `native.js` and `native.d.ts` if they changed. `index.js` and `index.d.ts` are written by hand: a new public binding goes on their allow-list.

```bash
cd packages/langmail && npm run build:debug && npm test
```

And rebuild the Python extension before its tests (in the venv from Dev setup). `crates/langmail-python/langmail.pyi` is written by hand too: a change to a Python binding updates it, and `tests/test_stub.py` checks it with `mypy.stubtest`.

```bash
(cd crates/langmail-python && maturin develop) && pytest crates/langmail-python/tests/ -v
```

## Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org/) — the changelog is grouped by prefix automatically:

- `feat:` — new feature
- `fix:` — bug fix
- `refactor:` — internal change, no behavior change
- `docs:` — documentation only
- `test:` — tests only
- `chore:` — tooling, release, dependencies

## Documentation

The library docs (introduction, installation, quick start, concepts and the API reference) are on [docs.langmail.me/library](https://docs.langmail.me/library). Their source is `docs/` in [`langmail/langmail-mcp`](https://github.com/langmail/langmail-mcp), so open a PR there when a change touches the public API. Keep the examples in `README.md` in sync here.
