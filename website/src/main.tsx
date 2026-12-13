// The website's entry: React takes over the page that arrived drawn. The
// shade and the header's switch are the shared chrome's (`/chrome/chrome.js`).

import { StrictMode } from "react";
import { createRoot, hydrateRoot } from "react-dom/client";
import { App, preloadPage } from "./app.tsx";
import "./styles.css";

const root = document.getElementById("bba");
if (root) {
  const path = window.location.pathname;
  const site = (
    <StrictMode>
      <App at={path} />
    </StrictMode>
  );
  if (root.firstChild) {
    const waiting = preloadPage(path);
    if (waiting) {
      void waiting.catch(() => undefined).then(() => hydrateRoot(root, site));
    } else {
      hydrateRoot(root, site);
    }
  } else {
    createRoot(root).render(site);
  }
}
