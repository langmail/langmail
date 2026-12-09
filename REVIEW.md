# Review instructions

What matters in this repository. The review format, and what no review
reports, are in the prompt of langmail/factory's `review.yml`.

## What Important means here

Reserve Important for findings that would break behavior for a user of the
library in any of its three languages: email content dropped from or kept
in the output against the rules for quotes, signatures and HTML, a panic on
malformed or unusual input, a Node or Python binding that returns something
the Rust API does not, and public API changes without a breaking-change
commit.

## Always check

- Logic lives in `crates/langmail`; the bindings only convert types
- A change to the Node bindings commits the regenerated
  `packages/langmail/native.js` and `native.d.ts`, and a new public binding
  is added to the allow-list in `index.js` and `index.d.ts`
- A fix to extraction has a test with an `.eml` fixture, anonymized as
  `.agents/skills/anonymize-fixture/SKILL.md` says
- A breaking change has a `!` in the PR title, the only place
  `release.yml` reads it
