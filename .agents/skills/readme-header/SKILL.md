---
name: readme-header
description: >-
  Use when writing or changing the header of a public Langmail repository's
  README (everything above its first `##` section), the repository's GitHub
  About field, homepage, topics or social preview image, or the description in its
  package manifests (`package.json`, `Cargo.toml`, `pyproject.toml`,
  `server.json`).
---

# README header

Every public Langmail repository opens its README with the same header, so a
visitor learns in one screen what the project does, sees it working, and can
install it and join the Discord. The project leads; Langmail appears as a
small wordmark above the title and as the last link in the link row.

## The header

In this order, centered, with nothing else above the first `##` section:

1. The Langmail wordmark, linking to `https://langmail.me/?ref=<repo>`.
2. The repository name as the title (also the package name, where one is
   published).
3. The one-liner in bold, then at most two plain sentences on what it does
   and what it works with (which servers, clients or languages).
4. Badges from this list only, all `style=flat-square` and computed by
   shields.io: the version on each registry the project publishes to (npm,
   crates.io, PyPI), CI status on `main` where the repository runs CI, and
   the license as a registry reports it (`npm/l`, `crates/l`), or
   `github/license` for a repository that publishes nothing. Badges for tools
   we use (code style, semantic-release, review bots, "MCP compatible") go.
5. The Discord button, alone on its line.
6. One row of three to five links joined by middle dots. It ends with the
   hosted Langmail (`https://langmail.me/?ref=<repo>`), except in
   langmail-mcp, which is the server Langmail hosts.
7. What shows it working: the `mcpServers` config block for an MCP server,
   a short input and its output for a library, the install command for a
   collection of skills.

No emoji anywhere in the header or the About field. Whatever the old header
carried (a survey link, a "maintained by" line, a prompt for agents) moves
below the header or goes.

```html
<p align="center">
  <a href="https://langmail.me/?ref=<repo>">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/langmail/.github/main/assets/wordmark-dark.svg">
      <img alt="Langmail" src="https://raw.githubusercontent.com/langmail/.github/main/assets/wordmark-light.svg" width="120">
    </picture>
  </a>
</p>

<h1 align="center"><repo></h1>

<p align="center">
  <b><one-liner></b><br>
  <one or two sentences>
</p>

<p align="center">
  <a href="https://www.npmjs.com/package/<repo>"><img alt="npm" src="https://img.shields.io/npm/v/<repo>?style=flat-square"></a>
  <a href="https://github.com/langmail/<repo>/actions/workflows/<workflow>.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/langmail/<repo>/<workflow>.yml?branch=main&style=flat-square&label=CI"></a>
  <a href="https://github.com/langmail/<repo>#license"><img alt="License" src="https://img.shields.io/npm/l/<repo>?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://discord.gg/CabhN3xuyk"><img alt="Join us on Discord" src="https://img.shields.io/badge/Join%20us%20on%20Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" height="40"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="https://docs.langmail.me">Docs</a> ·
  <a href="https://langmail.me/?ref=<repo>">Hosted version</a>
</p>
```

If the repository's formatter rewraps the `<picture>` block, exclude that
block from formatting with the formatter's ignore comment. A `srcset` URL
split over two lines makes GitHub drop it, and dark mode then shows the light
wordmark.

## The registries show the same README

npm, crates.io and PyPI show the README their manifest or package folder
points to, as of the published version. Where that is a file of its own (a
Python package's `README.md`, say), it gets the same header. On every registry:

- Every image URL and every link to a file is absolute. A relative path breaks on the
  registries.
- crates.io keeps `<picture>`, `<source>` and `align`. PyPI keeps `<picture>`
  and `align` but drops `<source>`, so it always shows the `<img>`, which is
  why the `<img>` is the wordmark for a light background.
- A changed header or description reaches a registry with the package's next
  release. It needs no release of its own.

## The one-liner

One sentence of at most 100 characters (the MCP Registry's limit for
`server.json`) that says what the project gives the reader's agent or code.
An MCP server's starts with its protocol and "MCP server" ("CalDAV MCP
server: …"), the words people search for. It promises only what the project
does today. The same sentence goes into the GitHub About field and every
manifest's description.

## Around the header

- **Topics:** up to 20 lowercase topics, each a word someone searches for:
  the protocols (`caldav`, `imap`, `jmap`), the providers and clients it
  works with, `mcp`, `mcp-server` and `model-context-protocol` for an MCP
  server, `ai-agents` and the language.
- **Homepage:** the About field's website is the hosted Langmail
  (`https://langmail.me/?ref=<repo>`), as in the link row, and so is the
  manifests' `homepage`.
- **Install buttons** (VS Code, Cursor) are not header badges: they open
  the install section, which `mcp-distribution` owns, as does everything
  else below the header.
- **Social preview:** the card is `docs/social-preview/<repo>.png` in
  [langmail/factory](https://github.com/langmail/factory/blob/main/docs/github-settings.md#social-preview),
  rendered from the one-liner on `main`. GitHub takes it only through the
  repository's settings page, so when the one-liner changes, the Deploy
  section lists under **You**, after merge: render the card in
  langmail/factory (`node scripts/social-preview.mjs <repo>`), commit it there
  through a pull request, and upload it in Settings → General → Social
  preview.
- **Community files:** `langmail/.github` provides `CONTRIBUTING.md`,
  `CODE_OF_CONDUCT.md`, `SECURITY.md` and `SUPPORT.md` for every repository
  that has none of its own.
