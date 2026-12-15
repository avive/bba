// LOCAL DEV/PREVIEW DOCS INDEX ORIGIN REWRITE.
//
// Locally, `vite dev` (127.0.0.1:5175) and `vite preview` (127.0.0.1:4174)
// proxy `/docs` to the standing local deploy (`http://127.0.0.1:18480`), whose
// static `llms.txt` indexes carry absolute `http://127.0.0.1:18480/docs/...`
// URLs. Because `/chrome/webmcp.js` strictly rejects any cross-origin link in
// `search_docs`, rewrite ONLY the exact `LOCAL_API_UPSTREAM` origin to the
// preview request's loopback origin on proxied `/docs/**/llms.txt` and
// `/docs/cli.json` responses. Off-origin URLs are never rewritten.

import type { IncomingMessage, ServerResponse } from "node:http";

const PRIVATE_PATH_RE = /(?:^|\/)private(?:\/|$)/i;
const REWRITABLE_LOCAL_DOCS_PATH_RE = /^\/docs(?:\/[a-z0-9._-]+)*\/llms\.txt$|^\/docs\/cli\.json$/i;
const LOOPBACK_HOST_RE = /^(127\.0\.0\.1|localhost|\[::1\]|[a-z0-9-]+\.localhost)(?::(\d{1,5}))?$/i;

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function stripTrailingSlash(origin: string): string {
  return origin.trim().replace(/\/+$/, "");
}

export function isRewritableLocalDocsPath(pathname: string): boolean {
  if (!pathname || pathname.includes("..") || PRIVATE_PATH_RE.test(pathname)) {
    return false;
  }
  return REWRITABLE_LOCAL_DOCS_PATH_RE.test(pathname);
}

export function localOriginFromHostHeader(hostHeader: string | undefined): string | null {
  if (typeof hostHeader !== "string") return null;
  const trimmed = hostHeader.trim();
  const match = LOOPBACK_HOST_RE.exec(trimmed);
  if (!match) return null;
  if (match[2] !== undefined) {
    const port = Number(match[2]);
    if (!Number.isInteger(port) || port < 1 || port > 65535) return null;
    return `http://${match[1]!.toLowerCase()}:${port}`;
  }
  return `http://${match[1]!.toLowerCase()}`;
}

export function rewriteLocalDocsOrigin(
  body: string,
  upstreamOrigin: string,
  targetOrigin: string,
): string {
  const upstream = stripTrailingSlash(upstreamOrigin);
  const target = stripTrailingSlash(targetOrigin);
  if (!upstream || !target || upstream === target) return body;
  const re = new RegExp(`${escapeRegExp(upstream)}(?=[/?#"'\\)\\s,]|$)`, "g");
  return body.replace(re, target);
}

export function createLocalDocsIndexMiddleware(
  upstreamOrigin: string,
  fetchImpl: typeof fetch = fetch,
): (req: IncomingMessage, res: ServerResponse, next: () => void) => void {
  const normalizedUpstream = stripTrailingSlash(upstreamOrigin);

  return (req, res, next) => {
    const method = (req.method ?? "GET").toUpperCase();
    if (method !== "GET" && method !== "HEAD") {
      next();
      return;
    }

    const rawUrl = req.url ?? "/";
    const qIdx = rawUrl.indexOf("?");
    const pathname = qIdx === -1 ? rawUrl : rawUrl.slice(0, qIdx);
    const search = qIdx === -1 ? "" : rawUrl.slice(qIdx);
    if (!isRewritableLocalDocsPath(pathname)) {
      next();
      return;
    }

    const targetOrigin = localOriginFromHostHeader(req.headers.host);
    if (!targetOrigin || targetOrigin === normalizedUpstream) {
      next();
      return;
    }

    const upstreamUrl = `${normalizedUpstream}${pathname}${search}`;
    const accept = typeof req.headers.accept === "string" ? req.headers.accept : "*/*";

    void fetchImpl(upstreamUrl, {
      method,
      redirect: "manual",
      headers: {
        accept,
        "accept-encoding": "identity",
      },
    })
      .then(async (upstreamResp) => {
        const contentType = upstreamResp.headers.get("content-type");
        const cacheControl = upstreamResp.headers.get("cache-control");
        const vary = upstreamResp.headers.get("vary");
        const nosniff = upstreamResp.headers.get("x-content-type-options");

        res.statusCode = upstreamResp.status;
        if (contentType) res.setHeader("content-type", contentType);
        if (cacheControl) res.setHeader("cache-control", cacheControl);
        if (vary) res.setHeader("vary", vary);
        if (nosniff) res.setHeader("x-content-type-options", nosniff);

        if (method === "HEAD") {
          res.end();
          return;
        }

        const rawText = await upstreamResp.text();
        const body = upstreamResp.ok
          ? rewriteLocalDocsOrigin(rawText, normalizedUpstream, targetOrigin)
          : rawText;
        res.setHeader("content-length", String(Buffer.byteLength(body, "utf8")));
        res.end(body);
      })
      .catch(() => {
        if (!res.headersSent) {
          res.statusCode = 502;
          res.setHeader("content-type", "text/plain; charset=utf-8");
        }
        res.end("Local docs upstream unavailable.");
      });
  };
}
