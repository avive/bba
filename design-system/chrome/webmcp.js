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
// - Strictly same-origin fetches only (`credentials: "omit"`), with bounded
//   deadlines and caller AbortSignal cancellation across fetch + body reads.
// - `search_posts` and `read_post` delegate to same-origin `POST /mcp` and fail
//   closed unless the server response carries a valid matching 128-bit
//   `<bba-untrusted-data nonce="..." source="bba-mcp-output">` fence.
// - `search_docs` reads only same-origin public `llms.txt` indexes and
//   `/docs/cli.json` flag metadata, never caches partial failed loads, and
//   never exposes `/private/*` paths.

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
  const MCP_FETCH_TIMEOUT_MS = 10_000;
  const DOCS_FETCH_TIMEOUT_MS = 5_000;
  const DOCS_TOTAL_TIMEOUT_MS = 12_000;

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

  // Track registration per tool (`"pending" | "registered"`) so synchronous or
  // asynchronous Promise rejections clear only the failing tool and allow retries
  // without duplicating already-registered tools.
  const TOOL_STATES_MARKER = Symbol.for("hyperground.webmcp.toolStates");
  const toolStates = getToolStatesMap(modelContext);

  let nextRpcId = 1;
  // Cache individual successfully-fetched index files (`path -> text`) and
  // complete (zero-failure) assembled corpora (`cacheKey -> corpus`). Partial
  // loads where any index failed (e.g. HTTP 503 or timeout) are NEVER cached as
  // a complete corpus so the next search retries missing indexes cleanly.
  const fileTextCache = new Map();
  const completeCorpusCache = new Map();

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

  function getToolStatesMap(mc) {
    try {
      if (mc[TOOL_STATES_MARKER] instanceof Map) {
        return mc[TOOL_STATES_MARKER];
      }
      const map = new Map();
      mc[TOOL_STATES_MARKER] = map;
      return map;
    } catch {
      return new Map();
    }
  }

  function currentOrigin() {
    if (
      typeof location === "object" &&
      location &&
      typeof location.origin === "string" &&
      location.origin !== "null"
    ) {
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

  function extractCallerSignal(clientOrOptions) {
    if (!clientOrOptions || typeof clientOrOptions !== "object") return undefined;
    const sig = clientOrOptions.signal;
    if (sig && typeof sig === "object" && typeof sig.aborted === "boolean") {
      return sig;
    }
    return undefined;
  }

  function makeAbortError(reason, fallbackMessage) {
    if (reason instanceof Error) return reason;
    const msg = typeof reason === "string" && reason ? reason : fallbackMessage;
    const err = new Error(msg);
    err.name = "AbortError";
    return err;
  }

  function createCallAbortScope(parentSignal, timeoutMs, timeoutMessage) {
    const hasController = typeof AbortController === "function";
    const controller = hasController ? new AbortController() : null;
    let aborted = false;
    let abortReason = null;
    const localListeners = new Set();

    const triggerAbort = (reason) => {
      if (aborted) return;
      aborted = true;
      abortReason = reason;
      if (controller && !controller.signal.aborted) {
        try {
          controller.abort(reason);
        } catch {
          controller.abort();
        }
      }
      for (const fn of localListeners) {
        try {
          fn(reason);
        } catch {
          // Ignore listener exceptions during abort propagation.
        }
      }
      localListeners.clear();
    };

    const onParentAbort = () => {
      triggerAbort(
        makeAbortError(parentSignal && parentSignal.reason, "Tool execution cancelled by caller."),
      );
    };

    if (parentSignal) {
      if (parentSignal.aborted) {
        onParentAbort();
      } else if (typeof parentSignal.addEventListener === "function") {
        parentSignal.addEventListener("abort", onParentAbort, { once: true });
      }
    }

    let timerId = null;
    if (!aborted && typeof setTimeout === "function" && timeoutMs > 0) {
      timerId = setTimeout(() => {
        const err = new Error(timeoutMessage || "Request timed out.");
        err.name = "TimeoutError";
        triggerAbort(err);
      }, timeoutMs);
    }

    const signal = controller ? controller.signal : {
      get aborted() {
        return aborted;
      },
      get reason() {
        return abortReason;
      },
      addEventListener(_type, fn) {
        if (aborted) fn();
        else localListeners.add(fn);
      },
      removeEventListener(_type, fn) {
        localListeners.delete(fn);
      },
    };

    function dispose() {
      if (timerId !== null && typeof clearTimeout === "function") {
        clearTimeout(timerId);
        timerId = null;
      }
      if (parentSignal && typeof parentSignal.removeEventListener === "function") {
        parentSignal.removeEventListener("abort", onParentAbort);
      }
      localListeners.clear();
    }

    return {
      signal,
      isAborted: () => aborted || Boolean(controller && controller.signal.aborted),
      reason: () => abortReason || (controller && controller.signal.reason) || makeAbortError(null, "Request aborted."),
      dispose,
    };
  }

  function raceWithAbort(promise, scope) {
    if (scope.isAborted()) {
      return Promise.reject(scope.reason());
    }
    return new Promise((resolve, reject) => {
      let settled = false;
      const onAbort = () => {
        if (settled) return;
        settled = true;
        reject(scope.reason());
      };
      if (scope.signal && typeof scope.signal.addEventListener === "function") {
        scope.signal.addEventListener("abort", onAbort, { once: true });
      }
      Promise.resolve(promise).then(
        (value) => {
          if (settled) return;
          settled = true;
          if (scope.signal && typeof scope.signal.removeEventListener === "function") {
            scope.signal.removeEventListener("abort", onAbort);
          }
          resolve(value);
        },
        (err) => {
          if (settled) return;
          settled = true;
          if (scope.signal && typeof scope.signal.removeEventListener === "function") {
            scope.signal.removeEventListener("abort", onAbort);
          }
          reject(err);
        },
      );
    });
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

  async function callSameOriginMcp(toolName, toolArgs, callerSignal) {
    if (typeof fetch !== "function") {
      throw new Error("Fetch API is unavailable in this environment.");
    }
    const endpoint = resolveSameOriginUrl("/mcp");
    if (!endpoint) {
      throw new Error("Unable to resolve same-origin /mcp endpoint.");
    }

    const scope = createCallAbortScope(
      callerSignal,
      MCP_FETCH_TIMEOUT_MS,
      "Same-origin /mcp request timed out.",
    );
    try {
      if (scope.isAborted()) {
        throw scope.reason();
      }
      const rpcId = nextRpcId++;
      const response = await raceWithAbort(
        fetch(endpoint.pathname, {
          method: "POST",
          credentials: "omit",
          signal: scope.signal,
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
        }),
        scope,
      );

      let body;
      try {
        body = await raceWithAbort(response.json(), scope);
      } catch (err) {
        if (scope.isAborted()) throw scope.reason();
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
    } finally {
      scope.dispose();
    }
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

  async function executeSearchPosts(rawArgs, clientOrOptions) {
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

    const callerSignal = extractCallerSignal(clientOrOptions);
    const { fencedText, structured } = await callSameOriginMcp("bba_search", args, callerSignal);
    const outMode =
      structured && READ_MODES.includes(structured.mode) ? structured.mode : mode || "raw";
    const count =
      structured &&
      typeof structured.count === "number" &&
      Number.isInteger(structured.count) &&
      structured.count >= 0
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

  async function executeReadPost(rawArgs, clientOrOptions) {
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

    const callerSignal = extractCallerSignal(clientOrOptions);
    const { fencedText, structured } = await callSameOriginMcp("bba_read", args, callerSignal);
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
        flags: [],
      });
    }
    return { entries, childIndexes };
  }

  function mergeCliMetadata(rawJson, docsBase, origin, byMarkdownUrl) {
    let parsed;
    try {
      parsed = JSON.parse(rawJson);
    } catch {
      return false;
    }
    if (!isPlainObject(parsed)) return false;
    if (!Array.isArray(parsed.commands)) return false;
    if ("global_flags" in parsed && parsed.global_flags !== undefined && !Array.isArray(parsed.global_flags)) {
      return false;
    }

    const extractFlagNames = (flagList) => {
      if (!Array.isArray(flagList) || flagList.length === 0) return [];
      const names = [];
      const seen = new Set();
      for (const fl of flagList) {
        if (!isPlainObject(fl) || typeof fl.name !== "string") continue;
        const name = fl.name.trim().toLowerCase();
        if (name && !seen.has(name)) {
          seen.add(name);
          names.push(name);
        }
      }
      return names;
    };

    if (parsed.global_flags !== undefined && !Array.isArray(parsed.global_flags)) {
      return false;
    }

    const usableCommands = [];
    for (const cmd of parsed.commands) {
      if (!isPlainObject(cmd) || !Array.isArray(cmd.path) || cmd.path.length === 0) continue;
      const segs = cmd.path.filter((s) => typeof s === "string" && /^[a-z0-9-]+$/i.test(s));
      if (segs.length !== cmd.path.length) continue;
      const resolved = resolveSameOriginUrl(`${docsBase}/cli/${segs.join("/")}.md`);
      if (!resolved || resolved.origin !== origin || PRIVATE_PATH_RE.test(resolved.pathname)) {
        continue;
      }
      if (cmd.flags !== undefined && !Array.isArray(cmd.flags)) {
        return false;
      }
      const hasRawFlags = Array.isArray(cmd.flags) && cmd.flags.length > 0;
      const flagNames = extractFlagNames(cmd.flags);
      if (hasRawFlags && flagNames.length === 0) {
        return false;
      }
      usableCommands.push({ cmd, segs, resolved, flagNames });
    }

    const cliOverviewResolved = resolveSameOriginUrl(`${docsBase}/cli.md`);
    const canAttachGlobalFlags = Boolean(
      cliOverviewResolved &&
        cliOverviewResolved.origin === origin &&
        !PRIVATE_PATH_RE.test(cliOverviewResolved.pathname),
    );
    const usableGlobalFlags = canAttachGlobalFlags ? extractFlagNames(parsed.global_flags) : [];
    const hasRawGlobalFlags = Array.isArray(parsed.global_flags) && parsed.global_flags.length > 0;

    // Reject payloads before mutating `byMarkdownUrl` if a non-empty commands or
    // global_flags list has zero usable entries, or if neither section yields anything.
    if (parsed.commands.length > 0 && usableCommands.length === 0) {
      return false;
    }
    if (hasRawGlobalFlags && usableGlobalFlags.length === 0) {
      return false;
    }
    if (usableCommands.length === 0 && usableGlobalFlags.length === 0) {
      return false;
    }

    const addFlagsForResolved = (resolved, fallbackTitle, fallbackSummary, flagNames) => {
      if (flagNames.length === 0) return;
      let entry = byMarkdownUrl.get(resolved.href);
      if (!entry) {
        entry = {
          title: fallbackTitle,
          url: markdownUrlToPageUrl(resolved),
          markdown_url: resolved.href,
          pathname: resolved.pathname,
          description: typeof fallbackSummary === "string" ? fallbackSummary.trim() : "",
          flags: [],
        };
        byMarkdownUrl.set(resolved.href, entry);
      }
      const seen = new Set(entry.flags);
      for (const name of flagNames) {
        if (!seen.has(name)) {
          seen.add(name);
          entry.flags.push(name);
        }
      }
    };

    if (usableGlobalFlags.length > 0) {
      addFlagsForResolved(cliOverviewResolved, "hgy CLI overview", "", usableGlobalFlags);
    }

    for (const { cmd, segs, resolved, flagNames } of usableCommands) {
      addFlagsForResolved(
        resolved,
        `hgy ${segs.join(" ")}`,
        cmd.summary || "",
        flagNames,
      );
    }
    return true;
  }

  async function fetchSameOriginText(pathname, parentScope, acceptHeader, cacheOnSuccess = true) {
    if (typeof fetch !== "function") {
      throw new Error("Fetch API is unavailable in this environment.");
    }
    if (parentScope.isAborted()) {
      return { ok: false, aborted: true, status: 0, text: null };
    }
    const url = resolveSameOriginUrl(pathname);
    if (!url || PRIVATE_PATH_RE.test(url.pathname)) {
      return { ok: false, aborted: false, status: 400, text: null };
    }
    if (fileTextCache.has(url.pathname)) {
      return { ok: true, aborted: false, status: 200, text: fileTextCache.get(url.pathname) };
    }

    const scope = createCallAbortScope(
      parentScope.signal,
      DOCS_FETCH_TIMEOUT_MS,
      `Timed out fetching ${url.pathname}.`,
    );
    try {
      const response = await raceWithAbort(
        fetch(url.pathname, {
          method: "GET",
          credentials: "omit",
          signal: scope.signal,
          headers: { Accept: acceptHeader || "text/plain, text/markdown;q=0.9" },
        }),
        scope,
      );
      if (!response.ok) {
        return { ok: false, aborted: false, status: response.status, text: null };
      }
      const text = await raceWithAbort(response.text(), scope);
      if (typeof text === "string") {
        if (cacheOnSuccess) {
          fileTextCache.set(url.pathname, text);
        }
        return { ok: true, aborted: false, status: response.status, text };
      }
      return { ok: false, aborted: false, status: response.status, text: null };
    } catch {
      return {
        ok: false,
        aborted: parentScope.isAborted() || scope.isAborted(),
        status: 0,
        text: null,
      };
    } finally {
      scope.dispose();
    }
  }

  async function loadDocCorpus(section, callerSignal) {
    if (callerSignal && callerSignal.aborted) {
      throw makeAbortError(callerSignal.reason, "Tool execution cancelled by caller.");
    }
    const docsBase = detectDocsBase();
    const cacheKey = `${docsBase}::${section || "*"}`;
    if (completeCorpusCache.has(cacheKey)) {
      return completeCorpusCache.get(cacheKey);
    }

    const origin = currentOrigin();
    if (!origin) {
      throw new Error("Unable to resolve same-origin docs base.");
    }

    const totalScope = createCallAbortScope(
      callerSignal,
      DOCS_TOTAL_TIMEOUT_MS,
      "Documentation search timed out.",
    );
    try {
      if (totalScope.isAborted()) {
        throw totalScope.reason();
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
      let hadFailure = false;

      while (queue.length > 0 && fetchCount < MAX_DOC_INDEX_FETCHES) {
        if (totalScope.isAborted()) {
          throw totalScope.reason();
        }
        const batch = [];
        while (queue.length > 0 && batch.length < 8 && fetchCount < MAX_DOC_INDEX_FETCHES) {
          const item = queue.shift();
          if (!item || visited.has(item.path) || PRIVATE_PATH_RE.test(item.path)) continue;
          visited.add(item.path);
          fetchCount++;
          batch.push(item);
        }
        if (batch.length === 0) break;

        const results = await Promise.all(
          batch.map((item) => fetchSameOriginText(item.path, totalScope, "text/plain, text/markdown;q=0.9")),
        );
        if (totalScope.isAborted()) {
          throw totalScope.reason();
        }

        for (let i = 0; i < batch.length; i++) {
          const res = results[i];
          if (!res.ok || res.text === null) {
            if (res.status !== 404) {
              hadFailure = true;
            }
            continue;
          }
          okCount++;
          const { entries, childIndexes } = parseLlmsIndex(res.text, origin);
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

      // Enrich CLI entries with exact flag names from same-origin `/docs/cli.json`
      // so flag searches like `--replay-dlq` or `--payment-proof` rank flag owners first.
      // Only cache `cli.json` text AFTER JSON parse and schema shape succeed so a malformed
      // HTTP-200 payload is never stuck in `fileTextCache`.
      if (!section || section === "cli") {
        if (totalScope.isAborted()) {
          throw totalScope.reason();
        }
        const cliPath = `${docsBase}/cli.json`;
        const cliRes = await fetchSameOriginText(
          cliPath,
          totalScope,
          "application/json",
          false,
        );
        if (totalScope.isAborted()) {
          throw totalScope.reason();
        }
        if (cliRes.ok && cliRes.text !== null) {
          if (mergeCliMetadata(cliRes.text, docsBase, origin, byMarkdownUrl)) {
            fileTextCache.set(cliPath, cliRes.text);
            okCount++;
          } else {
            fileTextCache.delete(cliPath);
            hadFailure = true;
          }
        } else if (cliRes.status !== 404) {
          // Treat transient 5xx / timeout / network errors on cli.json as incomplete so
          // subsequent searches retry fetching CLI flag metadata.
          hadFailure = true;
        }
      }

      if (okCount === 0) {
        throw new Error("Unable to load same-origin documentation indexes.");
      }

      const corpus = [...byMarkdownUrl.values()];
      if (!hadFailure && corpus.length > 0) {
        completeCorpusCache.set(cacheKey, corpus);
      }
      return corpus;
    } finally {
      totalScope.dispose();
    }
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
    const qDashFlag = q.startsWith("-") ? q : `--${qKebab}`;
    const titleLower = entry.title.toLowerCase();
    const descLower = entry.description.toLowerCase();
    const pathLower = entry.pathname.toLowerCase();
    const slug = pathLower.replace(/\.md$/, "").split("/").pop() || "";
    const flags = Array.isArray(entry.flags) ? entry.flags : [];

    let score = 0;

    // 0. Exact CLI flag owner match (from `/docs/cli.json`) ranks strictly first
    //    for explicit flag queries (`--...`) and strongly boosts multi-word bare flags.
    if (flags.length > 0) {
      let exactFlag = false;
      let partialFlag = false;
      const isExplicitFlagQuery = q.startsWith("-");
      const isCompoundBareFlag = !isExplicitFlagQuery && (q.includes("-") || q.includes("_"));
      for (const fl of flags) {
        const flBare = fl.startsWith("--") ? fl.slice(2) : fl;
        if (fl === q || fl === qDashFlag || flBare === q || flBare === qBareFlag) {
          exactFlag = true;
          break;
        }
        if (fl.includes(q) || (qBareFlag.length >= 3 && flBare.includes(qBareFlag))) {
          partialFlag = true;
        }
      }
      if (exactFlag) {
        score += isExplicitFlagQuery ? 1100 : isCompoundBareFlag ? 650 : 200;
      } else if (partialFlag) {
        score += isExplicitFlagQuery ? 260 : 120;
      }
    }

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
        const tokBare = tok.startsWith("--") ? tok.slice(2) : tok;
        const tokDash = tok.startsWith("-") ? tok : `--${tokKebab}`;
        let tokScore = 0;
        if (flags.some((fl) => fl === tok || fl === tokDash || (fl.startsWith("--") && fl.slice(2) === tokBare))) {
          tokScore = 65;
        } else if (hasExactToken(titleLower, tok) || hasExactToken(pathLower, tokKebab)) {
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

  async function executeSearchDocs(rawArgs, clientOrOptions) {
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
    const callerSignal = extractCallerSignal(clientOrOptions);
    if (callerSignal && callerSignal.aborted) {
      throw makeAbortError(callerSignal.reason, "Tool execution cancelled by caller.");
    }

    const corpus = await loadDocCorpus(section, callerSignal);
    if (callerSignal && callerSignal.aborted) {
      throw makeAbortError(callerSignal.reason, "Tool execution cancelled by caller.");
    }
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
            description: "For pst_ targets only: also return one page of public replies as fenced { post, replies: { items, next_cursor?, has_more } } (with structuredContent.replies_next_after mirroring replies.next_cursor).",
          },
          after: {
            type: "string",
            pattern: "^rep_[0-9a-hjkmnp-tv-z]{13}$",
            description: "With replies=true: resume after this rep_ reply ID from the previous page's replies.next_cursor (or structuredContent.replies_next_after).",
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
    const existing = toolStates.get(tool.name);
    if (existing === "pending" || existing === "registered") {
      continue;
    }
    toolStates.set(tool.name, "pending");
    try {
      const registration = modelContext.registerTool(tool);
      if (registration && typeof registration.then === "function") {
        registration.then(
          () => {
            toolStates.set(tool.name, "registered");
          },
          () => {
            toolStates.delete(tool.name);
          },
        );
      } else {
        toolStates.set(tool.name, "registered");
      }
    } catch {
      toolStates.delete(tool.name);
    }
  }
})();
