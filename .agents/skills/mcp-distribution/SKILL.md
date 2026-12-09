---
name: mcp-distribution
description: >-
  Use when writing or reviewing, in a public Langmail MCP server repository,
  the README below its header (install, configuration, security, tools,
  FAQ), `server.json`, the `package.json` fields directories and npm search
  read (`keywords`, `homepage`, `mcpName`), how the server starts without an
  account configured, a directory listing (MCP Registry, Glama,
  awesome-mcp-servers, Docker MCP Catalog) or a launch post.
---

# MCP distribution

A public Langmail MCP server is found through directories, npm and GitHub
search, and AI assistants that read all three. This skill owns what the
repository carries so they find it, and so a visitor can install it or move
to the hosted Langmail. The header, About field, topics and one-liner are
`readme-header`'s; tool names, descriptions and annotations are
`mcp-tool-design`'s. The evidence behind each rule is in
`references/sources.md`.

## README body

After the `readme-header` header, in this order:

1. **Install** (`## Install`, which the header's link row points to). The
   VS Code and Cursor install buttons at the top of the section, each
   encoding the server's entry from the JSON below (not the whole
   `mcpServers` block):
   `https://insiders.vscode.dev/redirect/mcp/install?name=<repo>&config=<URL-encoded JSON>`
   and `https://cursor.com/en/install-mcp?name=<repo>&config=<base64 JSON>`.
   Then one `<details>` block per client (Claude Desktop, Claude Code,
   Cursor, VS Code, others) with the config file's path and the
   `mcpServers` JSON or CLI one-liner (`npx -y <repo>`).
2. **Configuration**: a table of every environment variable (name,
   required, default, meaning), then presets for the providers people use
   (iCloud, Fastmail, Nextcloud, Gmail and so on, as the protocol allows).
3. **Security and permissions**: what the server can change or send and
   what it cannot, any read-only or access-level setting, where credentials
   go (app passwords, never the account password where the provider offers
   one), that mail or event text is data and never instructions (prompt
   injection), "no telemetry", and how to check the npm package came from
   this repository's CI (`npm audit signatures`).
4. **Supported providers**: a table with a status for each (tested, works,
   known issue).
5. **Tools**: each tool with whether it only reads, generated from the code
   where the repository generates it.
6. **Example prompts**: at least three, in plain text.
7. **FAQ**, including self-hosted versus the hosted Langmail, answered
   honestly, and how this server differs from others for the protocol.
8. **The sibling servers**: one line linking caldav-mcp, carddav-mcp,
   imap-mcp and langmail-mcp, without the repository's own.

No emoji headings. Every capability the README claims exists in the code.

## Metadata

- `package.json`: `keywords` with the protocol, the providers, the clients,
  `mcp`, `mcp-server` and `model-context-protocol`; `homepage` as
  `readme-header` says; `mcpName` equal to the `server.json` `name`.
- `server.json` (schema `2025-12-11`): `name` under `io.github.langmail/`,
  kept there (moving to a domain namespace leaves second entries in the
  directories that copy the registry); `title`; `description` as
  `readme-header`'s one-liner; `websiteUrl` as the homepage; every
  environment variable in `packages[].environmentVariables` with
  `isRequired` and `isSecret`; for langmail-mcp, a `remotes` entry for the hosted endpoint
  its README names.
- The registry entry and the npm package are published from CI on each
  release (npm trusted publishing, so each version carries provenance), and
  the `server.json` version equals the npm version. Registry metadata is
  fixed per version: a changed description needs a release.

## Starting without credentials

Directories list tools by starting the server with no account: Glama builds
the repository in a container and calls `tools/list`, and the Docker
catalog does the same. So the server answers `initialize` and `tools/list`
with nothing configured, and each tool call then fails with an error that
names the variables to set.

When nothing is configured, the server may print one line on stderr
pointing at the hosted Langmail (`https://langmail.me/?ref=<repo>`). Never
in a tool description, a tool result or an error the model reads: Claude's
directory rejects promotion there, and the model is not its audience.

## Listings

Each server keeps these, and its README links only the ones it has:

| Listing | What it needs |
| --- | --- |
| Official MCP Registry | Published from CI (Metadata). Feeds PulseMCP, mcp.directory and other catalogs. |
| GitHub MCP Registry (VS Code's `@mcp` gallery) | Curated: once in the official registry, a person emails `partnerships@github.com`. |
| Glama | Crawled from GitHub, then claimed with a root `glama.json` (`{"$schema": "https://glama.ai/mcp/schemas/server.json", "maintainers": [<GitHub accounts>]}`). Needs a LICENSE and the start without credentials. Its badge goes in the README, below the install buttons. |
| punkpeye/awesome-mcp-servers | One line in the right category, by PR, once the Glama badge is in the README (the list checks it). Every server here is an installable package, so the main list, not awesome-remote-mcp-servers. |
| Docker MCP Catalog | A PR to `docker/mcp-registry` adding `servers/<repo>/server.yaml`. Needs a Dockerfile in the repository and a permissive license (MIT or Apache-2.0, not GPL); the catalog lists the tools by starting the server. |
| Protocol communities | jmap.io's software page for langmail-mcp (JMAP); Stalwart's integrations page for the mail servers. |
| Anthropic's connector directory | The hosted endpoint only: it takes servers that call the submitter's own service, so the three protocol servers do not qualify on their own. |

PulseMCP takes no submissions, and Smithery closed its hosting and keeps
only a directory: neither needs action.
mcp.so, mcpservers.org, LobeHub and others copy the registry or crawl
GitHub; what they need is that their entry points at
`github.com/langmail/<repo>`, not an old owner.

## Before a launch post

A post goes out only when the repository meets this skill and
`readme-header`, the security section is written, and the questions the
earlier JMAP MCP Show HN thread asked have answers in the README: Stalwart
compatibility, read-only use, and what happens when a mail tells the
assistant to forward mail.

- **Show HN:** links the GitHub repository, works without a signup, no
  request for votes, and the author stays to answer.
- **r/selfhosted:** only in the weekly new-project thread, with the
  AI-involvement note it asks for.
- Anywhere else, a person reads the community's rules first.
