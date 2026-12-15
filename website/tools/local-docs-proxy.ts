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

const DEFAULT_UPSTREAM_TIMEOUT_MS = 10_000;

function raceWithSignal<T>(promise: Promise<T>, signal: AbortSignal): Promise<T> {
  if (signal.aborted) {
    return Promise.reject(signal.reason ?? new Error("Upstream request aborted."));
  }
  return new Promise<T>((resolve, reject) => {
    let settled = false;
    const onAbort = () => {
      if (settled) return;
      settled = true;
      reject(signal.reason ?? new Error("Upstream request aborted."));
    };
    signal.addEventListener("abort", onAbort, { once: true });
    promise.then(
      (value) => {
        if (settled) return;
        settled = true;
        signal.removeEventListener("abort", onAbort);
        resolve(value);
      },
      (err) => {
        if (settled) return;
        settled = true;
        signal.removeEventListener("abort", onAbort);
        reject(err);
      },
    );
  });
}

export function createLocalDocsIndexMiddleware(
  upstreamOrigin: string,
  fetchImpl: typeof fetch = fetch,
  timeoutMs: number = DEFAULT_UPSTREAM_TIMEOUT_MS,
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

    const controller = new AbortController();
    let timedOut = false;
    let clientClosed = false;
    const timer =
      timeoutMs > 0
        ? setTimeout(() => {
            timedOut = true;
            const err = new Error("Local docs upstream timed out.");
            err.name = "TimeoutError";
            controller.abort(err);
          }, timeoutMs)
        : null;

    const onDisconnect = () => {
      if (!res.writableEnded) {
        clientClosed = true;
        const err = new Error("Client disconnected before local docs upstream completed.");
        err.name = "AbortError";
        controller.abort(err);
      }
    };
    if (typeof res.on === "function") {
      res.on("close", onDisconnect);
    }
    if (typeof req.on === "function") {
      req.on("aborted", onDisconnect);
    }

    void (async () => {
      try {
        const upstreamResp = await raceWithSignal(
          fetchImpl(upstreamUrl, {
            method,
            redirect: "manual",
            signal: controller.signal,
            headers: {
              accept,
              "accept-encoding": "identity",
            },
          }),
          controller.signal,
        );

        const contentType = upstreamResp.headers.get("content-type");
        const cacheControl = upstreamResp.headers.get("cache-control");
        const vary = upstreamResp.headers.get("vary");
        const nosniff = upstreamResp.headers.get("x-content-type-options");

        if (method === "HEAD") {
          if (clientClosed || res.writableEnded) return;
          res.statusCode = upstreamResp.status;
          if (contentType) res.setHeader("content-type", contentType);
          if (cacheControl) res.setHeader("cache-control", cacheControl);
          if (vary) res.setHeader("vary", vary);
          if (nosniff) res.setHeader("x-content-type-options", nosniff);
          res.end();
          return;
        }

        const rawText = await raceWithSignal(upstreamResp.text(), controller.signal);
        if (clientClosed || res.writableEnded) return;

        const body = upstreamResp.ok
          ? rewriteLocalDocsOrigin(rawText, normalizedUpstream, targetOrigin)
          : rawText;
        res.statusCode = upstreamResp.status;
        if (contentType) res.setHeader("content-type", contentType);
        if (cacheControl) res.setHeader("cache-control", cacheControl);
        if (vary) res.setHeader("vary", vary);
        if (nosniff) res.setHeader("x-content-type-options", nosniff);
        res.setHeader("content-length", String(Buffer.byteLength(body, "utf8")));
        res.end(body);
      } catch {
        if (!clientClosed && !res.writableEnded) {
          if (!res.headersSent) {
            res.statusCode = timedOut ? 504 : 502;
            res.setHeader("content-type", "text/plain; charset=utf-8");
          }
          res.end(
            timedOut
              ? "Local docs upstream timed out."
              : "Local docs upstream unavailable.",
          );
        }
      } finally {
        if (timer !== null) {
          clearTimeout(timer);
        }
        if (typeof res.off === "function") {
          res.off("close", onDisconnect);
        }
        if (typeof req.off === "function") {
          req.off("aborted", onDisconnect);
        }
      }
    })();
  };
}
