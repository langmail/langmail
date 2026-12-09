# Sources for `mcp-distribution`

The SKILL.md distils these. Sources were checked on 2026-12-04. The full
research, with every source and what it could not confirm, is in
[`research/mcp-server-marketing/`](https://github.com/langmail/factory/tree/main/research/mcp-server-marketing)
(start at `playbook.md`).

| Claim in SKILL.md | Source |
| --- | --- |
| README order: entity statement, install buttons, per-client `<details>` blocks with the `mcpServers` JSON, configuration, security, a tool reference marked read-only or not. Install button URL forms for VS Code and Cursor. | [playwright-mcp README](https://raw.githubusercontent.com/microsoft/playwright-mcp/main/README.md); [github-mcp-server README](https://raw.githubusercontent.com/github/github-mcp-server/main/README.md) |
| npm search matches title, description, README and keywords. | [npm Docs: searching for packages](https://docs.npmjs.com/searching-for-and-choosing-packages-to-download/) |
| `server.json` schema 2025-12-11, `title`, `websiteUrl`, `remotes`, `packages[].environmentVariables` with `isRequired` and `isSecret`; `mcpName` must match the `server.json` name; the npm package is published first. | [server.json schema](https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json); [MCP Registry: package types](https://modelcontextprotocol.io/registry/package-types); [Registry Aggregators docs](https://modelcontextprotocol.io/registry/registry-aggregators); [modelcontextprotocol/registry](https://github.com/modelcontextprotocol/registry) |
| Registry metadata is fixed per version, so publishing belongs in release CI. Downstream catalogs (PulseMCP, mcp.directory) read the registry; the GitHub MCP Registry is curated, by email to GitHub partnerships after publishing. | [roxyapi](https://roxyapi.com/blogs/mcp-registries-where-to-list-your-server-2026); [GitHub Blog](https://github.blog/ai-and-ml/generative-ai/how-to-find-install-and-manage-mcp-servers-with-the-github-mcp-registry/) |
| npm trusted publishing publishes provenance; `npm audit signatures` checks it. The postmark-mcp incident is why the security section says how to check. | [npm docs: trusted publishers](https://docs.npmjs.com/trusted-publishers); [The Register](https://www.theregister.com/2025/09/29/postmark_mcp_server_code_hijacked/) |
| Glama crawls GitHub, builds the server, starts it with no credentials and scores `tools/list`; a server without a LICENSE cannot be installed; org repositories claim with `glama.json`. | [dev.to: Glama clones your repo](https://dev.to/kfuras/glama-clones-your-repo-smithery-proxies-your-http-mcpso-wants-a-markdown-line-18f5); [Glama methodology](https://glama.ai/mcp/methodology); [toolfound.com](https://toolfound.com/guides/mcp-server-directories) |
| awesome-mcp-servers requires a backlink to the Glama listing and checks it before merging; only remote-only servers (no installable package) go to awesome-remote-mcp-servers. | [CONTRIBUTING.md](https://raw.githubusercontent.com/punkpeye/awesome-mcp-servers/main/CONTRIBUTING.md) |
| Docker MCP Catalog: PR with `servers/<name>/server.yaml` to `docker/mcp-registry`; a Dockerfile; MIT or Apache-2.0 "are great, GPL is not"; it checks the server lists its tools. | [docker/mcp-registry CONTRIBUTING.md](https://github.com/docker/mcp-registry/blob/main/CONTRIBUTING.md); [toolfound.com](https://toolfound.com/guides/mcp-server-directories) |
| Anthropic's directory: a connector must call the submitter's own first-party APIs; descriptions must not promote products or services. | [Claude connector review criteria](https://claude.com/docs/connectors/building/review-criteria.md); [Claude docs: Publish to the directory](https://claude.com/docs/directory/publish) |
| PulseMCP stopped taking submissions; Smithery shut down its hosting, API and CLI on 31 October 2026 and keeps a directory. | [smithery.ai/future](https://smithery.ai/future); [mentionagent.ai](https://mentionagent.ai/blog/mcp-server-directories/) |
| jmap.io's software page and Stalwart's integrations page list no MCP servers yet. | [jmap.io](https://jmap.io/software/); [Stalwart integrations](https://stalw.art/integrations) |
| The JMAP MCP Show HN asked about Stalwart, read-only mode and a mail that tells the assistant to forward mail. Show HN rules. | [HN 44915220](https://news.ycombinator.com/item?id=44915220); [Show HN guidelines](https://news.ycombinator.com/showhn.html) |
| r/selfhosted routes new projects to a weekly thread with an AI-involvement note. | [r/selfhosted mod post mirror](https://r.datuan.dev/r/selfhosted/s/wDxfKlAa76) |

## Where we depart from the research

- The research recommends a DNS-verified registry namespace. We keep
  `io.github.langmail/`: a move leaves second entries in the catalogs that
  copy the registry.
- The research's server prefix on tool names: see `mcp-tool-design`'s
  `references/sources.md`.
