use pyo3::prelude::*;

/// A primary call-to-action link extracted from an HTML email.
#[pyclass(module = "langmail", get_all, skip_from_py_object)]
#[derive(Clone)]
pub struct CallToAction {
    /// The URL the action points to.
    pub url: String,
    /// Human-readable label for the action.
    pub text: String,
    /// Confidence score between 0.0 and 1.0.
    pub confidence: f64,
}

#[pymethods]
impl CallToAction {
    fn __repr__(&self) -> String {
        format!(
            "CallToAction(url='{}', text='{}', confidence={:.2})",
            self.url, self.text, self.confidence
        )
    }
}

/// An email address with optional display name.
#[pyclass(module = "langmail", get_all, skip_from_py_object)]
#[derive(Clone)]
pub struct Address {
    /// Display name (e.g. "Alice").
    pub name: Option<String>,
    /// Email address (e.g. "alice@example.com").
    pub email: String,
}

#[pymethods]
impl Address {
    fn __repr__(&self) -> String {
        match &self.name {
            Some(name) => format!("Address(name='{}', email='{}')", name, self.email),
            None => format!("Address(email='{}')", self.email),
        }
    }
}

/// A single message extracted from a quoted reply chain.
#[pyclass(module = "langmail", get_all, skip_from_py_object)]
#[derive(Clone)]
pub struct ThreadMessage {
    /// The sender attribution (e.g. "Max Mustermann <test@example.com>").
    pub sender: String,
    /// ISO 8601 timestamp, if parseable from the attribution.
    pub timestamp: Option<String>,
    /// The message body (cleaned, no nested quotes).
    pub body: String,
}

#[pymethods]
impl ThreadMessage {
    fn __repr__(&self) -> String {
        format!(
            "ThreadMessage(sender='{}', timestamp={:?}, body=({} chars))",
            self.sender,
            self.timestamp,
            self.body.len()
        )
    }
}

/// Controls how `to_llm_context_with_options` renders the email body.
#[pyclass(module = "langmail", eq, eq_int, from_py_object)]
#[derive(Clone, Debug, PartialEq)]
pub enum RenderMode {
    /// Strip all quoted content — only the latest message is rendered.
    LatestOnly = 0,
    /// Render quoted replies as a chronological transcript below the main content.
    ThreadHistory = 1,
}

/// Options for `to_llm_context_with_options`.
#[pyclass(module = "langmail", get_all, set_all, skip_from_py_object)]
#[derive(Clone)]
pub struct LlmContextOptions {
    /// How to render the email body. Default: RenderMode.LatestOnly.
    pub render_mode: RenderMode,
}

#[pymethods]
impl LlmContextOptions {
    #[new]
    #[pyo3(signature = (render_mode=RenderMode::LatestOnly))]
    fn new(render_mode: RenderMode) -> Self {
        Self { render_mode }
    }

    fn __repr__(&self) -> String {
        format!("LlmContextOptions(render_mode={:?})", self.render_mode)
    }
}

/// Preprocessed email output optimized for LLM consumption.
#[pyclass(module = "langmail", get_all, skip_from_py_object)]
#[derive(Clone)]
pub struct ProcessedEmail {
    /// The cleaned email body text, with quotes and signature removed. A
    /// forwarded email, inline or attached as an `.eml`, stays whole.
    pub body: String,
    /// Email subject line.
    pub subject: Option<String>,
    /// Sender address.
    pub from_address: Option<Address>,
    /// Recipient addresses.
    pub to: Vec<Address>,
    /// CC addresses.
    pub cc: Vec<Address>,
    /// Date as ISO 8601 string.
    pub date: Option<String>,
    /// RFC 2822 Message-ID header value.
    pub rfc_message_id: Option<String>,
    /// In-Reply-To header values (for threading).
    pub in_reply_to: Option<Vec<String>>,
    /// References header values (for threading).
    pub references: Option<Vec<String>>,
    /// Extracted signature, if found.
    pub signature: Option<String>,
    /// Length of the original body before cleaning, attached emails
    /// included.
    pub raw_body_length: usize,
    /// Length of the cleaned body.
    pub clean_body_length: usize,
    /// Primary call-to-action link extracted from the HTML body, if any.
    pub primary_cta: Option<CallToAction>,
    /// Thread messages extracted from quoted reply blocks (oldest first).
    pub thread_messages: Vec<ThreadMessage>,
    /// Whether this email was identified as a newsletter or bulk marketing message.
    pub is_newsletter: bool,
}

