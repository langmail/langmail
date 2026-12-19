<p align="center">
  <a href="https://langmail.me/?ref=langmail">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/langmail/.github/main/assets/wordmark-dark.svg">
      <img alt="Langmail" src="https://raw.githubusercontent.com/langmail/.github/main/assets/wordmark-light.svg" width="120">
    </picture>
  </a>
</p>

<h1 align="center">langmail</h1>

<p align="center">
  <b>Turns raw email into clean Markdown for LLMs, in Rust with Node.js and Python bindings.</b><br>
  It parses MIME messages or Gmail API responses, converts HTML to Markdown and strips quoted replies and signatures. Headers, threading and the signature come back as structured fields.
</p>

<p align="center">
  <a href="https://crates.io/crates/langmail"><img alt="crates.io" src="https://img.shields.io/crates/v/langmail?style=flat-square"></a>
  <a href="https://www.npmjs.com/package/langmail"><img alt="npm" src="https://img.shields.io/npm/v/langmail?style=flat-square"></a>
  <a href="https://pypi.org/project/langmail/"><img alt="PyPI" src="https://img.shields.io/pypi/v/langmail?style=flat-square"></a>
  <a href="https://github.com/langmail/langmail/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/langmail/langmail/ci.yml?branch=main&style=flat-square&label=CI"></a>
  <a href="https://github.com/langmail/langmail#license"><img alt="License" src="https://img.shields.io/crates/l/langmail?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://discord.gg/CabhN3xuyk"><img alt="Join us on Discord" src="https://img.shields.io/badge/Join%20us%20on%20Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" height="40"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="https://docs.langmail.me/library">Docs</a> ·
  <a href="https://langmail.me/?ref=langmail">Hosted version</a>
</p>

This raw email:

```text
From: Bob <bob@example.com>
To: Alice <alice@example.com>
Subject: Re: Launch date
Date: Mon, 15 Jan 2024 10:30:00 +0000
Content-Type: text/html; charset=utf-8

<p>Friday works. I'll send the <b>release notes</b> tonight.</p>
<p>-- <br>Bob</p>
<div class="gmail_quote">On Mon, Jan 15, 2024, Alice wrote:
<blockquote>Can we ship this week?</blockquote></div>
```

becomes this LLM context, with the quote and the signature gone:

```text
FROM: Bob <bob@example.com>
TO: Alice <alice@example.com>
SUBJECT: Re: Launch date
DATE: 2024-01-15T10:30:00Z
CONTENT:
Friday works. I'll send the **release notes** tonight.
```

## When to use langmail

Use it when email goes into a prompt: raw RFC 5322 messages (`.eml` files, IMAP or JMAP downloads, inbound webhooks with the full MIME source) or Gmail API messages fetched with `format: "full"`. It returns the new text of the message as Markdown, without quoted replies or the signature, and the headers as fields.

It does not send mail, fetch it from a server (use an IMAP, JMAP or Gmail client for that and hand the message to langmail), or edit and re-serialize MIME messages.

| Language | Install | Core calls |
| --- | --- | --- |
| Node.js | `npm install langmail` | `preprocess(buffer)`, `preprocessGmail(msg)`, then `toLlmContext(email)` |
| Python | `pip install langmail` | `preprocess(raw_bytes)`, `preprocess_gmail(json.dumps(msg))`, then `to_llm_context(email)` |
| Rust | `cargo add langmail` | `langmail::preprocess(&raw)`, `langmail::adapters::preprocess_gmail(&json)`, then `email.to_llm_context()` |

## Features

