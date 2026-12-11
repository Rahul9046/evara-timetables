// `vitest/config` rather than `vite` so the `test` block below is type-checked.
import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

// Tauri serves the frontend from a fixed port in development and from `dist/` in a
// release build. `clearScreen: false` keeps Rust compiler output visible during
// `tauri dev`, and ignoring `src-tauri` stops Rust rebuilds from triggering an HMR loop.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "es2022",
    // Off in a production bundle, which is what `tauri build` copies into the installer.
    // M12 A-4: the map was 2 718 994 B against a 617 KB bundle — 82% of the JavaScript
    // payload — for a file no user opens. Nothing is lost by dropping it: this repository
    // is public under Apache-2.0, so anyone who needs a map builds one from the tagged
    // commit. `vite build` is only ever run for production here (`dev` serves from
    // memory), so there is no development case this takes away.
    sourcemap: false,
  },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}"],
    // Unmounts rendered components between tests. See src/test-setup.ts for why this is
    // not automatic here.
    setupFiles: ["./src/test-setup.ts"],
  },
});
