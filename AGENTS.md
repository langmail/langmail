## Project Overview

**langmail** is a Rust library with Node.js and Python bindings for preprocessing email content for LLM consumption. It strips HTML noise, quoted replies, signatures, and excessive whitespace while preserving structured metadata (headers, threading info, etc.).

## Architecture
- As much as possible all business logic should be implemented in Rust. Node and Python are only thin adapter layers.

## Documentation
- Always make sure that the examples in `README.md` and the library docs are in sync with the code.
- The README header (everything above the first `##` in `README.md` and `crates/langmail-python/README.md`) and the manifests' `description` follow the [`readme-header` skill](https://github.com/langmail/factory/blob/main/skills/readme-header/SKILL.md) in langmail/factory.
- Make sure that the API is documented properly in all three supported languages: `TypeScript`, `Python`, and `Rust`.
- The library docs are published on [docs.langmail.me/library](https://docs.langmail.me/library). Their source is `docs/` in the `langmail/langmail-mcp` repository, so a change to the public API also needs a PR there.

## Implementation
- After code changes always
  1. Run the `test`, `format` and `clippy` scripts.
  2. Fix any issues that arise.
  3. Spawn a team of expert subagents to review this work for multiple angles.
  4. The main agent then analyze the review findings for validity and decides which ones to fix.
  5. If fixes were made in step 4, repeat steps 1–2 once to verify — do not repeat the review.
  6. Once all tests pass, commit the changes to git using conventional commits. Do not commit prompt changes automatically.
  7. Then push and create a PR if none exists yet.
