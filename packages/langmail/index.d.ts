/**
 * Turns raw email into clean Markdown for LLMs.
 *
 * Parses a MIME message or a Gmail API message, converts HTML to Markdown
 * and strips quoted replies and signatures. Headers, threading and the
 * signature come back as fields of a {@link ProcessedEmail}.
 *
 * Core calls:
 * - `preprocess(raw: Buffer)` → `ProcessedEmail` (raw RFC 5322 / `.eml` bytes)
 * - `preprocessString(raw: string)` → `ProcessedEmail`
 * - `preprocessWithOptions(raw: Buffer, options: PreprocessOptions)` → `ProcessedEmail`
 * - `preprocessGmail(msg, options?)` → `ProcessedEmail` (Gmail API `format: 'full'` message)
 * - `toLlmContext(email)` → `string`, a compact block for an LLM prompt
 * - `toLlmContextWithOptions(email, { renderMode })` → `string`
 *
 * @example
 * ```ts
 * import { readFileSync } from 'node:fs'
 * import { preprocess, toLlmContext } from 'langmail'
 *
 * const email = preprocess(readFileSync('message.eml'))
 * console.log(toLlmContext(email))
 * ```
 *
 * Parse failures throw an `Error`. Guides and the full API:
 * https://docs.langmail.me/library
 *
 * @packageDocumentation
 */

// Public type surface for the langmail Node package.
//
// Hand-written wrapper around the NAPI-RS generated `native.d.ts`. Keep
// this file in sync with `index.js`: exactly the exports listed here are
// the ones re-exported from `index.js`. `preprocessParsed` and its
// `NapiParsedInput` input type are omitted on purpose — they are
// internal implementation details of the provider adapters.
//
// The `Napi`-prefixed names come from the NAPI-RS generator; we re-export
// them under clean, unprefixed aliases (`Address`, `CallToAction`, `LlmContextOptions`,
// `RenderMode`, `ThreadMessage`) which are the canonical public names. The
// prefixed names remain exported for backward compatibility.
//
// Value re-exports (functions, const enums) and type re-exports
// (interfaces) are kept on separate `export` / `export type` lines so
// downstream packages with `verbatimModuleSyntax` / `--isolatedModules`
// compile cleanly against them.

export {
  /** Parse raw email bytes (RFC 5322 / `.eml`) into a `ProcessedEmail`. */
  preprocess,
  /** Same as `preprocess`, with `PreprocessOptions`. */
  preprocessWithOptions,
  /** Same as `preprocess`, but takes a string. */
  preprocessString,
  /** Render a `ProcessedEmail` as a plain-text block for an LLM prompt. */
  toLlmContext,
  /** Same as `toLlmContext`, with `LlmContextOptions` (e.g. thread history). */
  toLlmContextWithOptions,
  /** Old name of `RenderMode`, kept for compatibility. */
  NapiRenderMode,
  /** How `toLlmContextWithOptions` renders the body: `LatestOnly` or `ThreadHistory`. */
  NapiRenderMode as RenderMode,
} from './native'

export type {
  /** Old name of `Address`, kept for compatibility. */
  NapiAddress,
  /** An email address with optional display name. */
  NapiAddress as Address,
  /** Old name of `CallToAction`, kept for compatibility. */
  NapiCallToAction,
  /** The primary call-to-action link of an HTML email. */
  NapiCallToAction as CallToAction,
  /** Old name of `LlmContextOptions`, kept for compatibility. */
  NapiLlmContextOptions,
  /** Options for `toLlmContextWithOptions`. */
  NapiLlmContextOptions as LlmContextOptions,
  /** Old name of `ThreadMessage`, kept for compatibility. */
  NapiThreadMessage,
  /** One message of the quoted reply chain (oldest first). */
  NapiThreadMessage as ThreadMessage,
  /** Options for `preprocessWithOptions` and `preprocessGmail`: what to strip, max body length. */
  PreprocessOptions,
  /** The cleaned body plus headers, threading, signature and CTA. */
  ProcessedEmail,
} from './native'

export {
  /** Preprocess a Gmail API message (`users.messages.get`, `format: 'full'`). */
  preprocessGmail,
} from './src/adapters/gmail'
export type {
  /** The subset of `gmail_v1.Schema$Message` that `preprocessGmail` reads. */
  GmailMessage,
  /** The subset of `gmail_v1.Schema$MessagePart` that `preprocessGmail` reads. */
  GmailMessagePart,
  /** A bare Gmail message or the googleapis response wrapping one. */
  GmailInput,
} from './src/adapters/gmail'
