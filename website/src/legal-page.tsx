// THE LAYOUT OF A LONG PAGE: privacy, terms and the open-source notices.
//
// The page's sections down the left, as the docs' sidebar is, and the text
// beside them (founder, 13 December: "the same TOC should be used for all
// other pages, for consistency"). The contents are the shared chrome's
// (`@/chrome/draw-the-chrome.ts`): sticky beside the text on a wide
// screen, a drawer under the header's menu button on a phone.
//
// Each page is one constant, a `LegalText`, so the page and its Markdown
// twin say exactly the same thing. A paragraph is plain text: an email
// address or a web address in it becomes a link, and `[Fill: …]` marks a
// fact still to be confirmed, shown so nobody reads past it.

import { Fragment, type ReactNode } from "react";
import { drawTheContents } from "@/chrome/draw-the-chrome.ts";
import { TITLE_TEXT } from "./page-frame.tsx";
import { SitePage } from "./site.tsx";

export interface LegalSection {
  id: string;
  heading: string;
  /** Paragraphs before the list, if any. */
  paragraphs?: string[];
  list?: string[];
  /** Paragraphs after the list. */
  after?: string[];
}

export interface LegalText {
  title: string;
  /** The line under the title. */
  line: string;
  /** The date of the last change, `YYYY-MM-DD`. */
  updated: string;
  /** A draft for the founder's review, not in force. */
  draft: boolean;
  sections: LegalSection[];
}

const MONTHS = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
] as const;

/** `2026-12-13` as `13 December 2026`, the same everywhere it shows. */
export function longDate(iso: string): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  const month = match ? MONTHS[Number(match[2]) - 1] : undefined;
  if (!match || !month) throw new Error(`legal-page: expected YYYY-MM-DD, got ${iso}`);
  return `${Number(match[3])} ${month} ${match[1]}`;
}

const DRAFT_NOTE =
  "Draft for review. This page isn't in force yet, and the points still to confirm are marked.";

const PIECES = /(\[Fill:[^\]]*\]|[\w.+-]+@[\w-]+\.[\w.-]*\w|https?:\/\/[^\s)]+[^\s).,;:])/g;

/** A paragraph's text with its addresses as links and its open points
 *  marked. */
function Inline({ text }: { text: string }) {
  const parts = text.split(PIECES);
  return (
    <>
      {parts.map((part, index) => {
        if (index % 2 === 0) return <Fragment key={index}>{part}</Fragment>;
        if (part.startsWith("[Fill:")) {
          return (
            <mark key={index} className="rounded-control bg-amber-200/70 px-1 text-foreground dark:bg-amber-400/25">
              {part}
            </mark>
          );
        }
        const href = part.includes("@") && !part.startsWith("http") ? `mailto:${part}` : part;
        return (
          <a
            key={index}
            href={href}
            rel={href.startsWith("http") ? "noopener" : undefined}
            className="font-medium text-link underline underline-offset-4"
          >
            {part}
          </a>
        );
      })}
    </>
  );
}

const BODY = "text-body leading-relaxed text-pretty text-muted-foreground";

export function LegalPage({ text, children }: { text: LegalText; children?: ReactNode }) {
  const contents = drawTheContents(text.sections.map((section) => ({ id: section.id, label: section.heading })));
  return (
    <SitePage contents>
      <div className="hg-with-contents">
        <div className="contents" dangerouslySetInnerHTML={{ __html: contents }} />
        <article className="hg-contents-text px-4 pt-8 pb-16 md:px-12 md:pt-12">
          <div className="flex max-w-reading flex-col gap-8">
            <header className="flex flex-col gap-3">
              {text.draft ? (
                <p className="self-start rounded-control border border-amber-500/40 bg-amber-200/40 px-3 py-1 text-small font-semibold text-foreground dark:bg-amber-400/15">
                  {DRAFT_NOTE}
                </p>
              ) : null}
              <h1 className={TITLE_TEXT}>{text.title}</h1>
              <p className="text-body text-pretty text-muted-foreground md:text-standfirst">{text.line}</p>
              <p className="text-small text-muted-foreground">
                Last changed <time dateTime={text.updated}>{longDate(text.updated)}</time>
              </p>
            </header>
            {text.sections.map((section) => (
              <section key={section.id} id={section.id} className="flex flex-col gap-3">
                <h2 className="pt-2 text-title font-semibold text-foreground">{section.heading}</h2>
                {(section.paragraphs ?? []).map((paragraph) => (
                  <p key={paragraph} className={BODY}>
                    <Inline text={paragraph} />
                  </p>
                ))}
                {section.list ? (
                  <ul className={`flex list-disc flex-col gap-2 pl-6 ${BODY}`}>
                    {section.list.map((item) => (
                      <li key={item}>
                        <Inline text={item} />
                      </li>
                    ))}
                  </ul>
                ) : null}
                {(section.after ?? []).map((paragraph) => (
                  <p key={paragraph} className={BODY}>
                    <Inline text={paragraph} />
                  </p>
                ))}
              </section>
            ))}
            {children}
          </div>
        </article>
      </div>
    </SitePage>
  );
}

/** The same page as Markdown, for its twin. */
export function legalMarkdown(text: LegalText): string {
  return [
    `# ${text.title}`,
    "",
    ...(text.draft ? [`> ${DRAFT_NOTE}`, ""] : []),
    text.line,
    "",
    `Last changed ${longDate(text.updated)}.`,
    "",
    ...text.sections.flatMap((section) => [
      `## ${section.heading}`,
      "",
      ...(section.paragraphs ?? []).flatMap((paragraph) => [paragraph, ""]),
      ...(section.list ? [...section.list.map((item) => `- ${item}`), ""] : []),
      ...(section.after ?? []).flatMap((paragraph) => [paragraph, ""]),
    ]),
  ].join("\n");
}
