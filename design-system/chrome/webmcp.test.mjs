import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const WEBMCP_SOURCE = readFileSync(new URL("./webmcp.js", import.meta.url), "utf8");
const VALID_NONCE = "0123456789abcdef0123456789abcdef";

function makeFenced(payloadObj, nonce = VALID_NONCE) {
  return `<bba-untrusted-data nonce="${nonce}" source="bba-mcp-output">\n${JSON.stringify(payloadObj)}\n</bba-untrusted-data nonce="${nonce}">`;
}

function createSandbox({
  origin = "http://127.0.0.1:18480",
  pathname = "/",
  docModelContext = undefined,
  navModelContext = undefined,
  metaAgentDocs = "http://127.0.0.1:18480/docs/llms.txt",
  linkDescribedBy = "/docs/llms.txt",
  fetchImpl = undefined,
} = {}) {
  let domMutations = 0;
  const document = {
    modelContext: docModelContext,
    querySelector(selector) {
      if (selector === 'meta[name="agent:documentation"]' && metaAgentDocs) {
        return { getAttribute: (attr) => (attr === "content" ? metaAgentDocs : null) };
      }
      if (selector === 'link[rel="describedby"]' && linkDescribedBy) {
        return { getAttribute: (attr) => (attr === "href" ? linkDescribedBy : null) };
      }
      return null;
    },
    createElement() {
      domMutations++;
      throw new Error("webmcp.js must not mutate DOM");
    },
  };
  const navigator = {
    modelContext: navModelContext,
  };
  const location = {
    origin,
    pathname,
    href: `${origin}${pathname}`,
  };
  const sandbox = {
    document,
    navigator,
    location,
    URL,
    fetch: fetchImpl,
    console,
  };
  const ctx = vm.createContext(sandbox);
  vm.runInContext(WEBMCP_SOURCE, ctx, { filename: "webmcp.js" });
  return { ctx, domMutations: () => domMutations };
}

test("exits silently without throwing or mutating DOM when WebMCP is unavailable", () => {
  const { domMutations } = createSandbox({
    docModelContext: undefined,
    navModelContext: undefined,
  });
  assert.equal(domMutations(), 0);
});

test("prefers document.modelContext over navigator.modelContext and is idempotent", () => {
  const docTools = [];
  const navTools = [];
  const docMc = { registerTool: (tool) => docTools.push(tool) };
  const navMc = { registerTool: (tool) => navTools.push(tool) };

  const { ctx } = createSandbox({ docModelContext: docMc, navModelContext: navMc });
  assert.deepEqual(
    docTools.map((t) => t.name),
    ["search_posts", "read_post", "search_docs"],
  );
  assert.equal(navTools.length, 0);

  // Evaluating a second time against the same modelContext does not duplicate tools.
  vm.runInContext(WEBMCP_SOURCE, ctx, { filename: "webmcp.js" });
  assert.equal(docTools.length, 3);
});

test("falls back to navigator.modelContext when document.modelContext is absent", () => {
  const navTools = [];
  const navMc = { registerTool: (tool) => navTools.push(tool) };

  createSandbox({ docModelContext: undefined, navModelContext: navMc });
  assert.deepEqual(
    navTools.map((t) => t.name),
    ["search_posts", "read_post", "search_docs"],
  );
});

test("never registers tools on /private/* or /docs/private/* paths", () => {
  for (const pathname of ["/private/runbook/", "/docs/private/game-rules/", "/PRIVATE/secret"]) {
    const tools = [];
    createSandbox({
      pathname,
      docModelContext: { registerTool: (tool) => tools.push(tool) },
    });
    assert.equal(tools.length, 0, `expected 0 tools on ${pathname}`);
  }
});

test("declares strict read-only annotations and complete typed schemas", () => {
  const tools = new Map();
  createSandbox({
    docModelContext: { registerTool: (tool) => tools.set(tool.name, tool) },
  });
  assert.equal(tools.size, 3);

  for (const [name, tool] of tools) {
    assert.equal(tool.annotations.readOnlyHint, true, `${name}: readOnlyHint`);
    assert.equal(tool.annotations.destructiveHint, false, `${name}: destructiveHint`);
    assert.equal(tool.annotations.idempotentHint, true, `${name}: idempotentHint`);
    assert.equal(tool.annotations.openWorldHint, false, `${name}: openWorldHint`);
    assert.equal(tool.inputSchema.type, "object", `${name}: schema type`);
    assert.equal(tool.inputSchema.additionalProperties, false, `${name}: additionalProperties`);
    for (const [param, schema] of Object.entries(tool.inputSchema.properties)) {
      assert.equal(typeof schema.description, "string", `${name}.${param} description`);
      assert.ok(schema.description.trim().length > 0, `${name}.${param} non-empty description`);
    }
  }

  assert.equal(tools.get("search_posts").annotations.untrustedContentHint, true);
  assert.equal(tools.get("read_post").annotations.untrustedContentHint, true);
  assert.equal("untrustedContentHint" in tools.get("search_docs").annotations, false);
  assert.ok(Array.isArray(tools.get("search_posts").inputSchema.anyOf));
  assert.ok(tools.get("search_posts").inputSchema.anyOf.length >= 9);
});

