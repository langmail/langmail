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
 *   (`{ links: LinkMode.Inline }` keeps link targets as `[text](url)`)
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
  /** Preprocess a raw email (RFC 5322 / `.eml` bytes) into an LLM-ready structure. */
  preprocess,
  /** Preprocess a raw email with custom options. */
  preprocessWithOptions,
  /** Same as `preprocess` but accepts a string instead of a Buffer. */
  preprocessString,
  /** Format a preprocessed email as an LLM-ready context string. */
  toLlmContext,
  /** Format a preprocessed email as an LLM-ready context string with options. */
  toLlmContextWithOptions,
  /** Old name of `RenderMode`, kept for compatibility. */
  NapiRenderMode,
  /** How `toLlmContextWithOptions` renders the body: `LatestOnly` or `ThreadHistory`. */
  NapiRenderMode as RenderMode,
  /** How `preprocessWithOptions` and `preprocessGmail` render links: `Drop` (text only) or `Inline` (`[text](url)`). */
  LinkMode,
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
  /** Options for `preprocessWithOptions` and `preprocessGmail`: what to strip, max body length, how links render. */
  PreprocessOptions,
  /** The cleaned body plus headers, threading, signature and CTA. */
  ProcessedEmail,
} from './native'

export {
  /** Preprocess a Gmail API message through langmail's cleaning pipeline. */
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
