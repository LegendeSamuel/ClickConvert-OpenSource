import { defineConfig } from "vite";

// The design system lives in ../replica/design (single source), so Vite may read one level up.
// Two pages: the picker (index.html) and the settings window (settings.html).
export default defineConfig({
  clearScreen: false,
  server: { port: 5180, strictPort: true, fs: { allow: [".."] } },
  build: {
    outDir: "dist",
    target: "es2022",
    rollupOptions: { input: { main: "index.html", settings: "settings.html" } },
  },
});