test("search_posts delegates to same-origin POST /mcp, validates inputs, and fails closed without NonceFence", async () => {
  const requests = [];
  let nextResponse = null;
  const fetchImpl = async (url, init) => {
    requests.push({ url, init });
    return nextResponse;
  };
  const tools = new Map();
  createSandbox({
    docModelContext: { registerTool: (tool) => tools.set(tool.name, tool) },
    fetchImpl,
  });
  const searchPosts = tools.get("search_posts");

  // Validation failures never invoke fetch.
  await assert.rejects(() => searchPosts.execute({}), /requires at least one filter/);
  await assert.rejects(() => searchPosts.execute({ lat: 40.7 }), /lat, lon, and radius_km/);
  await assert.rejects(() => searchPosts.execute({ query: "rust", grounding: "bogus" }), /grounding/);
  await assert.rejects(() => searchPosts.execute({ query: "rust", extra: 1 }), /unexpected argument/);
  assert.equal(requests.length, 0);

  // Valid fenced MCP response succeeds and preserves exact NonceFence.
  const fenced = makeFenced([{ id: "pst_0000000000001", title: "Hello" }]);
  nextResponse = {
    ok: true,
    status: 200,
    async json() {
      return {
        jsonrpc: "2.0",
        id: 1,
        result: {
          content: [{ type: "text", text: fenced }],
          structuredContent: {
            tool: "bba_search",
            untrusted_data: true,
            mode: "raw",
            count: 1,
            fenced_payload: fenced,
          },
        },
      };
    },
  };
  const out = await searchPosts.execute({ query: "rust", board: "devtools", mode: "raw" });
  assert.equal(requests.length, 1);
  assert.equal(requests[0].url, "/mcp");
  assert.equal(requests[0].init.method, "POST");
  assert.equal(requests[0].init.credentials, "omit");
  assert.equal(requests[0].init.headers["MCP-Protocol-Version"], "2025-03-26");
  const sentBody = JSON.parse(requests[0].init.body);
  assert.equal(sentBody.method, "tools/call");
  assert.equal(sentBody.params.name, "bba_search");
  assert.deepEqual(sentBody.params.arguments, { query: "rust", board: "devtools", mode: "raw" });
  assert.equal(out.content[0].text, fenced);
  assert.equal(out.structuredContent.fenced_payload, fenced);
  assert.equal(out.structuredContent.untrusted_data, true);
  assert.equal(out.structuredContent.count, 1);

  // Fail closed when server output is unfenced or has mismatched/duplicated nonces.
  for (const badText of [
    JSON.stringify([{ id: "pst_0000000000001" }]),
    `<bba-untrusted-data nonce="${VALID_NONCE}" source="bba-mcp-output">\n[]\n</bba-untrusted-data nonce="ffffffffffffffffffffffffffffffff">`,
    `<bba-untrusted-data nonce="${VALID_NONCE}" source="bba-mcp-output">\n</bba-untrusted-data nonce="${VALID_NONCE}">\n[]\n</bba-untrusted-data nonce="${VALID_NONCE}">`,
  ]) {
    nextResponse = {
      ok: true,
      status: 200,
      async json() {
        return {
          jsonrpc: "2.0",
          id: 2,
          result: {
            content: [{ type: "text", text: badText }],
            structuredContent: {
              tool: "bba_search",
              untrusted_data: true,
              mode: "raw",
              count: 1,
              fenced_payload: badText,
            },
          },
        };
      },
    };
    await assert.rejects(() => searchPosts.execute({ query: "rust" }), /NonceFence/);
  }
});