#[pymethods]
impl ProcessedEmail {
    fn __repr__(&self) -> String {
        format!(
            "ProcessedEmail(subject='{}', body=({} chars))",
            self.subject.as_deref().unwrap_or(""),
            self.clean_body_length
        )
    }
}

/// How links in an HTML body appear in `body` and the thread messages.
///
/// Links inside HTML a reader cannot see never appear, in either mode.
/// Plain-text bodies and `primary_cta` are the same in both.
#[pyclass(module = "langmail", eq, eq_int, from_py_object)]
#[derive(Clone, Debug, PartialEq)]
pub enum LinkMode {
    /// Only the link text, in brackets: `[Security & access]`. Saves tokens,
    /// since email links are mostly tracking URLs.
    Drop = 0,
    /// The link text with its target, as a Markdown link:
    /// `[Security & access](https://example.com/settings)`. Only `http`,
    /// `https`, `mailto` and `tel` targets are kept; a link with any other
    /// target renders as in `Drop`, and one whose text is its target shows
    /// the URL once. Spaces, parentheses, angle brackets, backslashes and invisible
    /// characters in a target are percent-encoded. The same quotes, signature and footer are
    /// stripped as in `Drop`.
    Inline = 1,
}

/// Options for customizing preprocessing behavior.
#[pyclass(module = "langmail", get_all, set_all, skip_from_py_object)]
#[derive(Clone)]
pub struct PreprocessOptions {
    /// Whether to strip quoted reply content. Default: True.
    pub strip_quotes: bool,
    /// Whether to strip email signatures and trailing footer boilerplate
    /// (unsubscribe / preference links, "You are receiving this because…",
    /// the sender's postal address and copyright line). The signature is
    /// returned in `signature`; the footer is dropped. Default: True.
    pub strip_signature: bool,
    /// Maximum body length in characters, link targets included; a target
    /// that would not fit whole is left out. 0 = no limit. Default: 0.
    pub max_body_length: usize,
    /// How links in an HTML body appear: their text only, or their text with
    /// the target. Default: LinkMode.Drop.
    pub links: LinkMode,
}

#[pymethods]
impl PreprocessOptions {
    #[new]
    #[pyo3(signature = (strip_quotes=true, strip_signature=true, max_body_length=0, links=LinkMode::Drop))]
    fn new(
        strip_quotes: bool,
        strip_signature: bool,
        max_body_length: usize,
        links: LinkMode,
    ) -> Self {
        Self {
            strip_quotes,
            strip_signature,
            max_body_length,
            links,
        }
    }

    fn __repr__(&self) -> String {
        format!(
            "PreprocessOptions(strip_quotes={}, strip_signature={}, max_body_length={}, links=LinkMode.{:?})",
            self.strip_quotes, self.strip_signature, self.max_body_length, self.links
        )
    }
}

impl From<&PreprocessOptions> for ::langmail::PreprocessOptions {
    fn from(options: &PreprocessOptions) -> Self {
        Self {
            strip_quotes: options.strip_quotes,
            strip_signature: options.strip_signature,
            max_body_length: options.max_body_length,
            links: match options.links {
                LinkMode::Drop => ::langmail::LinkMode::Drop,
                LinkMode::Inline => ::langmail::LinkMode::Inline,
            },
        }
    }
}

pyo3::create_exception!(
    langmail,
    ParseError,
    pyo3::exceptions::PyValueError,
    "Raised when an email or a Gmail API message cannot be parsed."
);

/// Preprocess a raw email into an LLM-ready structure.
///
/// Accepts raw email bytes (RFC 5322 / EML format) and returns a structured
/// object with clean body text and metadata. HTML text the reader cannot see
/// (`display:none`, `font-size:0`, white on white, …), set inline or by the
/// email's `<style>` rules, is dropped.
#[pyfunction]
fn preprocess(raw: &[u8]) -> PyResult<ProcessedEmail> {
    let result = ::langmail::preprocess(raw).map_err(|e| ParseError::new_err(e.to_string()))?;
    Ok(to_py_output(result))
}

