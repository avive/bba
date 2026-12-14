# Hyperground design system

[Visual guide](brand/index.html) · [Logo, icon, colors and typography](DESIGN.md) · [HG keycap](brand/hg.svg)

## What's inside

- `design/`: the stylesheets.
  - `tokens.css`: every colour, size, radius, shadow and duration, in light and dark, plus the `@theme inline` block that turns them into Tailwind utilities (`bg-card`, `text-body`, `rounded-card`, `shadow-float`, `ease-bba`, and so on).
  - `base.css`: the page's own elements (body, headings, links, bare buttons and fields), for the `base` layer.
  - `common.css`: small shared parts, such as `.question-card`, `.choices` and the `.thinking` marks.
  - `enter-and-exit.css`: the `animate-in`/`animate-out`/`fade-*`/`zoom-*` utilities that dialogs, menus and tooltips use.
  - `sticky-note.css`: the look of the `StickyNote` component.
- `components/ui/`: React components (shadcn/ui, Radix and Tremor patterns) styled only with the tokens: badge, bar list, button, callout, card, chart, checkbox, completion list, dialog, dropdown menu, error boundary, input/textarea, item rows, resize handle, search field, segmented control, separator, skeleton, star rating, stat, sticky note, swatch picker, switch, table, tabs, thinking levels, tick box, toaster, tooltip and vertical tabs.
- `lib/`: `utils.ts` (`cn`, a tailwind-merge that knows the type scale), `motion-tokens.ts`, `clipboard.ts`, `toast.ts` (sonner with repeated lines dropped) and `use-touch-only.ts`.

## How to consume

1. Alias `@` to this folder. The files import each other as `@/components/ui/...`, `@/lib/...` and `@/design/...`.

   ```ts
   // vite.config.ts
   import { defineConfig } from "vite";
   import react from "@vitejs/plugin-react";
   import tailwindcss from "@tailwindcss/vite";
   import { fileURLToPath } from "node:url";
   export default defineConfig({
     plugins: [react(), tailwindcss()],
     resolve: { alias: { "@": fileURLToPath(new URL("../design-system", import.meta.url)) } },
   });
   ```

   Also add `"paths": { "@/*": ["../design-system/*"] }` to `tsconfig.json`. The files are written for `strict`, `exactOptionalPropertyTypes`, `noUncheckedIndexedAccess` and `verbatimModuleSyntax`.

2. Use Tailwind v4 through `@tailwindcss/vite`, with one stylesheet that layers the files in this order:

   ```css
   @layer theme, base, components, utilities;
   @import "tailwindcss/theme.css" layer(theme);
   @import "tailwindcss/preflight.css" layer(base);
   @import "tailwindcss/utilities.css" layer(utilities);
   @import "../design-system/design/tokens.css";
   @import "../design-system/design/enter-and-exit.css";
   @import "../design-system/design/common.css";
   @import "../design-system/design/sticky-note.css";
   @import "../design-system/design/base.css" layer(base);
   /* This folder is outside the app's root, so tell Tailwind to scan it. */
   @source "../design-system";
   ```

3. Components use local system fonts. The website adds self-hosted Manrope and the shared pixel lettering described in the [design guide](DESIGN.md). `--font-sans` in `tokens.css`, and the body in `base.css`, use the system stack (SF, Segoe UI, Roboto), and `--font-mono` the system monospace.

4. Light and dark: by default the page follows the system. Put `light` or `dark` on `<html>` to pin one.

5. Mount `<Toaster />` once at the app's root and call `toast` from `@/lib/toast`.

## Peer dependencies

Pinned to the versions the design system was cloned with: `@radix-ui/react-dialog` 1.1.23, `@radix-ui/react-dropdown-menu` 2.1.24, `@radix-ui/react-separator` 1.1.15, `@radix-ui/react-slot` 1.3.3, `@radix-ui/react-switch` 1.3.7, `@radix-ui/react-tabs` 1.1.21, `@radix-ui/react-toggle-group` 1.1.19, `@radix-ui/react-tooltip` 1.2.16, `class-variance-authority` 0.7.1, `clsx` 2.1.1, `lucide-react` 1.43.0, `react` and `react-dom` 19.2.8, `recharts` 3.10.1 (only for `chart.tsx`), `sonner` 2.0.7, `tailwind-merge` 3.6.0 and `tailwindcss` 4.3.3. The consuming app also needs `@tailwindcss/vite` 4.3.3 to build.

## Not cloned

- Not cloned: `design/board.css`: it styles the source app's kanban board (columns, drop targets, card actions).
- Not cloned: `design/document.css`: it styles the source app's document panel (file header, PDF frame, toolbar).
- Not cloned: `design/first-screens.css`: it styles the source app's claim, recovery-key, sign-in and device screens.
- Not cloned: `design/mind.css`: it styles the source app's memory tab (search row and card grid).
- Not cloned: `design/takeover.css`: it styles the source app's screen for handing a streamed browser tab to the user.
- Not cloned: `design/transcript.css`: it styles the source app's chat transcript and its technical lines.
- Not cloned: `design/wallpaper.css`: its pattern classes draw a wallpaper component that belongs to the source app, and it makes `html` and `body` transparent. The wallpaper tokens remain in `tokens.css`.
- Not cloned: `design/workspace.css`: it styles the source app's two-pane chat-and-panel layout and its composer dock.
- Not cloned: part of `design/sticky-note.css`: the paper rules for the source app's four board lanes (`.column.<lane>`) and its `.kanban` hover. The note's own look, states, shadow, catalog papers and breathing are kept, and so are the lane paper tokens (`--sticky-workflows` and the others).
- Not cloned: `lib/the-native-apps.ts`: the source app's App Store, Google Play and website links.
- Not cloned: `components/ui/keyboard-closes-tab.test.tsx` and `lib/size-class-keeps-color.test.tsx`: tests for `bun test`, which this repo does not run.
