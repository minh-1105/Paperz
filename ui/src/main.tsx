import "@fontsource/inter/400.css";
import "@fontsource/inter/600.css";
import "@fontsource/noto-serif/400.css";
import "@fontsource/noto-serif/700.css";
import "@fontsource/dm-sans/600.css";
import "./i18n";
import "katex/dist/katex.min.css";
import "./styles.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { applyUiZoom, loadUiZoom } from "./shell/uiZoom";

// The interface zoom the user chose, before the first paint if the webview allows.
const zoom = loadUiZoom();
if (zoom !== 1) void applyUiZoom(zoom);

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
