import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// Tauri loads the dev server at a fixed port and needs its own console output.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { target: "es2022" },
  // styles.css is read as text by the theme contrast test (src/themes.test.ts).
  test: { environment: "jsdom", setupFiles: ["src/testSetup.ts"], css: { include: [/styles\.css/] } },
});
