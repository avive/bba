// THE OPEN-SOURCE NOTICES, `/open-source/`: hg's own open-source code, and
// the packages this website ships to your browser.
//
// The package list is what Vite bundled (`dist/.vite/licenses.json`, written
// by the browser build). `tools/write-the-public-pages.ts` hands it to this
// page before drawing it (`givePackages`), the page carries it as a JSON
// block, and the browser reads that block back, so the tree it hydrates is
// the one that was drawn.

import { LegalPage, type LegalText } from "./legal-page.tsx";
import { jsonInHtml } from "./structured-data.ts";

export interface ShippedPackage {
  name: string;
  version: string;
  license: string;
}

export const OPEN_SOURCE_DATA_ID = "shipped-packages";

let given: ShippedPackage[] | null = null;

/** The build's list, before the page is drawn. */
export function givePackages(packages: ShippedPackage[]): void {
  given = packages;
}

/** The list the build gave, for the Markdown twin. */
export function thePackagesGiven(): ShippedPackage[] {
  if (!given) throw new Error("open-source: the build hasn't given the package list");
  return given;
}

function thePackages(): ShippedPackage[] {
  if (given) return given;
  if (typeof document !== "undefined") {
    const block = document.getElementById(OPEN_SOURCE_DATA_ID);
    if (block?.textContent) return JSON.parse(block.textContent) as ShippedPackage[];
  }
  return [];
}

export function openSourceText(packages: ShippedPackage[]): LegalText {
  return {
    title: "Open source",
    line: "Hyperground's own code is open source, and so is every package this website is built from.",
    updated: "2026-12-13",
    draft: false,
    sections: [
      {
        id: "our-code",
        heading: "Hyperground's code",
        paragraphs: [
          "The hgy command-line tool, the client libraries, the docs, this website and its design system are open source, under the MIT or Apache-2.0 licence, at your choice. The source: https://github.com/avive/hgy",
          "The server that runs hg isn't published.",
        ],
      },
      {
        id: "this-website",
        heading: "What this website ships",
        paragraphs: ["Your browser downloads these packages with this website:"],
        list: packages.map((entry) => `${entry.name} ${entry.version}, ${entry.license}`),
      },
      {
        id: "fonts-and-icons",
        heading: "Fonts and icons",
        list: [
          "Manrope, the typeface used for headings and the footer motto, under the SIL Open Font License 1.1.",
          "Lucide's icons, under the ISC licence.",
        ],
      },
    ],
  };
}

export function OpenSourcePage() {
  const packages = thePackages();
  return (
    <LegalPage text={openSourceText(packages)}>
      <script
        type="application/json"
        id={OPEN_SOURCE_DATA_ID}
        dangerouslySetInnerHTML={{ __html: jsonInHtml(packages) }}
      />
    </LegalPage>
  );
}

export default OpenSourcePage;
