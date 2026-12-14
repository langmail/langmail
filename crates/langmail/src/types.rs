use serde::{Deserialize, Serialize};
use std::fmt;

/// Controls how `to_llm_context_with_options` renders the email body.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RenderMode {
    /// Strip all quoted content — only the latest message is rendered.
    #[default]
    LatestOnly,
    /// Render quoted replies as a chronological transcript below the main content.
    ThreadHistory,
}

/// Options for `to_llm_context_with_options`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmContextOptions {
    /// How to render the email body. Default: `LatestOnly`.
    #[serde(default)]
    pub render_mode: RenderMode,
}

/// A single message extracted from a quoted reply chain.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadMessage {
    /// The sender attribution line (e.g. "Max Mustermann <test@example.com>").
    pub sender: String,
    /// ISO 8601 timestamp, if parseable from the attribution.
    pub timestamp: Option<String>,
    /// The message body (cleaned, markdown-converted, no nested quotes).
    pub body: String,
}

/// A primary call-to-action link extracted from an HTML email.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallToAction {
    /// The URL the action points to.
    pub url: String,
    /// Human-readable label for the action.
    pub text: String,
    /// Confidence score between 0.0 and 1.0.
    pub confidence: f64,
}

/// The primary output of langmail preprocessing.
///
/// Contains a cleaned email body optimized for LLM consumption,
/// along with structured metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessedEmail {
    /// The cleaned email body text, with quotes and signature removed. A
    /// forwarded email, inline or attached as an `.eml`, stays whole.
    pub body: String,

    /// Email subject line.
    pub subject: Option<String>,

    /// Sender address.
    pub from: Option<Address>,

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

    /// Thread messages extracted from quoted reply blocks in the HTML.
    /// Present when the HTML quotes earlier messages in `<blockquote>`s, as
    /// Gmail does, or below Outlook reply headers ("From:" and "Sent:").
    /// Ordered oldest-first (chronological).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thread_messages: Vec<ThreadMessage>,

    /// Whether this email was identified as a newsletter or bulk marketing message.
    /// Detection is based on email headers only (`List-Unsubscribe`, `List-Id`,
    /// `Precedence`, ESP fingerprints); no body content is inspected.
    /// Platform notification emails (GitHub, Linear, Jira, etc.) are explicitly
    /// excluded even when they carry List-Unsubscribe or Precedence: list headers.
    /// Note: this is NOT a spam signal. Newsletters are legitimate opt-in content.
    pub is_newsletter: bool,
}

/// An email address with optional display name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Address {
    /// Display name (e.g. "Alice").
    pub name: Option<String>,

    /// Email address (e.g. "alice@example.com").
    pub email: String,
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.name {
            Some(name) => write!(f, "{} <{}>", name, self.email),
            None => write!(f, "{}", self.email),
        }
    }
}

impl ProcessedEmail {
    /// Format the email as a plain-text string suitable for LLM prompts.
    ///
    /// Produces a deterministic representation with header lines (FROM, TO,
    /// SUBJECT, DATE) followed by a CONTENT section.  Missing fields are
    /// omitted; the CONTENT line is always present.
    pub fn to_llm_context(&self) -> String {
        self.to_llm_context_with_options(&LlmContextOptions::default())
    }

    /// Format the email as a plain-text string with rendering options.
    ///
    /// When `options.render_mode` is [`RenderMode::ThreadHistory`], appends a
    /// chronological transcript of quoted reply messages after a `---` separator.
    pub fn to_llm_context_with_options(&self, options: &LlmContextOptions) -> String {
        let mut parts: Vec<String> = Vec::new();

        if let Some(from) = &self.from {
            parts.push(format!("FROM: {}", from));
        }
        if !self.to.is_empty() {
            let to_str: Vec<String> = self.to.iter().map(|a| a.to_string()).collect();
            parts.push(format!("TO: {}", to_str.join(", ")));
        }
        if let Some(subject) = &self.subject {
            parts.push(format!("SUBJECT: {}", subject));
        }
        if let Some(date) = &self.date {
            parts.push(format!("DATE: {}", date));
        }
        parts.push("CONTENT:".to_string());
        parts.push(self.body.clone());

        if matches!(options.render_mode, RenderMode::ThreadHistory)
            && !self.thread_messages.is_empty()
        {
            parts.push("\n---\n\nTHREAD HISTORY:\n".to_string());

            for (i, msg) in self.thread_messages.iter().enumerate() {
                if i > 0 {
                    parts.push("\n---\n".to_string());
                }
                let header = if let Some(ts) = &msg.timestamp {
                    format!("[{}] {}", ts, msg.sender)
                } else {
                    format!("[?] {}", msg.sender)
                };
                parts.push(header);
                parts.push(msg.body.clone());
            }
        }

        parts.join("\n")
    }
}

