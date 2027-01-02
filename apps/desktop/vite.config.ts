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
    /*
     * A budget for a **contended** machine, not a licence to be slow.
     *
     * Vitest's default is five seconds, which is ample on an idle one: the slowest test in
     * this suite — `Schools.test.tsx`' "creates a second one alongside the first", which
     * types twenty characters through `userEvent` — measures 1 128 ms, and the whole suite
     * runs in about 48 seconds.
     *
     * It is not ample when something else is using the processor. Running the suite while
     * `cargo test --workspace` was compiling produced **eight** failures, and every one of
     * the eight was a test that types: five in `Schools.test.tsx`, the timezone search in
     * `SchoolDetails.test.tsx`, the date field in `AcademicYearsAndTerms.test.tsx`, and one
     * `findByRole` that lost the same race. `userEvent.setup()` awaits a macrotask between
     * every keystroke, so twenty characters is twenty scheduler round trips and twenty React
     * renders — fine at 56 µs each and not fine when fourteen workers and a Rust toolchain
     * are sharing sixteen cores. The same suite run alone passes every time.
     *
     * Three things this is **not**, each of which was tried or considered first:
     *
     * - It is not a weakened assertion. Every assertion is unchanged; what moved is how long
     *   the harness waits before calling a slow machine a failure.
     * - It is not `userEvent`'s `delay: null`, which removes the waits. That was measured —
     *   `Schools.test.tsx` 11.25 s → 8.58 s — and **rejected**, because removing the
     *   macrotask also changes when React flushes relative to an assertion and it turned
     *   eight load-dependent failures into nine deterministic ones in tests that read a form
     *   synchronously after the click that opens it. Those are real latent races worth
     *   fixing on their own, and fixing nine of them to buy a 30% speed-up is not this
     *   round's work.
     * - It is not a way to hide a hang. A test that genuinely does not finish still fails,
     *   fifteen seconds later.
     *
     * Fifteen is a measurement and not a round number. Under the same deliberate load the
     * suite's worst case is **7 824 ms** (`SchoolSetup.test.tsx`' end-to-end walk) and
     * `Schools.test.tsx`' worst is 6 748 ms — so five seconds was under the real figure and
     * fifteen is about twice it loaded, thirteen times it idle. Re-run under load with the
     * new budget: **1 995 passed, 0 failed**, against eight failures before it.
     */
    testTimeout: 15_000,
  },
});
