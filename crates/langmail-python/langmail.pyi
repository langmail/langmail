# Type stub for the native `langmail` module. The docstrings are copies of
# the Rust `///` docs in `src/lib.rs`, so editors show them on hover.
# `tests/test_stubs.py` fails when a name, signature, default or docstring
# here differs from the built module; `tests/test_stub.py` runs
# `mypy.stubtest` against it, and `tests/test_stub_types.py` checks each
# field's type against the values the fixtures give.

"""Turns raw email into clean Markdown for LLMs.

Parses a MIME message or a Gmail API message, converts HTML to Markdown
and strips quoted replies and signatures. Headers, threading and the
signature come back as fields of a `ProcessedEmail`.

Core calls:
    preprocess(raw: bytes) -> ProcessedEmail
    preprocess_string(raw: str) -> ProcessedEmail
    preprocess_with_options(raw: bytes, options: PreprocessOptions) -> ProcessedEmail
    preprocess_gmail(msg_json: str, options=None) -> ProcessedEmail
    to_llm_context(email: ProcessedEmail) -> str
    to_llm_context_with_options(email: ProcessedEmail, options: LlmContextOptions) -> str

Example:
    >>> import langmail
    >>> with open("message.eml", "rb") as f:
    ...     email = langmail.preprocess(f.read())
    >>> print(langmail.to_llm_context(email))

Parse failures raise `ParseError` (a `ValueError`). Guides and the full
API: https://docs.langmail.me/library
"""

from typing import ClassVar, Optional, final

__all__ = [
    "Address",
    "CallToAction",
    "LinkMode",
    "LlmContextOptions",
    "ParseError",
    "PreprocessOptions",
    "ProcessedEmail",
    "RenderMode",
    "ThreadMessage",
    "preprocess",
    "preprocess_gmail",
    "preprocess_string",
    "preprocess_with_options",
    "to_llm_context",
    "to_llm_context_with_options",
]

@final
class CallToAction:
    """A primary call-to-action link extracted from an HTML email."""

    @property
    def url(self) -> str:
        """The URL the action points to."""
    @property
    def text(self) -> str:
        """Human-readable label for the action."""
    @property
    def confidence(self) -> float:
        """Confidence score between 0.0 and 1.0."""

@final
class Address:
    """An email address with optional display name."""

    @property
    def name(self) -> Optional[str]:
        """Display name (e.g. "Alice")."""
    @property
    def email(self) -> str:
        """Email address (e.g. "alice@example.com")."""

@final
class ThreadMessage:
    """A single message extracted from a quoted reply chain."""

    @property
    def sender(self) -> str:
        """The sender attribution (e.g. "Max Mustermann <test@example.com>")."""
    @property
    def timestamp(self) -> Optional[str]:
        """ISO 8601 timestamp, if parseable from the attribution."""
    @property
    def body(self) -> str:
        """The message body (cleaned, no nested quotes)."""

@final
class RenderMode:
    """Controls how `to_llm_context_with_options` renders the email body."""

    LatestOnly: ClassVar[RenderMode]
    """Strip all quoted content — only the latest message is rendered."""
    ThreadHistory: ClassVar[RenderMode]
    """Render quoted replies as a chronological transcript below the main content."""
    __hash__: ClassVar[None]  # type: ignore[assignment]
    def __int__(self) -> int: ...

@final
class LinkMode:
    """How links in an HTML body appear in `body` and the thread messages.

    Links inside HTML a reader cannot see never appear, in either mode.
    Plain-text bodies and `primary_cta` are the same in both.
    """

    Drop: ClassVar[LinkMode]
    """Only the link text, in brackets: `[Security & access]`. Saves tokens,
    since email links are mostly tracking URLs.
    """
    Inline: ClassVar[LinkMode]
    """The link text with its target, as a Markdown link:
    `[Security & access](https://example.com/settings)`. Only `http`,
    `https`, `mailto` and `tel` targets are kept; a link with any other
    target renders as in `Drop`, and one whose text is its target shows
    the URL once. Spaces, parentheses, angle brackets, backslashes and invisible
    characters in a target are percent-encoded. The same quotes, signature and footer are
    stripped as in `Drop`.
    """
    __hash__: ClassVar[None]  # type: ignore[assignment]
    def __int__(self) -> int: ...

@final
class LlmContextOptions:
    """Options for `to_llm_context_with_options`."""

    render_mode: RenderMode
    """How to render the email body. Default: RenderMode.LatestOnly."""
    def __new__(cls, render_mode: RenderMode = ...) -> LlmContextOptions: ...