- **MIME parsing** — handles nested multipart messages, attachments, and encoded headers
- **HTML to Markdown** — converts HTML email bodies to clean Markdown, preserving headings and structure
- **Links** — a link keeps its text in brackets and drops its target by default (`[Security & access]`), since email links are mostly tracking URLs; set the `links` option to inline to keep `http`, `https`, `mailto` and `tel` targets as `[Security & access](https://example.com/settings)`, so an agent can open them
- **Hidden text removal** — drops HTML text the reader never sees (`display:none`, `visibility:hidden`, the `hidden` attribute, `opacity:0`, a font size or a height with `overflow:hidden` of 3px or less, white text on a white or unset background), whether set inline or by the email's own `<style>` rules, so hidden prompt injections don't reach the model. Nobody can read text at 3px, while real fine print is about 8px. Font sizes are computed as a browser would: `pt` and other absolute units convert to px, `em` and `%` scale the parent's size (16px at the top), and a size langmail can't resolve, such as `vw`, never hides text. Heights in `em` or `%` never hide, and a 1px spacer or divider without text keeps its place
- **Quote stripping** — detects and removes quoted replies from Gmail, Outlook, Apple Mail, and `>` prefixed lines; supports English, German, French, and Spanish
- **Forwarded messages** — a forwarded email stays in the body whole, with its sender, signature and footer, whether Gmail, Outlook, Apple Mail or Thunderbird forwarded it inline or it came attached as an `.eml`; only the forwarder's own signature and footer above it are stripped. Outlook writes the same header above a forward as above a reply, so there the email's own subject (`FW:`, `Fwd:`, `WG:`, `TR:`, `RV:`, `ENC:`) must mark it a forward, and the header must name the same message or be a forward itself
- **Signature removal** — strips signatures (preserved separately in the output); detected via `-- ` delimiter and heuristics
- **Footer removal** — drops trailing sender boilerplate (unsubscribe and preference links, "You are receiving this because…", the sender's postal address and copyright line); runs with signature removal
- **CTA extraction** — extracts the primary call-to-action from HTML emails via JSON-LD or heuristic link scoring; filters out unsubscribe/privacy/logo links
- **Thread history** — extracts the earlier messages an HTML reply quotes (Gmail blockquotes, Outlook reply headers) into a structured list (oldest first); available via the thread-history render mode
- **Whitespace cleanup** — normalizes excessive blank lines and trailing spaces

## Install

### AI coding agents

Drop this prompt into Claude Code, Cursor, or any other coding agent to have it integrate langmail into your project:

```text
Integrate the langmail library into this project. langmail is an
email preprocessing library that prepares raw email content for LLM
consumption — parsing, cleaning, and rendering it into context strings.

Before writing any code, fetch the current API reference at:
https://docs.langmail.me/library/llms.txt

Use it to determine the correct package name, install method, and API
for this project's language and runtime, then implement accordingly.
```

### Node.js

```bash
npm install langmail
```

Requires **Node.js 22+**.

### Rust

```bash
cargo add langmail
```

Requires the Rust version the crate declares as `rust-version` (shown on [crates.io](https://crates.io/crates/langmail)) or newer; see [Stability](#stability).

### Python

```bash
pip install langmail
```

Requires **Python 3.11+**.

Prebuilt native binaries ship with the Node.js and Python packages — no Rust toolchain needed at install time.

## Quick Start

### TypeScript / Node.js

```typescript
import { preprocess, preprocessString, toLlmContext } from "langmail";
import { readFileSync } from "fs";

// From a raw .eml file
const raw = readFileSync("message.eml");
const email = preprocess(raw);

// Or from a raw message you already hold as a string
const fromString = preprocessString(rawEmailString);

console.log(email.body);
// → Hi Alice! Great to hear from you.

console.log(email.from);
// → { name: "Bob", email: "bob@example.com" }

// Format for an LLM prompt
console.log(toLlmContext(email));
// FROM: Bob <bob@example.com>
// TO: Alice <alice@example.com>
// SUBJECT: Re: Project update
// DATE: 2024-01-15T10:30:00Z
// CONTENT:
// Hi Alice! Great to hear from you.
```

#### Gmail API

Already using the Gmail API with `format: "full"`? Skip the round-trip to raw MIME — feed the parsed response straight into langmail with `preprocessGmail`:

```typescript
import { preprocessGmail, toLlmContext } from "langmail";
import { google } from "googleapis";

const gmail = google.gmail({ version: "v1", auth });
const { data: msg } = await gmail.users.messages.get({
  userId: "me",
  id: messageId,
  format: "full",
});

const email = preprocessGmail(msg);
console.log(toLlmContext(email));
```

No need to switch to `format: "raw"`, double the payload size, or re-parse MIME — `preprocessGmail` walks `payload.parts`, base64url-decodes the HTML/text body, and runs the same cleaning pipeline as `preprocess`. `googleapis` is a separate install; langmail only consumes the response shape.

### Rust

```rust
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let raw = fs::read("message.eml")?;
    let email = langmail::preprocess(&raw)?;

    println!("{}", email.body);
    // → Hi Alice! Great to hear from you.

    println!("{:?}", email.from);
    // → Some(Address { name: Some("Bob"), email: "bob@example.com" })

    // Format for an LLM prompt
    println!("{}", email.to_llm_context());
    Ok(())
}
```

### Python

```python
import langmail

with open("message.eml", "rb") as f:
    email = langmail.preprocess(f.read())

print(email.body)
# → Hi Alice! Great to hear from you.

print(email.from_address)
# → Address(name='Bob', email='bob@example.com')

# Format for an LLM prompt
print(langmail.to_llm_context(email))
```

#### Gmail API

Same story in Python — serialize the Gmail API response with `json.dumps` and call `preprocess_gmail`:

```python
import json
import langmail
from googleapiclient.discovery import build

gmail = build("gmail", "v1", credentials=creds)
msg = gmail.users().messages().get(
    userId="me", id=message_id, format="full"
).execute()

email = langmail.preprocess_gmail(json.dumps(msg))
print(langmail.to_llm_context(email))
```

### Keeping link targets

By default a link renders as its text only. An agent that should act on a mail ("open the invoice link") needs the targets: ask for them with the `links` option. Quotes, signature and footer are stripped exactly as without it.

```typescript
import { LinkMode, preprocessWithOptions } from "langmail";

const email = preprocessWithOptions(raw, { links: LinkMode.Inline });
// → Your invoice is ready: [Download invoice](https://example.com/invoices/42)
```

```rust
use langmail::{LinkMode, PreprocessOptions};

let options = PreprocessOptions {
    links: LinkMode::Inline,
    ..Default::default()
};
let email = langmail::preprocess_with_options(&raw, &options)?;
```

```python
options = langmail.PreprocessOptions(links=langmail.LinkMode.Inline)
email = langmail.preprocess_with_options(raw, options)
```

> **Full API reference** (all functions, types, and per-language signatures): **[docs.langmail.me/library](https://docs.langmail.me/library)**

## When is the standard library enough?

Python's `email` module (with `policy=policy.default`) plus `html2text` is a different tool for a different job, and for some mail it is all you need. On the emails in [`bench/`](https://github.com/langmail/langmail/tree/main/bench) it decoded every MIME structure, encoded header and charset. langmail earns its place when the mail is long, HTML-heavy or part of a thread.

**The standard library is enough** for simple mail at low volume: a direct plain-text message or a forwarded note. There the two outputs come out close in size.

**It is not enough** when:

- **Reply threads:** every quoted older message stays in the text, and the model has to work out which instruction is current. In this synthetic thread the new message holds a payment that the quote below it still asks for:

  ```text
  please **HOLD** the payment for INV-2291. The second delivery arrived damaged
  and Tomas is sending a corrected invoice. Do not pay the current one.
  [...]
  >> Please pay EUR 4,800 today to Berger Components for INV-2291. Both
  deliveries are confirmed and the invoice is approved.
  ```

  langmail returns only the new message and keeps the older ones, oldest first, as structured thread messages.
- **HTML newsletters and notifications:** layout tables, tracking links and image markup become Markdown noise.
- **Invisible text:** preheaders padded with zero-width and other invisible characters reach the model as tokens (540 such characters in one login email in the corpus). langmail removes those characters.

Tokens per email (`o200k_base`), as [`bench/run.sh`](https://github.com/langmail/langmail/tree/main/bench) prints them:

| Fixture | stdlib + html2text | langmail | Change |
| --- | ---: | ---: | ---: |
| `bench/corpus/outlook-scope-change.eml` | 280 | 82 | -71% |
| `bench/corpus/payment-hold-thread.eml` | 283 | 97 | -66% |
| `bench/corpus/rescheduled-review.eml` | 346 | 95 | -73% |
| `fixtures/amie-promo.eml` | 248 | 200 | -19% |
| `fixtures/direct.eml` | 91 | 86 | -5% |
| `fixtures/eventspace-booking.eml` | 1,800 | 110 | -94% |
| `fixtures/forwarded.eml` | 160 | 156 | -2% |
| `fixtures/ghost-newsletter.eml` | 5,197 | 2,062 | -60% |
| `fixtures/github-pr-comment.eml` | 1,090 | 754 | -31% |
| `fixtures/google-app-access-expiring.eml` | 188 | 134 | -29% |
| `fixtures/hidden-text.eml` | 284 | 98 | -65% |
| `fixtures/linear-login.eml` | 1,155 | 152 | -87% |
| `fixtures/linkedin.eml` | 1,019 | 92 | -91% |
| `fixtures/notion-page-invite.eml` | 192 | 86 | -55% |
| `fixtures/outlook-reply-de.eml` | 109 | 58 | -47% |
| `fixtures/outlook-reply-en.eml` | 122 | 62 | -49% |
| `fixtures/outlook-reply-es.eml` | 141 | 70 | -50% |
| `fixtures/outlook-reply-fr.eml` | 140 | 64 | -54% |
| `fixtures/tk-message.eml` | 323 | 215 | -33% |
| `fixtures/zero-width.eml` | 1,365 | 360 | -74% |
| **Total** | **14,533** | **5,033** | **-65%** |

The numbers are from langmail 0.12.0, which also strips quoted replies under Outlook headers in English, German, French and Spanish (plain text and HTML), text hidden with CSS such as `display:none`, and footer boilerplate like unsubscribe links.

Reproduce it with `bench/run.sh` from a clone ([`bench/README.md`](https://github.com/langmail/langmail/tree/main/bench)).

## Performance

langmail uses [mail-parser](https://github.com/stalwartlabs/mail-parser) under the hood — a zero-copy Rust MIME parser. The preprocessing pipeline adds minimal overhead on top of the parse step.

Typical throughput on a modern machine: **10,000+ emails/second** for plain text messages.

## Stability

langmail follows [semantic versioning](https://semver.org/) from 1.0 on: a breaking change is always a major release. [RELEASING.md](https://github.com/langmail/langmail/blob/main/RELEASING.md) says how each kind of change maps to a version.

- **Covered:** the API in Rust, TypeScript and Python: the functions, their options, and the fields of `ProcessedEmail` and what they mean. A change that breaks any of it is a major release.
- **Not covered:** the text `to_llm_context` produces and what the cleaner strips from a body. Both may change in a minor or patch release, and the [CHANGELOG](https://github.com/langmail/langmail/blob/main/CHANGELOG.md) lists each such change.
- **Python and Node.js:** every version that has not reached end of life upstream ([Python](https://devguide.python.org/versions/), [Node.js](https://nodejs.org/en/about/previous-releases)) is supported. An end-of-life version is dropped in a minor release and named in the CHANGELOG.
- **Rust:** the minimum supported Rust version is the `rust-version` the crate declares, shown on [crates.io](https://crates.io/crates/langmail). It is raised in a minor or patch release when a dependency needs a newer toolchain, and the CHANGELOG names it.

To report a vulnerability, see [SECURITY.md](https://github.com/langmail/langmail/blob/main/SECURITY.md).

## Contributing

Contributions welcome — see [CONTRIBUTING.md](https://github.com/langmail/langmail/blob/main/CONTRIBUTING.md) for the development setup, test/format/clippy workflow, and commit-message conventions.

## License

MIT OR Apache-2.0
