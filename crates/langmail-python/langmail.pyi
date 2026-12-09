"""Turns raw email into clean Markdown for LLMs.

Type stub for the native `langmail` module. The docstrings live in the
Rust source (`crates/langmail-python/src/lib.rs`); `help(langmail)` shows
them. `tests/test_stub.py` checks this stub against the built module.
"""

from typing import Optional, final

__all__ = [
    "Address",
    "CallToAction",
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
    def url(self) -> str: ...
    @property
    def text(self) -> str: ...
    @property
    def confidence(self) -> float: ...

@final
class Address:
    """An email address with optional display name."""

    @property
    def name(self) -> Optional[str]: ...
    @property
    def email(self) -> str: ...

@final
class ThreadMessage:
    """A single message extracted from a quoted reply chain."""

    @property
    def sender(self) -> str: ...
    @property
    def timestamp(self) -> Optional[str]: ...
    @property
    def body(self) -> str: ...

@final
class RenderMode:
    """Controls how `to_llm_context_with_options` renders the email body."""

    LatestOnly: RenderMode
    ThreadHistory: RenderMode
    def __int__(self) -> int: ...

@final
class LlmContextOptions:
    """Options for `to_llm_context_with_options`."""

    render_mode: RenderMode
    def __new__(cls, render_mode: RenderMode = ...) -> LlmContextOptions: ...

@final
class ProcessedEmail:
    """Preprocessed email output optimized for LLM consumption."""

    @property
    def body(self) -> str: ...
    @property
    def subject(self) -> Optional[str]: ...
    @property
    def from_address(self) -> Optional[Address]: ...
    @property
    def to(self) -> list[Address]: ...
    @property
    def cc(self) -> list[Address]: ...
    @property
    def date(self) -> Optional[str]: ...
    @property
    def rfc_message_id(self) -> Optional[str]: ...
    @property
    def in_reply_to(self) -> Optional[list[str]]: ...
    @property
    def references(self) -> Optional[list[str]]: ...
    @property
    def signature(self) -> Optional[str]: ...
    @property
    def raw_body_length(self) -> int: ...
    @property
    def clean_body_length(self) -> int: ...
    @property
    def primary_cta(self) -> Optional[CallToAction]: ...
    @property
    def thread_messages(self) -> list[ThreadMessage]: ...
    @property
    def is_newsletter(self) -> bool: ...

@final
class PreprocessOptions:
    """Options for customizing preprocessing behavior."""

    strip_quotes: bool
    strip_signature: bool
    max_body_length: int
    def __new__(
        cls,
        strip_quotes: bool = True,
        strip_signature: bool = True,
        max_body_length: int = 0,
    ) -> PreprocessOptions: ...

class ParseError(ValueError):
    """Raised when the input cannot be parsed as an email message."""

def preprocess(raw: bytes) -> ProcessedEmail:
    """Preprocess raw email bytes (RFC 5322 / `.eml`) into a `ProcessedEmail`."""

def preprocess_string(raw: str) -> ProcessedEmail:
    """Same as `preprocess`, but takes a string."""

def preprocess_with_options(raw: bytes, options: PreprocessOptions) -> ProcessedEmail:
    """Same as `preprocess`, with `PreprocessOptions`."""

def preprocess_gmail(
    msg_json: str, options: Optional[PreprocessOptions] = None
) -> ProcessedEmail:
    """Preprocess a Gmail API message (`json.dumps` of a `format='full'` response)."""

def to_llm_context(email: ProcessedEmail) -> str:
    """Render a `ProcessedEmail` as a plain-text block for an LLM prompt."""

def to_llm_context_with_options(email: ProcessedEmail, options: LlmContextOptions) -> str:
    """Same as `to_llm_context`, with `LlmContextOptions` (e.g. thread history)."""
