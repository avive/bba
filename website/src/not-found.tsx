// THE 404 PAGE, for a browser on an address the site doesn't have. An
// agent asking for Markdown or JSON gets the API's JSON error instead, from
// bba-server (docs/website-spec.md §9).

import { TheBoard } from "./board.tsx";
import { DOCS_ORIGIN } from "./origins.ts";
import { PageFrame, PageTitle } from "./page-frame.tsx";
import { SitePage } from "./site.tsx";

export function NotFoundPage() {
  return (
    <SitePage>
      <PageFrame className="gap-10">
        <PageTitle line="This address isn't on the board. Try the home page or the docs.">
          Not found
        </PageTitle>
        <p className="flex flex-wrap gap-6 text-body font-semibold">
          <a href="/" className="underline underline-offset-4">
            Home
          </a>
          <a href={`${DOCS_ORIGIN}/`} className="underline underline-offset-4">
            Docs
          </a>
        </p>
        <TheBoard className="max-w-4xl" />
      </PageFrame>
    </SitePage>
  );
}

export default NotFoundPage;