@final
class ProcessedEmail:
    """Preprocessed email output optimized for LLM consumption."""

    @property
    def body(self) -> str:
        """The cleaned email body text, with quotes and signature removed. A
        forwarded email, inline or attached as an `.eml`, stays whole."""
    @property
    def subject(self) -> Optional[str]:
        """Email subject line."""
    @property
    def from_address(self) -> Optional[Address]:
        """Sender address."""
    @property
    def to(self) -> list[Address]:
        """Recipient addresses."""
    @property
    def cc(self) -> list[Address]:
        """CC addresses."""
    @property
    def date(self) -> Optional[str]:
        """Date as ISO 8601 string."""
    @property
    def rfc_message_id(self) -> Optional[str]:
        """RFC 2822 Message-ID header value."""
    @property
    def in_reply_to(self) -> Optional[list[str]]:
        """In-Reply-To header values (for threading)."""
    @property
    def references(self) -> Optional[list[str]]:
        """References header values (for threading)."""
    @property
    def signature(self) -> Optional[str]:
        """Extracted signature, if found."""
    @property
    def raw_body_length(self) -> int:
        """Length of the original body before cleaning, attached emails
        included."""
    @property
    def clean_body_length(self) -> int:
        """Length of the cleaned body."""
    @property
    def primary_cta(self) -> Optional[CallToAction]:
        """Primary call-to-action link extracted from the HTML body, if any."""
    @property
    def thread_messages(self) -> list[ThreadMessage]:
        """Thread messages extracted from quoted reply blocks (oldest first)."""
    @property
    def is_newsletter(self) -> bool:
        """Whether this email was identified as a newsletter or bulk marketing message."""

@final
class PreprocessOptions:
    """Options for customizing preprocessing behavior."""

    strip_quotes: bool
    """Whether to strip quoted reply content. Default: True."""
    strip_signature: bool
    """Whether to strip email signatures and trailing footer boilerplate
    (unsubscribe / preference links, "You are receiving this because…",
    the sender's postal address and copyright line). The signature is
    returned in `signature`; the footer is dropped. Default: True.
    """
    max_body_length: int
    """Maximum body length in characters, link targets included; a target
    that would not fit whole is left out. 0 = no limit. Default: 0.
    """
    links: LinkMode
    """How links in an HTML body appear: their text only, or their text with
    the target. Default: LinkMode.Drop.
    """
    def __new__(
        cls,
        strip_quotes: bool = True,
        strip_signature: bool = True,
        max_body_length: int = 0,
        links: LinkMode = ...,
    ) -> PreprocessOptions: ...

class ParseError(ValueError):
    """Raised when an email or a Gmail API message cannot be parsed."""

def preprocess(raw: bytes) -> ProcessedEmail:
    """Preprocess a raw email into an LLM-ready structure.

    Accepts raw email bytes (RFC 5322 / EML format) and returns a structured
    object with clean body text and metadata. HTML text the reader cannot see
    (`display:none`, `font-size:0`, white on white, …), set inline or by the
    email's `<style>` rules, is dropped.
    """
def preprocess_string(raw: str) -> ProcessedEmail:
    """Preprocess a raw email string (convenience wrapper).

    Same as `preprocess` but accepts a string instead of bytes.
    """
def preprocess_with_options(raw: bytes, options: PreprocessOptions) -> ProcessedEmail:
    """Preprocess a raw email with custom options.

    Like `preprocess`, but `options` controls what is stripped and how long
    the body may get.

    Args:
        raw: The raw email as bytes (RFC 5322 / `.eml`).
        options: A `PreprocessOptions`, e.g.
            `PreprocessOptions(strip_quotes=False, max_body_length=4000)`.

    Returns:
        A `ProcessedEmail`. Pass it to `to_llm_context` for a prompt.

    Raises:
        ParseError: If `raw` cannot be parsed as an email message.

    Example:
        >>> import langmail
        >>> with open("message.eml", "rb") as f:
        ...     raw = f.read()
        >>> opts = langmail.PreprocessOptions(strip_quotes=False, max_body_length=4000)
        >>> email = langmail.preprocess_with_options(raw, opts)
        >>> print(langmail.to_llm_context(email))
    """
def preprocess_gmail(
    msg_json: str, options: Optional[PreprocessOptions] = None
) -> ProcessedEmail:
    """Preprocess a Gmail API message through langmail's cleaning pipeline.

    Accepts a JSON-serialized Gmail `users.messages.get` response (either the
    bare message object or the full wrapper `{"data": {...}}`). Callers should
    pass `json.dumps(msg)` — the heavy lifting (body tree walk, base64url
    decoding, header parsing) lives in the Rust core and is shared with the
    Node binding.

    Raises `ParseError` if the JSON is invalid, the message has no `payload`
    (fetch with `format='full'`), or the chosen body part is stored as an
    attachment (Gmail returned `body.attachmentId`) — in that case, fetch the
    body with `users.messages.attachments.get` and inline the decoded content.
    """
def to_llm_context(email: ProcessedEmail) -> str:
    """Format a preprocessed email as an LLM-ready context string.

    Takes a `ProcessedEmail` and returns a deterministic plain-text
    representation with header lines followed by a CONTENT section.
    """
def to_llm_context_with_options(email: ProcessedEmail, options: LlmContextOptions) -> str:
    """Format a preprocessed email as an LLM-ready context string with options.

    Same as `to_llm_context` but accepts options to control rendering, e.g.
    `LlmContextOptions(render_mode=RenderMode.ThreadHistory)` to include
    quoted reply history.
    """