/// Preprocess a raw email string (convenience wrapper).
///
/// Same as `preprocess` but accepts a string instead of bytes.
#[pyfunction]
fn preprocess_string(raw: &str) -> PyResult<ProcessedEmail> {
    preprocess(raw.as_bytes())
}

/// Preprocess a raw email with custom options.
///
/// Like `preprocess`, but `options` controls what is stripped and how long
/// the body may get.
///
/// Args:
///     raw: The raw email as bytes (RFC 5322 / `.eml`).
///     options: A `PreprocessOptions`, e.g.
///         `PreprocessOptions(strip_quotes=False, max_body_length=4000)`.
///
/// Returns:
///     A `ProcessedEmail`. Pass it to `to_llm_context` for a prompt.
///
/// Raises:
///     ParseError: If `raw` cannot be parsed as an email message.
///
/// Example:
///     >>> import langmail
///     >>> with open("message.eml", "rb") as f:
///     ...     raw = f.read()
///     >>> opts = langmail.PreprocessOptions(strip_quotes=False, max_body_length=4000)
///     >>> email = langmail.preprocess_with_options(raw, opts)
///     >>> print(langmail.to_llm_context(email))
#[pyfunction]
fn preprocess_with_options(raw: &[u8], options: &PreprocessOptions) -> PyResult<ProcessedEmail> {
    let core_options = ::langmail::PreprocessOptions::from(options);

    let result = ::langmail::preprocess_with_options(raw, &core_options)
        .map_err(|e| ParseError::new_err(e.to_string()))?;

    Ok(to_py_output(result))
}

/// Preprocess a Gmail API message through langmail's cleaning pipeline.
///
/// Accepts a JSON-serialized Gmail `users.messages.get` response (either the
/// bare message object or the full wrapper `{"data": {...}}`). Callers should
/// pass `json.dumps(msg)` — the heavy lifting (body tree walk, base64url
/// decoding, header parsing) lives in the Rust core and is shared with the
/// Node binding.
///
/// Raises `ParseError` if the JSON is invalid, the message has no `payload`
/// (fetch with `format='full'`), or the chosen body part is stored as an
/// attachment (Gmail returned `body.attachmentId`) — in that case, fetch the
/// body with `users.messages.attachments.get` and inline the decoded content.
#[pyfunction]
#[pyo3(signature = (msg_json, options=None))]
fn preprocess_gmail(
    msg_json: &str,
    options: Option<&PreprocessOptions>,
) -> PyResult<ProcessedEmail> {
    let core_options = options
        .map(::langmail::PreprocessOptions::from)
        .unwrap_or_default();

    let result = ::langmail::adapters::preprocess_gmail_with_options(msg_json, &core_options)
        .map_err(|e| ParseError::new_err(e.to_string()))?;

    Ok(to_py_output(result))
}

/// Format a preprocessed email as an LLM-ready context string.
///
/// Takes a `ProcessedEmail` and returns a deterministic plain-text
/// representation with header lines followed by a CONTENT section.
#[pyfunction]
fn to_llm_context(email: &ProcessedEmail) -> String {
    let core_email = to_core_email(email);
    core_email.to_llm_context()
}

/// Format a preprocessed email as an LLM-ready context string with options.
///
/// Same as `to_llm_context` but accepts options to control rendering, e.g.
/// `LlmContextOptions(render_mode=RenderMode.ThreadHistory)` to include
/// quoted reply history.
#[pyfunction]
fn to_llm_context_with_options(email: &ProcessedEmail, options: &LlmContextOptions) -> String {
    let core_email = to_core_email(email);
    let core_options = ::langmail::LlmContextOptions {
        render_mode: match options.render_mode {
            RenderMode::ThreadHistory => ::langmail::RenderMode::ThreadHistory,
            RenderMode::LatestOnly => ::langmail::RenderMode::LatestOnly,
        },
    };
    core_email.to_llm_context_with_options(&core_options)
}

// ---------------------------------------------------------------------------
// Internal conversion
// Uses `::langmail::` (absolute path) to avoid collision with the #[pymodule]
// also named `langmail`.
// ---------------------------------------------------------------------------

fn to_core_address(addr: &Address) -> ::langmail::Address {
    ::langmail::Address {
        name: addr.name.clone(),
        email: addr.email.clone(),
    }
}

fn to_py_address(addr: ::langmail::Address) -> Address {
    Address {
        name: addr.name,
        email: addr.email,
    }
}