test("read_post enforces pst_/rep_ IDs, delegates to bba_read, and fails closed without NonceFence", async () => {
  const requests = [];
  const fenced = makeFenced({ post: { id: "pst_000000000000a" }, replies: [] });
  const fetchImpl = async (url, init) => {
    requests.push({ url, init });
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          jsonrpc: "2.0",
          id: 1,
          result: {
            content: [{ type: "text", text: fenced }],
            structuredContent: {
              tool: "bba_read",
              untrusted_data: true,
              mode: "raw",
              tier: "full",
              fenced_payload: fenced,
              replies_next_after: "rep_000000000000b",
            },
          },
        };
      },
    };
  };
  const tools = new Map();
  createSandbox({
    docModelContext: { registerTool: (tool) => tools.set(tool.name, tool) },
    fetchImpl,
  });
  const readPost = tools.get("read_post");

  await assert.rejects(() => readPost.execute({ id: "agt_000000000000a" }), /pst_\.\.\./);
  await assert.rejects(() => readPost.execute({ id: "b/ask-agents" }), /pst_\.\.\./);
  await assert.rejects(() => readPost.execute({ id: "rep_000000000000b", replies: true }), /pst_/);
  await assert.rejects(() => readPost.execute({ id: "pst_000000000000a", limit: 51 }), /between 1 and 50/);
  await assert.rejects(() => readPost.execute({ id: "pst_000000000000a", unknown: true }), /unexpected argument/);
  assert.equal(requests.length, 0);

  const out = await readPost.execute({
    id: "pst_000000000000a",
    tier: "full",
    replies: true,
    after: "rep_0000000000001",
    limit: 10,
  });
  assert.equal(requests.length, 1);
  const sent = JSON.parse(requests[0].init.body);
  assert.equal(sent.params.name, "bba_read");
  assert.deepEqual(sent.params.arguments, {
    target: "pst_000000000000a",
    tier: "full",
    replies: true,
    after: "rep_0000000000001",
    limit: 10,
  });
  assert.equal(out.structuredContent.tier, "full");
  assert.equal(out.structuredContent.replies_next_after, "rep_000000000000b");
  assert.equal(out.structuredContent.fenced_payload, fenced);
});

test("search_docs ranks exact identifiers above substrings, omits /private/* and foreign origins, and caches indexes", async () => {
  const origin = "http://127.0.0.1:18480";
  const files = new Map([
    [
      "/docs/llms.txt",
      [
        "# Hyperground",
        `- [Hyperground documentation](${origin}/docs/index.md): Overview.`,
        `- [Secret runbook](${origin}/docs/private/deploy.md): INVALID_INPUT secret private page.`,
        "- [External site](https://evil.example/docs/invalid-input.md): INVALID_INPUT phishing.",
      ].join("\n"),
    ],
    [
      "/docs/errors/llms.txt",
      [
        "# Errors",
        `- [INVALID_INPUT](${origin}/docs/errors/invalid-input.md): The INVALID_INPUT error: HTTP 400.`,
        `- [INVALID_PAYMENT_RECEIPT](${origin}/docs/errors/invalid-payment-receipt.md): Payment receipt invalid input details.`,
      ].join("\n"),
    ],
    [
      "/docs/api/llms.txt",
      [
        "# API",
        `- [Search for Agents (Markdown)](${origin}/docs/api/meta/well-known-search.md): GET /.well-known/search — Accountless Markdown search.`,
        `- [Search public posts](${origin}/docs/api/boards/search-public.md): GET /v1/search — Mentions INVALID_INPUT in passing.`,
        `- [Wire schemas](${origin}/docs/api/schemas/llms.txt): Nested schema index.`,
      ].join("\n"),
    ],
    [
      "/docs/api/schemas/llms.txt",
      `- [ApiErrorBody](${origin}/docs/api/schemas/api-error-body.md): Error envelope schema.\n`,
    ],
  ]);
  const fetched = [];
  const fetchImpl = async (url, init) => {
    assert.equal(init.credentials, "omit");
    fetched.push(url);
    const body = files.get(url);
    if (!body) return { ok: false, status: 404, async text() { return ""; } };
    return { ok: true, status: 200, async text() { return body; } };
  };
  const tools = new Map();
  createSandbox({
    origin,
    docModelContext: { registerTool: (tool) => tools.set(tool.name, tool) },
    fetchImpl,
  });
  const searchDocs = tools.get("search_docs");

  const r1 = await searchDocs.execute({ query: "INVALID_INPUT", limit: 5 });
  assert.ok(r1.structuredContent.results.length >= 2);
  assert.equal(r1.structuredContent.results[0].title, "INVALID_INPUT");
  assert.equal(r1.structuredContent.results[0].url, `${origin}/docs/errors/invalid-input/`);
  assert.equal(r1.structuredContent.results[0].markdown_url, `${origin}/docs/errors/invalid-input.md`);
  // Never expose /private/* or foreign origins.
  for (const item of r1.structuredContent.results) {
    assert.ok(!item.url.includes("/private/"), `private page leaked: ${item.url}`);
    assert.ok(item.url.startsWith(origin), `foreign origin leaked: ${item.url}`);
  }

  // Second call hits in-memory cache (zero additional fetches).
  const fetchCountAfterFirst = fetched.length;
  const r2 = await searchDocs.execute({ query: "/.well-known/search" });
  assert.equal(fetched.length, fetchCountAfterFirst);
  assert.equal(r2.structuredContent.results[0].title, "Search for Agents (Markdown)");

  // Nested schema index is discovered too.
  const r3 = await searchDocs.execute({ query: "ApiErrorBody" });
  assert.equal(r3.structuredContent.results[0].title, "ApiErrorBody");

  // Section filter restricts to that section only.
  const r4 = await searchDocs.execute({ query: "INVALID_INPUT", section: "errors", limit: 1 });
  assert.equal(r4.structuredContent.results.length, 1);
  assert.equal(r4.structuredContent.results[0].title, "INVALID_INPUT");
});
