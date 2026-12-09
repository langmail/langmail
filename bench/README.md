# Comparison: stdlib `email` + `html2text` against langmail

`compare.py` runs every email in `fixtures/` and `bench/corpus/` through two
pipelines and counts the tokens each one produces:

- **stdlib + html2text:** `email.message_from_bytes(raw, policy=policy.default)`,
  the `From`, `To`, `Subject` and `Date` headers (the ones `to_llm_context`
  prints), `msg.get_body(("html", "plain"))` (HTML before plain text, like the
  default, but the HTML part itself inside `multipart/related`) and `html2text.html2text()` with its defaults (78-column wrapping,
  links kept) on an HTML body.
- **langmail:** `to_llm_context(preprocess(raw))`, built from this checkout.

Tokens are counted with tiktoken's `o200k_base` encoding. Versions are pinned
in `requirements.txt`, and the script prints the Python, html2text and
tiktoken versions above the table so a run can be compared with another.

## Run it

With the Python dev setup from [CONTRIBUTING.md](../CONTRIBUTING.md) (a
`.venv` at the repo root, or any active virtualenv), from the repo root:

```bash
bench/run.sh
```

It installs the pinned packages, builds the local binding with
`maturin develop` (cargo recompiles only what changed) and prints a Markdown
table. tiktoken downloads `o200k_base` once on the first run.

To see both outputs for one email, for example the reply thread where the new
message contradicts a quoted older one:

```bash
bench/run.sh --show payment-hold-thread
```

## Corpus

`fixtures/*.eml` are the anonymized emails the library's tests use
(newsletters, login and notification mail, a German reply thread).
`bench/corpus/*.eml` adds synthetic reply threads, with invented names and
reserved `.example` domains:

- `payment-hold-thread.eml`: Gmail HTML reply, the new message holds a payment
  the quoted one asked for.
- `rescheduled-review.eml`: plain-text `>`-quoted chain, the new message moves
  a meeting the quotes still schedule.
- `outlook-scope-change.eml`: Outlook HTML reply (`From:`/`Sent:` headers),
  the new message cuts a scope the quote still lists. langmail does not strip
  this quote yet (https://github.com/langmail/langmail/issues/78).