fn to_core_email(email: &ProcessedEmail) -> ::langmail::ProcessedEmail {
    ::langmail::ProcessedEmail {
        body: email.body.clone(),
        subject: email.subject.clone(),
        from: email.from_address.as_ref().map(to_core_address),
        to: email.to.iter().map(to_core_address).collect(),
        cc: email.cc.iter().map(to_core_address).collect(),
        date: email.date.clone(),
        rfc_message_id: email.rfc_message_id.clone(),
        in_reply_to: email.in_reply_to.clone(),
        references: email.references.clone(),
        signature: email.signature.clone(),
        raw_body_length: email.raw_body_length,
        clean_body_length: email.clean_body_length,
        primary_cta: email
            .primary_cta
            .as_ref()
            .map(|c| ::langmail::CallToAction {
                url: c.url.clone(),
                text: c.text.clone(),
                confidence: c.confidence,
            }),
        thread_messages: email
            .thread_messages
            .iter()
            .map(|m| ::langmail::ThreadMessage {
                sender: m.sender.clone(),
                timestamp: m.timestamp.clone(),
                body: m.body.clone(),
            })
            .collect(),
        is_newsletter: email.is_newsletter,
    }
}

fn to_py_output(result: ::langmail::ProcessedEmail) -> ProcessedEmail {
    ProcessedEmail {
        body: result.body,
        subject: result.subject,
        from_address: result.from.map(to_py_address),
        to: result.to.into_iter().map(to_py_address).collect(),
        cc: result.cc.into_iter().map(to_py_address).collect(),
        date: result.date,
        rfc_message_id: result.rfc_message_id,
        in_reply_to: result.in_reply_to,
        references: result.references,
        signature: result.signature,
        raw_body_length: result.raw_body_length,
        clean_body_length: result.clean_body_length,
        primary_cta: result.primary_cta.map(|c| CallToAction {
            url: c.url,
            text: c.text,
            confidence: c.confidence,
        }),
        thread_messages: result
            .thread_messages
            .into_iter()
            .map(|m| ThreadMessage {
                sender: m.sender,
                timestamp: m.timestamp,
                body: m.body,
            })
            .collect(),
        is_newsletter: result.is_newsletter,
    }
}

/// Turns raw email into clean Markdown for LLMs.
///
/// Parses a MIME message or a Gmail API message, converts HTML to Markdown
/// and strips quoted replies and signatures. Headers, threading and the
/// signature come back as fields of a `ProcessedEmail`.
///
/// Core calls:
///     preprocess(raw: bytes) -> ProcessedEmail
///     preprocess_string(raw: str) -> ProcessedEmail
///     preprocess_with_options(raw: bytes, options: PreprocessOptions) -> ProcessedEmail
///     preprocess_gmail(msg_json: str, options=None) -> ProcessedEmail
///     to_llm_context(email: ProcessedEmail) -> str
///     to_llm_context_with_options(email: ProcessedEmail, options: LlmContextOptions) -> str
///
/// Example:
///     >>> import langmail
///     >>> with open("message.eml", "rb") as f:
///     ...     email = langmail.preprocess(f.read())
///     >>> print(langmail.to_llm_context(email))
///
/// Parse failures raise `ParseError` (a `ValueError`). Guides and the full
/// API: https://docs.langmail.me/library
#[pymodule]
fn langmail(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<ProcessedEmail>()?;
    m.add_class::<Address>()?;
    m.add_class::<CallToAction>()?;
    m.add_class::<ThreadMessage>()?;
    m.add_class::<RenderMode>()?;
    m.add_class::<LinkMode>()?;
    m.add_class::<LlmContextOptions>()?;
    m.add_class::<PreprocessOptions>()?;
    m.add("ParseError", m.py().get_type::<ParseError>())?;
    m.add_function(wrap_pyfunction!(preprocess, m)?)?;
    m.add_function(wrap_pyfunction!(preprocess_string, m)?)?;
    m.add_function(wrap_pyfunction!(preprocess_with_options, m)?)?;
    m.add_function(wrap_pyfunction!(preprocess_gmail, m)?)?;
    m.add_function(wrap_pyfunction!(to_llm_context, m)?)?;
    m.add_function(wrap_pyfunction!(to_llm_context_with_options, m)?)?;
    Ok(())
}
