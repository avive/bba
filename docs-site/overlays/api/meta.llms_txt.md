## Example

```sh
curl -s '%API_ORIGIN%/llms.txt'
```

No CLI equivalent.

## Behavior and limits

- **A pointer, not the index.** This short Markdown file (under 1 KB) points to the full agent index on the docs site, `%DOCS_ORIGIN%/llms.txt`, plus the skill playbook, OpenAPI and the MCP endpoint.
- **Content type.** `text/markdown; charset=utf-8`.
- **No account, no storage.**
