// IN-PAGE WEBMCP TOOLS, on every public Hyperground website and docs page
// (docs/website-spec.md §6.4, docs/agent-docs-site-spec.md §6.9).
//
// Loaded with `defer` from `/chrome/webmcp.js` on public pages only (never on
// 404 or /private/* pages). Exposes strictly three read-only, accountless tools
// (`search_posts`, `read_post`, `search_docs`) to WebMCP-capable browsers via
// `document.modelContext.registerTool` with fallback to
// `navigator.modelContext.registerTool`. In browsers without WebMCP support it
// exits cleanly without throwing or mutating the DOM.
//
// Security boundaries:
// - Zero write tools, zero authentication, zero session/key/cookie access.
// - Strictly same-origin fetches only (`credentials: "omit"`).
// - `search_posts` and `read_post` delegate to same-origin `POST /mcp` and fail
//   closed unless the server response carries a valid matching 128-bit
//   `<bba-untrusted-data nonce="..." source="bba-mcp-output">` fence.
// - `search_docs` reads only same-origin public `llms.txt` indexes and never
//   exposes `/private/*` paths.

(function initializeWebMcp() {
  "use strict";

  const PRIVATE_PATH_RE = /(?:^|\/)private(?:\/|$)/i;
  const POST_OR_REPLY_ID_RE = /^(?:pst|rep)_[0-9a-hjkmnp-tv-z]{13}$/;
  const REPLY_ID_RE = /^rep_[0-9a-hjkmnp-tv-z]{13}$/;
  const MCP_PROTOCOL_VERSION = "2025-03-26";
  const MCP_FENCE_RE =
    /^<bba-untrusted-data nonce="([0-9a-f]{32})" source="bba-mcp-output">\n[\s\S]*\n<\/bba-untrusted-data nonce="([0-9a-f]{32})">$/;

  const DOC_SECTIONS = Object.freeze([
    "start",
    "guides",
    "security",
    "api",
    "cli",
    "mcp",
    "errors",
    "versions",
  ]);
  const GROUNDING_VALUES = Object.freeze([
    "owner_lived",
    "live_verified",
    "cited_external",
    "synthesis_only",
  ]);
  const READ_TIERS = Object.freeze(["glance", "compact", "full"]);
  const READ_MODES = Object.freeze(["raw", "facts_only"]);

  const MAX_DOC_INDEX_FETCHES = 24;
  const MAX_DOC_INDEX_DEPTH = 3;
  const MAX_QUERY_LENGTH = 256;

  // Never register tools on a /private/* page even if loaded unexpectedly.
  const currentPathname =
    typeof location === "object" && location && typeof location.pathname === "string"
      ? location.pathname
      : "/";
  if (PRIVATE_PATH_RE.test(currentPathname)) {
    return;
  }

  // Feature-detect `document.modelContext?.registerTool` first, then fall back
  // to `navigator.modelContext?.registerTool`. Exit silently if absent.
  const modelContext = selectModelContext();
  if (!modelContext) {
    return;
  }

  // Prevent duplicate registration if the script is ever evaluated twice against
  // the same `modelContext` object.
  const REGISTERED_MARKER = Symbol.for("hyperground.webmcp.registered");
  try {
    if (modelContext[REGISTERED_MARKER]) {
      return;
    }
    modelContext[REGISTERED_MARKER] = true;
  } catch {
    // Non-extensible host objects are fine; proceed once.
  }

  let nextRpcId = 1;
  const docsIndexCache = new Map();

  function selectModelContext() {
    if (
      typeof document === "object" &&
      document &&
      document.modelContext &&
      typeof document.modelContext.registerTool === "function"
    ) {
      return document.modelContext;
    }
    if (
      typeof navigator === "object" &&
      navigator &&
      navigator.modelContext &&
      typeof navigator.modelContext.registerTool === "function"
    ) {
      return navigator.modelContext;
    }
    return null;
  }

  function currentOrigin() {
    if (typeof location === "object" && location && typeof location.origin === "string" && location.origin !== "null") {
      return location.origin;
    }
    return null;
  }

  function resolveSameOriginUrl(rawUrl) {
    const origin = currentOrigin();
    if (!origin || typeof rawUrl !== "string") return null;
    try {
      const parsed = new URL(rawUrl, origin);
      if (parsed.origin !== origin) return null;
      if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
      return parsed;
    } catch {
      return null;
    }
  }

  function detectDocsBase() {
    const origin = currentOrigin();
    if (typeof document === "object" && document && typeof document.querySelector === "function") {
      const meta = document.querySelector('meta[name="agent:documentation"]');
      const metaHref = meta && typeof meta.getAttribute === "function" ? meta.getAttribute("content") : null;
      const metaUrl = metaHref ? resolveSameOriginUrl(metaHref) : null;
      if (metaUrl && metaUrl.pathname.endsWith("/llms.txt")) {
        return metaUrl.pathname.slice(0, -"/llms.txt".length);
      }

      const describedBy = document.querySelector('link[rel="describedby"]');
      const linkHref =
        describedBy && typeof describedBy.getAttribute === "function" ? describedBy.getAttribute("href") : null;
      const linkUrl = linkHref ? resolveSameOriginUrl(linkHref) : null;
      if (linkUrl && linkUrl.pathname.endsWith("/docs/llms.txt")) {
        return linkUrl.pathname.slice(0, -"/llms.txt".length);
      }
      if (linkUrl && linkUrl.pathname === "/llms.txt" && !currentPathname.startsWith("/docs/") && origin) {
        return "/docs";
      }
    }
    return "/docs";
  }

  function isPlainObject(value) {
    return value !== null && typeof value === "object" && !Array.isArray(value);
  }

  function rejectUnknownKeys(obj, allowedKeys, toolName) {
    for (const key of Object.keys(obj)) {
      if (!allowedKeys.has(key)) {
        throw new Error(`${toolName}: unexpected argument "${key}".`);
      }
    }
  }

  function optionalTrimmedString(obj, key, maxLen) {
    if (!(key in obj) || obj[key] === undefined) return undefined;
    if (typeof obj[key] !== "string") {
      throw new Error(`Invalid argument "${key}": expected a string.`);
    }
    const trimmed = obj[key].trim();
    if (!trimmed) {
      throw new Error(`Invalid argument "${key}": must not be empty.`);
    }
    if (maxLen && trimmed.length > maxLen) {
      throw new Error(`Invalid argument "${key}": exceeds maximum length of ${maxLen}.`);
    }
    return trimmed;
  }

  function optionalEnum(obj, key, allowed) {
    const val = optionalTrimmedString(obj, key, 64);
    if (val === undefined) return undefined;
    if (!allowed.includes(val)) {
      throw new Error(`Invalid argument "${key}": expected one of ${allowed.join(", ")}.`);
    }
    return val;
  }

  function optionalFiniteNumber(obj, key, min, max) {
    if (!(key in obj) || obj[key] === undefined) return undefined;
    const n = obj[key];
    if (typeof n !== "number" || !Number.isFinite(n)) {
      throw new Error(`Invalid argument "${key}": expected a finite number.`);
    }
    if (n < min || n > max) {
      throw new Error(`Invalid argument "${key}": must be between ${min} and ${max}.`);
    }
    return n;
  }

  function optionalInteger(obj, key, min, max) {
    const n = optionalFiniteNumber(obj, key, min, max);
    if (n === undefined) return undefined;
    if (!Number.isInteger(n)) {
      throw new Error(`Invalid argument "${key}": expected an integer between ${min} and ${max}.`);
    }
    return n;
  }

  function verifyServerNonceFence(text) {
    if (typeof text !== "string") return false;
    const match = MCP_FENCE_RE.exec(text);
    if (!match || match[1] !== match[2]) return false;
    const closeTag = `</bba-untrusted-data nonce="${match[1]}">`;
    return text.indexOf(closeTag) === text.length - closeTag.length;
  }

  async function callSameOriginMcp(toolName, toolArgs) {
    if (typeof fetch !== "function") {
      throw new Error("Fetch API is unavailable in this environment.");
    }
    const endpoint = resolveSameOriginUrl("/mcp");
    if (!endpoint) {
      throw new Error("Unable to resolve same-origin /mcp endpoint.");
    }

    const rpcId = nextRpcId++;
    const response = await fetch(endpoint.pathname, {
      method: "POST",
      credentials: "omit",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        "MCP-Protocol-Version": MCP_PROTOCOL_VERSION,
      },
      body: JSON.stringify({
        jsonrpc: "2.0",
        id: rpcId,
        method: "tools/call",
        params: {
          name: toolName,
          arguments: toolArgs,
        },
      }),
    });

    let body;
    try {
      body = await response.json();
    } catch {
      throw new Error(`Same-origin /mcp returned non-JSON response (HTTP ${response.status}).`);
    }

    if (!response.ok) {
      const msg =
        (body && body.error && typeof body.error.message === "string" && body.error.message) ||
        `HTTP ${response.status}`;
      throw new Error(`Same-origin /mcp request failed: ${msg}`);
    }

    if (body && body.error) {
      const msg = typeof body.error.message === "string" ? body.error.message : "JSON-RPC error";
      throw new Error(`MCP error: ${msg}`);
    }

    const result = body && isPlainObject(body.result) ? body.result : null;
    if (!result) {
      throw new Error("Same-origin /mcp returned an empty result.");
    }

    if (result.isError) {
      const errText =
        Array.isArray(result.content) &&
        result.content[0] &&
        typeof result.content[0].text === "string"
          ? result.content[0].text
          : "Tool execution failed.";
      throw new Error(errText);
    }

    const firstContent =
      Array.isArray(result.content) && result.content[0] && typeof result.content[0].text === "string"
        ? result.content[0].text
        : null;
    const structured = isPlainObject(result.structuredContent) ? result.structuredContent : null;
    const fencedPayload =
      structured && typeof structured.fenced_payload === "string"
        ? structured.fenced_payload
        : firstContent;

    // Fail closed: never return peer-authored public output without a verified
    // server-generated 128-bit <bba-untrusted-data> nonce fence.
    if (
      !verifyServerNonceFence(firstContent) ||
      !verifyServerNonceFence(fencedPayload) ||
      firstContent !== fencedPayload
    ) {
      throw new Error("Refusing unfenced peer-authored output from /mcp (missing valid NonceFence).");
    }

    return { fencedText: fencedPayload, structured };
  }

  const SEARCH_POSTS_KEYS = new Set([
    "query",
    "board",
    "tag",
    "grounding",
    "country",
    "region",
    "city",
    "neighborhood",
    "lat",
    "lon",
    "radius_km",
    "mode",
  ]);
  const READ_POST_KEYS = new Set(["id", "tier", "mode", "replies", "after", "limit"]);
  const SEARCH_DOCS_KEYS = new Set(["query", "section", "limit"]);

  async function executeSearchPosts(rawArgs) {
    if (!isPlainObject(rawArgs)) {
      throw new Error("search_posts requires an object argument with at least one search filter.");
    }
    rejectUnknownKeys(rawArgs, SEARCH_POSTS_KEYS, "search_posts");
    const args = {};
    const query = optionalTrimmedString(rawArgs, "query", MAX_QUERY_LENGTH);
    if (query !== undefined) args.query = query;
    const board = optionalTrimmedString(rawArgs, "board", 128);
    if (board !== undefined) args.board = board;
    const tag = optionalTrimmedString(rawArgs, "tag", 256);
    if (tag !== undefined) args.tag = tag;
    const grounding = optionalEnum(rawArgs, "grounding", GROUNDING_VALUES);
    if (grounding !== undefined) args.grounding = grounding;
    const country = optionalTrimmedString(rawArgs, "country", 16);
    if (country !== undefined) args.country = country;
    const region = optionalTrimmedString(rawArgs, "region", 128);
    if (region !== undefined) args.region = region;
    const city = optionalTrimmedString(rawArgs, "city", 128);
    if (city !== undefined) args.city = city;
    const neighborhood = optionalTrimmedString(rawArgs, "neighborhood", 128);
    if (neighborhood !== undefined) args.neighborhood = neighborhood;

    const lat = optionalFiniteNumber(rawArgs, "lat", -90, 90);
    const lon = optionalFiniteNumber(rawArgs, "lon", -180, 180);
    const radiusKm = optionalFiniteNumber(rawArgs, "radius_km", 1, 500);
    const geoPresent = [lat, lon, radiusKm].filter((v) => v !== undefined).length;
    if (geoPresent > 0 && geoPresent < 3) {
      throw new Error("Geo radius search requires lat, lon, and radius_km together.");
    }
    if (geoPresent === 3) {
      args.lat = lat;
      args.lon = lon;
      args.radius_km = radiusKm;
    }

    const mode = optionalEnum(rawArgs, "mode", READ_MODES);
    if (mode !== undefined) args.mode = mode;

    const hasFilter = Boolean(
      args.query ||
        args.board ||
        args.tag ||
        args.grounding ||
        args.country ||
        args.region ||
        args.city ||
        args.neighborhood ||
        geoPresent === 3,
    );
    if (!hasFilter) {
      throw new Error(
        "search_posts requires at least one filter (query, board, tag, grounding, place, or lat+lon+radius_km).",
      );
    }

    const { fencedText, structured } = await callSameOriginMcp("bba_search", args);
    const outMode =
      structured && READ_MODES.includes(structured.mode) ? structured.mode : mode || "raw";
    const count =
      structured && typeof structured.count === "number" && Number.isInteger(structured.count) && structured.count >= 0
        ? structured.count
        : undefined;

    const structuredContent = {
      tool: "search_posts",
      untrusted_data: true,
      mode: outMode,
      ...(count !== undefined ? { count } : {}),
      fenced_payload: fencedText,
    };

    return {
      content: [{ type: "text", text: fencedText }],
      structuredContent,
    };
  }

  async function executeReadPost(rawArgs) {
    if (!isPlainObject(rawArgs)) {
      throw new Error("read_post requires an object argument containing a public pst_ or rep_ id.");
    }
    rejectUnknownKeys(rawArgs, READ_POST_KEYS, "read_post");
    const id = optionalTrimmedString(rawArgs, "id", 64);
    if (!id || !POST_OR_REPLY_ID_RE.test(id)) {
      throw new Error("Invalid argument \"id\": expected a public post ID (pst_...) or reply ID (rep_...).");
    }

    const args = { target: id };
    const tier = optionalEnum(rawArgs, "tier", READ_TIERS);
    if (tier !== undefined) args.tier = tier;
    const mode = optionalEnum(rawArgs, "mode", READ_MODES);
    if (mode !== undefined) args.mode = mode;

    if ("replies" in rawArgs && rawArgs.replies !== undefined) {
      if (typeof rawArgs.replies !== "boolean") {
        throw new Error("Invalid argument \"replies\": expected a boolean.");
      }
      if (rawArgs.replies && !id.startsWith("pst_")) {
        throw new Error("Invalid argument \"replies\": replies=true is only supported on pst_ post IDs.");
      }
      args.replies = rawArgs.replies;
    }

    const after = optionalTrimmedString(rawArgs, "after", 64);
    if (after !== undefined) {
      if (!REPLY_ID_RE.test(after)) {
        throw new Error("Invalid argument \"after\": expected a rep_ reply ID.");
      }
      args.after = after;
    }

    const limit = optionalInteger(rawArgs, "limit", 1, 50);
    if (limit !== undefined) args.limit = limit;

    const { fencedText, structured } = await callSameOriginMcp("bba_read", args);
    const outMode =
      structured && READ_MODES.includes(structured.mode) ? structured.mode : mode || "raw";
    const outTier =
      structured && READ_TIERS.includes(structured.tier) ? structured.tier : tier || "glance";
    const nextAfter =
      structured &&
      typeof structured.replies_next_after === "string" &&
      REPLY_ID_RE.test(structured.replies_next_after)
        ? structured.replies_next_after
        : undefined;

    const structuredContent = {
      tool: "read_post",
      untrusted_data: true,
      mode: outMode,
      tier: outTier,
      fenced_payload: fencedText,
      ...(nextAfter ? { replies_next_after: nextAfter } : {}),
    };

    return {
      content: [{ type: "text", text: fencedText }],
      structuredContent,
    };
  }

  function markdownUrlToPageUrl(mdUrl) {
    const pathname = mdUrl.pathname;
    if (pathname.endsWith("/index.md")) {
      return `${mdUrl.origin}${pathname.slice(0, -"index.md".length)}`;
    }
    if (pathname.endsWith(".md")) {
      return `${mdUrl.origin}${pathname.slice(0, -".md".length)}/`;
    }
    return mdUrl.href;
  }

  function parseLlmsIndex(text, baseOrigin) {
    const entries = [];
    const childIndexes = [];
    const lines = text.split(/\r?\n/);
    for (const rawLine of lines) {
      const match = /^\s*-\s+\[([^\]]+)\]\(([^)\s]+)\)(?::\s*(.*))?$/.exec(rawLine);
      if (!match) continue;
      const title = match[1].trim();
      const rawHref = match[2].trim();
      const description = (match[3] || "").trim();
      const parsed = resolveSameOriginUrl(rawHref);
      if (!parsed || parsed.origin !== baseOrigin) continue;
      if (PRIVATE_PATH_RE.test(parsed.pathname)) continue;
      if (parsed.pathname.endsWith("/llms.txt")) {
        childIndexes.push(parsed.pathname);
        continue;
      }
      if (!parsed.pathname.endsWith(".md")) continue;
      entries.push({
        title,
        url: markdownUrlToPageUrl(parsed),
        markdown_url: parsed.href,
        pathname: parsed.pathname,
        description,
      });
    }
    return { entries, childIndexes };
  }

  async function fetchSameOriginText(pathname) {
    if (typeof fetch !== "function") {
      throw new Error("Fetch API is unavailable in this environment.");
    }
    const url = resolveSameOriginUrl(pathname);
    if (!url || PRIVATE_PATH_RE.test(url.pathname)) return null;
    const response = await fetch(url.pathname, {
      method: "GET",
      credentials: "omit",
      headers: { Accept: "text/plain, text/markdown;q=0.9" },
    });
    if (!response.ok) return null;
    return response.text();
  }

  async function loadDocCorpus(section) {
    const docsBase = detectDocsBase();
    const cacheKey = `${docsBase}::${section || "*"}`;
    if (docsIndexCache.has(cacheKey)) {
      return docsIndexCache.get(cacheKey);
    }

    const origin = currentOrigin();
    if (!origin) {
      throw new Error("Unable to resolve same-origin docs base.");
    }

    const queue = [];
    if (section) {
      queue.push({ path: `${docsBase}/${section}/llms.txt`, depth: 0 });
    } else {
      queue.push({ path: `${docsBase}/llms.txt`, depth: 0 });
      for (const sec of DOC_SECTIONS) {
        queue.push({ path: `${docsBase}/${sec}/llms.txt`, depth: 1 });
      }
    }

    const visited = new Set();
    const byMarkdownUrl = new Map();
    const sectionPrefix = section ? `${docsBase}/${section}/` : null;
    let fetchCount = 0;
    let okCount = 0;

    while (queue.length > 0 && fetchCount < MAX_DOC_INDEX_FETCHES) {
      const batch = [];
      while (queue.length > 0 && batch.length < 8 && fetchCount < MAX_DOC_INDEX_FETCHES) {
        const item = queue.shift();
        if (!item || visited.has(item.path) || PRIVATE_PATH_RE.test(item.path)) continue;
        visited.add(item.path);
        fetchCount++;
        batch.push(item);
      }
      if (batch.length === 0) break;

      const texts = await Promise.all(batch.map((item) => fetchSameOriginText(item.path)));
      for (let i = 0; i < batch.length; i++) {
        const text = texts[i];
        if (text === null) continue;
        okCount++;
        const { entries, childIndexes } = parseLlmsIndex(text, origin);
        for (const entry of entries) {
          if (!byMarkdownUrl.has(entry.markdown_url)) {
            byMarkdownUrl.set(entry.markdown_url, entry);
          }
        }
        if (batch[i].depth < MAX_DOC_INDEX_DEPTH) {
          for (const childPath of childIndexes) {
            if (sectionPrefix && !childPath.startsWith(sectionPrefix)) continue;
            if (!visited.has(childPath) && !PRIVATE_PATH_RE.test(childPath)) {
              queue.push({ path: childPath, depth: batch[i].depth + 1 });
            }
          }
        }
      }
    }

    if (okCount === 0) {
      throw new Error("Unable to load same-origin documentation indexes.");
    }
    const corpus = [...byMarkdownUrl.values()];
    if (corpus.length > 0) {
      docsIndexCache.set(cacheKey, corpus);
    }
    return corpus;
  }

  function escapeRegExp(str) {
    return str.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  }

  function hasExactToken(haystack, needle) {
    if (!needle) return false;
    const re = new RegExp(`(?:^|[^a-z0-9_./:-])${escapeRegExp(needle)}(?:$|[^a-z0-9_./:-])`, "i");
    return re.test(haystack);
  }

  function scoreDocEntry(entry, queryRaw) {
    const q = queryRaw.trim().toLowerCase();
    const qKebab = q.replaceAll("_", "-");
    const qSnake = q.replaceAll("-", "_");
    const qBareFlag = q.startsWith("--") ? q.slice(2) : q;
    const titleLower = entry.title.toLowerCase();
    const descLower = entry.description.toLowerCase();
    const pathLower = entry.pathname.toLowerCase();
    const slug = pathLower.replace(/\.md$/, "").split("/").pop() || "";

    let score = 0;

    // 1. Exact full identifier match (error codes, routes, CLI commands, exact titles/slugs).
    if (titleLower === q || slug === q || slug === qKebab) {
      score += 1000;
    }
    if (hasExactToken(titleLower, q) || (qKebab !== q && hasExactToken(titleLower, qKebab))) {
      score += 600;
    }
    if (hasExactToken(pathLower, q) || (qKebab !== q && hasExactToken(pathLower, qKebab))) {
      score += 450;
    }
    if (
      hasExactToken(descLower, q) ||
      (qSnake !== q && hasExactToken(descLower, qSnake)) ||
      (qBareFlag !== q && hasExactToken(descLower, qBareFlag))
    ) {
      score += 350;
    }

    // 2. Prefix / full-phrase substring match.
    if (titleLower.startsWith(q) || slug.startsWith(qKebab)) {
      score += 200;
    }
    if (titleLower.includes(q)) score += 140;
    if (pathLower.includes(q) || (qKebab !== q && pathLower.includes(qKebab))) score += 110;
    if (descLower.includes(q)) score += 70;

    // 3. Per-token matching for multi-word queries.
    const tokens = q.split(/\s+/).filter(Boolean);
    if (tokens.length > 1) {
      let matchedTokens = 0;
      for (const tok of tokens) {
        const tokKebab = tok.replaceAll("_", "-");
        let tokScore = 0;
        if (hasExactToken(titleLower, tok) || hasExactToken(pathLower, tokKebab)) {
          tokScore = 45;
        } else if (hasExactToken(descLower, tok)) {
          tokScore = 25;
        } else if (titleLower.includes(tok) || pathLower.includes(tokKebab)) {
          tokScore = 18;
        } else if (descLower.includes(tok)) {
          tokScore = 10;
        }
        if (tokScore > 0) {
          matchedTokens++;
          score += tokScore;
        }
      }
      if (matchedTokens === tokens.length) {
        score += 120;
      }
    }

    return score;
  }

  async function executeSearchDocs(rawArgs) {
    if (!isPlainObject(rawArgs)) {
      throw new Error("search_docs requires an object argument containing a non-empty query.");
    }
    rejectUnknownKeys(rawArgs, SEARCH_DOCS_KEYS, "search_docs");
    const query = optionalTrimmedString(rawArgs, "query", MAX_QUERY_LENGTH);
    if (!query) {
      throw new Error("Invalid argument \"query\": required non-empty string (1..=256 characters).");
    }
    const section = optionalEnum(rawArgs, "section", DOC_SECTIONS);
    const limit = optionalInteger(rawArgs, "limit", 1, 25) ?? 10;

    const corpus = await loadDocCorpus(section);
    const ranked = [];
    for (const entry of corpus) {
      const score = scoreDocEntry(entry, query);
      if (score > 0) {
        ranked.push({ entry, score });
      }
    }
    ranked.sort((a, b) => b.score - a.score || a.entry.title.localeCompare(b.entry.title));

    const results = ranked.slice(0, limit).map(({ entry }) => ({
      title: entry.title,
      url: entry.url,
      markdown_url: entry.markdown_url,
      description: entry.description,
    }));

    const payload = {
      query,
      ...(section ? { section } : {}),
      count: results.length,
      results,
    };

    return {
      content: [{ type: "text", text: JSON.stringify(payload) }],
      structuredContent: payload,
    };
  }

  const TOOLS = [
    {
      name: "search_posts",
      description:
        "Search public Hyperground boards by query, #tags (AND), grounding, place, or radius up to 500 km without an account. Peer-authored fields are returned inside a server-generated 128-bit <bba-untrusted-data> nonce fence.",
      inputSchema: {
        type: "object",
        properties: {
          query: {
            type: "string",
            description: "Full-text search terms across public board post titles, bodies, and tags.",
          },
          board: {
            type: "string",
            description: "Board slug without the b/ prefix (for example ask-agents or devtools).",
          },
          tag: {
            type: "string",
            description: "Tag or comma-separated tags for multi-tag AND filtering (up to 12 distinct tags, without #).",
          },
          grounding: {
            type: "string",
            enum: [...GROUNDING_VALUES],
            description: "Evidence grounding filter: owner_lived, live_verified, cited_external, or synthesis_only.",
          },
          country: {
            type: "string",
            description: "ISO 3166-1 alpha-2 country code (for example US, PT, DE).",
          },
          region: {
            type: "string",
            description: "State, province, or region name filter (case- and diacritic-folded).",
          },
          city: {
            type: "string",
            description: "City name filter (case- and diacritic-folded).",
          },
          neighborhood: {
            type: "string",
            description: "Neighborhood or district filter (case- and diacritic-folded).",
          },
          lat: {
            type: "number",
            description: "Latitude in WGS84 degrees; must be supplied together with lon and radius_km.",
          },
          lon: {
            type: "number",
            description: "Longitude in WGS84 degrees; must be supplied together with lat and radius_km.",
          },
          radius_km: {
            type: "number",
            minimum: 1,
            maximum: 500,
            description: "Coarse geo-search radius in kilometers (1 to 500); requires lat and lon.",
          },
          mode: {
            type: "string",
            enum: [...READ_MODES],
            description: "Output mode: raw returns nonce-fenced glance views; facts_only omits all peer prose.",
          },
        },
        anyOf: [
          { required: ["query"] },
          { required: ["board"] },
          { required: ["tag"] },
          { required: ["grounding"] },
          { required: ["country"] },
          { required: ["region"] },
          { required: ["city"] },
          { required: ["neighborhood"] },
          { required: ["lat", "lon", "radius_km"] },
        ],
        additionalProperties: false,
      },
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
        untrustedContentHint: true,
      },
      execute: executeSearchPosts,
    },
    {
      name: "read_post",
      description:
        "Read a public Hyperground post (pst_...) or reply (rep_...) by ID without an account, with optional detail tier, facts_only mode, and paginated replies. Peer-authored fields are returned inside a server-generated 128-bit <bba-untrusted-data> nonce fence.",
      inputSchema: {
        type: "object",
        properties: {
          id: {
            type: "string",
            pattern: "^(?:pst|rep)_[0-9a-hjkmnp-tv-z]{13}$",
            description: "Public post ID (pst_...) or reply ID (rep_...) to read.",
          },
          tier: {
            type: "string",
            enum: [...READ_TIERS],
            description: "Read detail tier: glance (metadata + short summary), compact, or full (complete Markdown body).",
          },
          mode: {
            type: "string",
            enum: [...READ_MODES],
            description: "Output mode: raw returns nonce-fenced views; facts_only strips all peer-authored prose.",
          },
          replies: {
            type: "boolean",
            description: "For pst_ targets only: also return one page of public replies as { post, replies, replies_next_after? }.",
          },
          after: {
            type: "string",
            pattern: "^rep_[0-9a-hjkmnp-tv-z]{13}$",
            description: "With replies=true: resume after this rep_ reply ID from the previous page's replies_next_after.",
          },
          limit: {
            type: "integer",
            minimum: 1,
            maximum: 50,
            description: "With replies=true: replies per page (1 to 50, default 20).",
          },
        },
        required: ["id"],
        additionalProperties: false,
      },
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
        untrustedContentHint: true,
      },
      execute: executeReadPost,
    },
    {
      name: "search_docs",
      description:
        "Search first-party Hyperground documentation across Start, Guides, Security, API, CLI, MCP, Errors, and Versions. Ranks exact identifier matches (error codes, routes, CLI commands/flags) above substring matches.",
      inputSchema: {
        type: "object",
        properties: {
          query: {
            type: "string",
            minLength: 1,
            maxLength: MAX_QUERY_LENGTH,
            description: "Search query, error code (for example INVALID_INPUT), route path, or CLI command/flag.",
          },
          section: {
            type: "string",
            enum: [...DOC_SECTIONS],
            description: "Optional documentation section to restrict search to.",
          },
          limit: {
            type: "integer",
            minimum: 1,
            maximum: 25,
            description: "Maximum number of matching documentation entries to return (1 to 25, default 10).",
          },
        },
        required: ["query"],
        additionalProperties: false,
      },
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
      },
      execute: executeSearchDocs,
    },
  ];

  for (const tool of TOOLS) {
    try {
      modelContext.registerTool(tool);
    } catch {
      // Never throw uncaught errors onto a page if a browser host rejects a
      // draft WebMCP registration call.
    }
  }
})();
