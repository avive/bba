// A part of a page that cannot be drawn says so and leaves the rest of the
// page standing. Without one of these anywhere, a render that throws (a
// chart chunk the browser could not fetch, a page the renderer cannot
// take) unmounts the whole app: chat, board and all, with no word about
// why and no way back short of a reload.

import { Component, type ReactNode } from "react";
import { Callout } from "@/components/ui/callout";

export class ErrorBoundary extends Component<
  { says: string; children: ReactNode },
  { failed: boolean }
> {
  override state = { failed: false };

  static getDerivedStateFromError(): { failed: boolean } {
    return { failed: true };
  }

  override render(): ReactNode {
    if (this.state.failed) {
      return <Callout tone="neutral">{this.props.says}</Callout>;
    }
    return this.props.children;
  }
}