/// Pre-parsed email input — bypasses the MIME parser.
///
/// Used by provider-specific adapters (Gmail, Microsoft Graph, Postmark, …)
/// that already hold decoded body content and normalized headers, so they can
/// feed langmail's cleaning pipeline without re-parsing MIME.
///
/// `html` and `text` are the raw, already-decoded bodies; langmail will still
/// strip invisible characters and hidden HTML text, convert HTML→Markdown,
/// and run the usual quote/signature/thread extraction on top.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedInput {
    /// HTML body, already decoded (UTF-8). When present, preferred over `text`.
    pub html: Option<String>,

    /// Plain-text body, already decoded (UTF-8). Used when `html` is `None`.
    pub text: Option<String>,

    /// Email subject line.
    pub subject: Option<String>,

    /// Sender address.
    pub from: Option<Address>,

    /// Recipient addresses.
    #[serde(default)]
    pub to: Vec<Address>,

    /// CC addresses.
    #[serde(default)]
    pub cc: Vec<Address>,

    /// Date as an ISO 8601 string (caller is responsible for parsing/formatting).
    pub date: Option<String>,

    /// RFC 2822 Message-ID header value (without surrounding angle brackets).
    pub rfc_message_id: Option<String>,

    /// In-Reply-To header values (for threading).
    pub in_reply_to: Option<Vec<String>>,

    /// References header values (for threading).
    pub references: Option<Vec<String>>,
}

/// How the links of an HTML body appear in [`ProcessedEmail::body`] and the
/// thread messages.
///
/// Links inside HTML a reader cannot see never appear, in either mode.
/// Plain-text bodies and [`ProcessedEmail::primary_cta`] are the same in both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkMode {
    /// Only the link text, in brackets: `[Security & access]`. Saves tokens,
    /// since email links are mostly tracking URLs.
    #[default]
    Drop,
    /// The link text with its target, as a Markdown link:
    /// `[Security & access](https://example.com/settings)`. Only `http`,
    /// `https`, `mailto` and `tel` targets are kept; a link with any other
    /// target renders as in [`LinkMode::Drop`], and one whose text is its
    /// target shows the URL once: `[https://example.com]`.
    /// Spaces, parentheses, angle brackets, backslashes and invisible
    /// characters in a target are percent-encoded. The same quotes, signature
    /// and footer are stripped
    /// as in [`LinkMode::Drop`].
    Inline,
}

/// Options for customizing preprocessing behavior.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreprocessOptions {
    /// Whether to strip quoted reply content. Default: true.
    #[serde(default = "default_true")]
    pub strip_quotes: bool,

    /// Whether to strip email signatures and trailing footer boilerplate
    /// (unsubscribe / preference links, "You are receiving this because…",
    /// the sender's postal address and copyright line). The signature is
    /// returned in [`ProcessedEmail::signature`]; the footer is dropped.
    /// Default: true.
    #[serde(default = "default_true")]
    pub strip_signature: bool,

    /// Maximum body length in characters, link targets included; a target
    /// that would not fit whole is left out. 0 = no limit. Default: 0.
    #[serde(default)]
    pub max_body_length: usize,

    /// How links in an HTML body appear: their text only, or their text with
    /// the target. Default: [`LinkMode::Drop`].
    #[serde(default)]
    pub links: LinkMode,
}

impl Default for PreprocessOptions {
    fn default() -> Self {
        Self {
            strip_quotes: true,
            strip_signature: true,
            max_body_length: 0,
            links: LinkMode::Drop,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Errors that can occur during preprocessing.
#[derive(Debug)]
pub enum LangmailError {
    /// The raw input could not be parsed as a valid email message.
    ParseFailed,
    /// A provider adapter (e.g. Gmail) could not interpret the supplied
    /// message: invalid JSON, missing `payload`, non-object input, or
    /// unexpected shape.
    InvalidGmailMessage(String),
    /// Gmail returned `body.attachmentId` instead of inline `body.data`.
    /// The caller must fetch the part via
    /// `gmail.users.messages.attachments.get` and inline the decoded
    /// content before retrying.
    BodyRequiresAttachmentFetch {
        /// MIME type of the body part that needs to be fetched.
        mime_type: String,
        /// The `attachmentId` Gmail returned in place of inline data.
        attachment_id: String,
    },
}

impl fmt::Display for LangmailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LangmailError::ParseFailed => write!(f, "Failed to parse email message"),
            LangmailError::InvalidGmailMessage(msg) => {
                write!(f, "preprocessGmail: {}", msg)
            }
            LangmailError::BodyRequiresAttachmentFetch {
                mime_type,
                attachment_id,
            } => write!(
                f,
                "preprocessGmail: {} body part has no inline data (body.attachmentId={:?}). \
                 Fetch the part via gmail.users.messages.attachments.get and set body.data \
                 before calling preprocessGmail.",
                mime_type, attachment_id
            ),
        }
    }
}

impl std::error::Error for LangmailError {}
