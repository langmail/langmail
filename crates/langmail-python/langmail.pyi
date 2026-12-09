"""Email preprocessing for LLMs."""

from typing import ClassVar, Optional, final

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
class LlmContextOptions:
    """Options for `to_llm_context_with_options`."""

    render_mode: RenderMode
    """How to render the email body. Default: RenderMode.LatestOnly."""

    def __init__(self, render_mode: RenderMode = ...) -> None: ...

@final
class ProcessedEmail:
    """Preprocessed email output optimized for LLM consumption."""

    @property
    def body(self) -> str:
        """The cleaned email body text, with quotes and signature removed."""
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
        """Length of the original body before cleaning."""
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
    """Whether to strip email signatures. Default: True."""
    max_body_length: int
    """Maximum body length in characters. 0 = no limit. Default: 0."""

    def __init__(
        self,
        strip_quotes: bool = True,
        strip_signature: bool = True,
        max_body_length: int = 0,
    ) -> None: ...

class ParseError(ValueError):
    """Raised when an email or a Gmail API message cannot be parsed."""

def preprocess(raw: bytes) -> ProcessedEmail:
    """Preprocess a raw email into an LLM-ready structure.

    Accepts raw email bytes (RFC 5322 / EML format) and returns a structured
    object with clean body text and metadata.
    """

def preprocess_string(raw: str) -> ProcessedEmail:
    """Preprocess a raw email string (convenience wrapper).

    Same as `preprocess` but accepts a string instead of bytes.
    """

def preprocess_with_options(raw: bytes, options: PreprocessOptions) -> ProcessedEmail:
    """Preprocess a raw email with custom options."""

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

def to_llm_context_with_options(
    email: ProcessedEmail, options: LlmContextOptions
) -> str:
    """Format a preprocessed email as an LLM-ready context string with options.

    Same as `to_llm_context` but accepts options to control rendering, e.g.
    `LlmContextOptions(render_mode=RenderMode.ThreadHistory)` to include
    quoted reply history.
    """
