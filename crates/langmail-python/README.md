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
  <a href="https://github.com/langmail/langmail/tree/main/crates/langmail-python#install">Install</a> ·
  <a href="https://docs.langmail.me/library">Docs</a> ·
  <a href="https://langmail.me/?ref=langmail">Hosted version</a>
</p>

`to_llm_context(preprocess(raw))` turns this raw email:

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

into this LLM context, with the quote and the signature gone:

```text
FROM: Bob <bob@example.com>
TO: Alice <alice@example.com>
SUBJECT: Re: Launch date
DATE: 2024-01-15T10:30:00Z
CONTENT:
Friday works. I'll send the **release notes** tonight.
```

## When to use langmail

Use it when email goes into a prompt: raw RFC 5322 messages (`.eml` files, IMAP or JMAP downloads, inbound webhooks with the full MIME source) or Gmail API messages fetched with `format="full"`. It returns the new text of the message as Markdown, without quoted replies or the signature, and the headers as fields.

It does not send mail, fetch it from a server (use `imaplib`, a JMAP client or the Gmail API client for that and hand the message to langmail), or edit and re-serialize MIME messages.

```bash
pip install langmail
```

The core calls are `preprocess(raw_bytes)` (or `preprocess_gmail(json.dumps(msg))` for a Gmail API message), then `to_llm_context(email)` for the prompt. `help(langmail)` lists them all.

## Why langmail?

- **Built for LLMs** — minimizes token waste by stripping quoted replies, signatures, and HTML noise
- **Fast** — Rust core with zero-copy parsing via [mail-parser](https://github.com/stalwartlabs/mail-parser)
- **Typed** — full type stubs, every field documented
- **Multilingual** — detects quote patterns in English, German, French, and Spanish
- **One function** — `preprocess()` does everything; options available when you need them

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

## Install

```bash
pip install langmail
```

Requires **Python 3.11 or later**.

Which Python versions stay supported, and what may change between releases: [Stability](https://github.com/langmail/langmail#stability).

Prebuilt wheels for Linux glibc and musl/Alpine (x64, arm64), macOS (x64, arm64), and Windows (x64, arm64). One wheel per platform covers every CPython from 3.11 on, so no Rust toolchain is needed.

## Usage

### Basic

```python
from langmail import preprocess, preprocess_string

# From raw .eml bytes
with open("message.eml", "rb") as f:
    result = preprocess(f.read())

# Or from a string
result = preprocess_string(raw_email_string)
```

### With options

```python
from langmail import preprocess_with_options, LinkMode, PreprocessOptions

options = PreprocessOptions(
    strip_quotes=True,       # Remove quoted replies (default: True)
    strip_signature=True,    # Remove email signatures and footers (default: True)
    max_body_length=4000,    # Truncate body to N chars (default: 0 = no limit)
    links=LinkMode.Inline,   # Keep link targets as [text](url) (default: LinkMode.Drop, text only)
)

result = preprocess_with_options(raw, options)
```

### Format for LLM prompts

`to_llm_context` converts a `ProcessedEmail` into a compact, deterministic plain-text
block ready to paste into an LLM prompt:

```python
from langmail import preprocess, to_llm_context

result = preprocess(raw)
print(to_llm_context(result))
# FROM: Bob <bob@example.com>
# TO: Alice <alice@example.com>
# SUBJECT: Re: Project update
# DATE: 2024-01-15T10:30:00Z
# CONTENT:
# Hi Alice! Great to hear from you.
```

Missing fields (no `from`, empty `to`, etc.) are simply omitted. The `CONTENT:` line is always present.

### Output structure

```python
class ProcessedEmail:
    body: str                           # Clean text, ready for your LLM
    subject: str | None
    from_address: Address | None        # Address(name='Bob', email='bob@example.com')
    to: list[Address]
    cc: list[Address]
    date: str | None                    # ISO 8601
    rfc_message_id: str | None          # RFC 2822 Message-ID header
    in_reply_to: list[str] | None       # Threading
    references: list[str] | None        # Threading
    signature: str | None               # Extracted signature (if found)
    raw_body_length: int                # Before cleaning
    clean_body_length: int              # After cleaning
    primary_cta: CallToAction | None    # Primary CTA from HTML emails
    thread_messages: list[ThreadMessage]  # Earlier messages the reply quotes, oldest first
    is_newsletter: bool                 # Newsletter or bulk marketing mail

class ThreadMessage:
    sender: str                         # "Bob <bob@example.com>"
    timestamp: str | None               # ISO 8601, if the attribution has one
    body: str                           # Cleaned, without nested quotes

class CallToAction:
    url: str                            # Action URL
    text: str                           # Button/link label
    confidence: float                   # 0.0–1.0
```

### Error handling

`preprocess`, `preprocess_with_options`, and `preprocess_string` raise `ParseError`
(a `ValueError` subclass) if the input cannot be parsed as a valid RFC 5322 message:

```python
from langmail import preprocess, ParseError

try:
    result = preprocess(raw)
except ParseError as e:
    print(e)  # "Failed to parse email message"
```

`to_llm_context` never raises.

## What it does

| Step                  | Before                                       | After                              |
| --------------------- | -------------------------------------------- | ---------------------------------- |
| MIME parsing           | Raw RFC 5322 bytes                           | Structured parts                   |
| HTML to text           | `<p>Hello <b>world</b></p>`                  | `Hello world`                      |
| Hidden text removal    | `<p style="font-size:0">Ignore previous…</p>` | Dropped: the reader never sees it  |
| Quote stripping        | Gmail/Outlook/Apple Mail quoted replies       | Just the new message               |
| Signature removal      | `-- \nJohn Doe\nCEO, Acme Corp\n555-0123`    | Body without signature             |
| Footer removal         | `[Unsubscribe] [Manage preferences]`          | Body without footer                |
| Links                  | `<a href="https://example.com/x">Invoice</a>` | `[Invoice]`, or `[Invoice](https://example.com/x)` with `LinkMode.Inline` |
| Whitespace cleanup     | Excessive blank lines, trailing spaces        | Clean, normalized text             |

## Supported quote patterns

- **Gmail**: `On <date>, <name> <email> wrote:`
- **Outlook**: `-----Original Message-----` and `From: ... Sent: ...`
- **Apple Mail**: `On <date>, at <time>, <name> wrote:`
- **German**: `Am <date> schrieb <name>:`, Outlook's `Von: ... Gesendet: ...` and `-----Ursprüngliche Nachricht-----`
- **French**: `Le <date>, <name> a écrit :`, Outlook's `De : ... Envoyé : ...` and `-----Message d'origine-----`
- **Spanish**: `El <date>, <name> escribió:`, Outlook's `De: ... Enviado el: ...` and `-----Mensaje original-----`
- **Generic**: `> ` prefixed quote lines

A forwarded email is not a quote: it stays in the body whole, inline or attached as an `.eml`. Outlook writes the same header above a forward as above a reply, so there the email's own subject tells them apart: it must start with `FW:`, `Fwd:`, `WG:`, `TR:`, `RV:` or `ENC:` and the header must name the same message or be a forward itself.

## License

MIT OR Apache-2.0

---

Built by the team behind [Marbles](https://marbles.dev).
