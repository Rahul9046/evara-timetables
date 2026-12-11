# ADR 0068 — The compiled capability surface is what ships, so that is what packaging verifies

- Status: **Accepted** (2026-12-11)
- Date: 2026-12-11
- Decides: M12 proposal §10.4 step 5, §16 criterion P-12; raised by Stage 2 while implementing it
- Builds on: the window's capability set as pinned by
  `apps/desktop/src/app/capabilities.test.ts` since Phase 10
- Binds: `scripts/validate-artifacts.mjs` (`capabilitySurface`, `EXPECTED_ACL_MANIFESTS`),
  `.github/workflows/package.yml`
- Relates to: M12 criterion P-03 (the updater stays off)

## Context

Tauri 2 denies every command not named in a capability file, and the denial is silent in the
place it matters: `invoke` returns a rejected promise and a button appears to do nothing. Evara's
whole interface therefore rests on five permission strings in
`capabilities/default.json`, one of which — `core:webview:allow-print` — *is* the macOS print
path and nothing else.

`capabilities.test.ts` has pinned that file since Phase 10: the window list, the presence of
`core:webview:allow-print`, the absence of any `fs:`, `shell:`, `http:`, `os:`, `process:` or
`updater:` permission, and that `core:webview:allow-print` is the only `core:webview:*` entry.

M12's proposal asked packaging to add a second check one layer out — §10.4 step 5, *"the
capability JSON inside the bundle is byte-identical to `capabilities/default.json`, so packaging
cannot widen the surface silently."* The intent is right: a frontend test asserts about a **source
file**, and what a school installs is a **binary**. Something should connect the two.

**The step as written cannot be implemented, because the file it names does not exist.** Tauri 2
resolves the ACL at build time — `tauri-build` writes the resolved set to
`gen/schemas/capabilities.json`, and `tauri::generate_context!` compiles it into the executable.
A `.app` bundle and an MSI payload contain no capability file at all. Extracting an installer and
finding nothing to compare would have left the check reporting success for a comparison it never
made, which is worse than not having it.

## Decision

**Verify the compiled capability surface, not a bundled file — and never claim byte equality for
a file that is not in the artefact.**

`scripts/validate-artifacts.mjs` reads two build outputs of the same build that produced the
artefact being validated — `gen/schemas/capabilities.json`, the resolved capability, and
`gen/schemas/acl-manifests.json`, the set of plugin ACLs the application carries at all — and
checks:

1. exactly one capability, identified `default`;
2. its `permissions`, sorted, equal those in `capabilities/default.json`;
3. its `windows` are exactly `["main"]`;
4. no compiled permission matches `^(fs|shell|http|os|process|updater):`;
5. `core:webview:*` is exactly `["core:webview:allow-print"]`;
6. **no ACL manifest is present for a plugin Evara does not register** — the manifest set must
   be `core`, the `core:*` modules, and `dialog`, and nothing else.

Four and five restate `capabilities.test.ts`'s assertions **about the compiled result** rather
than about the source, because that is the thing that ships.

Six is the stronger one, and it came out of writing this record. `tauri-plugin-fs` **is linked**
— it arrives as a library dependency of `tauri-plugin-dialog`, confirmed with
`cargo tree --invert` — so the natural worry is that something of its surface reaches the
application. It does not: `acl-manifests.json` lists `core`, `core:app`, `core:event`,
`core:image`, `core:menu`, `core:path`, `core:resources`, `core:tray`, `core:webview`,
`core:window` and `dialog`, and **`fs` is absent**. `tauri-build` collects a plugin's ACL only
for a plugin the application actually registers, and `lib.rs` registers exactly one. So the fs
commands are not merely ungranted — they are not in the application's ACL at all, and asserting
the manifest set is what keeps that true.

The step runs in the platform packaging jobs, after `tauri build`, in the same checkout. If
`gen/schemas/capabilities.json` is absent the check **fails** rather than skipping — an absent
build output means the check was run in the wrong place, and a skip would be indistinguishable
from a pass.

## Why not the alternatives

- **Grep the binary for permission strings.** Rejected, and it is the tempting one. Three
  reasons, in increasing order of how much they matter:
  - the embedded ACL is an **undocumented internal representation** with no stability
    guarantee, so a grep tests an implementation detail of Tauri rather than a property of
    Evara;
  - a grep cannot distinguish *"this permission is granted"* from *"this string exists
    somewhere in 30 MB of binary"*. **A linked crate and a reachable command are different
    things** — `tauri-plugin-fs` is linked — and whether its identifiers survive into the
    executable as static data is a question about dead-code elimination, not about what Evara
    granted;
  - and it is unnecessary, because the question has a direct answer: `acl-manifests.json` says
    which plugin ACLs the application carries, and check six asserts it.

  *An earlier draft of this record asserted that the fs plugin's strings* do *reach the binary
  and that a grep would therefore fail on a correct build. That was not established, and reading
  `acl-manifests.json` showed something better: `fs` is not in the application's ACL at all. The
  claim is corrected rather than left standing, and the check it suggested is now item six.*
- **Drop the check and rely on `capabilities.test.ts`.** Rejected: that test asserts about a
  source file, and the proposal's concern — a widening introduced somewhere between the source
  and the artefact — is exactly what it cannot see.
- **Add a capability file to `bundle.resources` so there is something to compare.** Rejected as
  theatre. A copy placed in the bundle for a test to read is not what the runtime consults, so
  comparing it would prove nothing about the application's actual surface while looking as
  though it did.
- **Extract and disassemble the embedded ACL from the binary.** Rejected as disproportionate: it
  would need a parser for a Tauri-internal representation with no stability guarantee, to learn
  something `gen/schemas/capabilities.json` states directly and authoritatively.

## Consequences

- The capability surface is checked **twice, by different means, in different workflows**: the
  source in `ci.yml` through `capabilities.test.ts`, and the compiled result in `package.yml`
  through the validation step. Neither is a substitute for the other and both are cheap.
- The check is **not** a property of the artefact file. It is a property of the build that made
  it, which is why it must run in the same job and the same checkout, and why the script fails
  rather than skips when a build output is missing.
- The proposal's §10.4 step 5 is **superseded by this ADR**, and the departure is recorded in the
  Stage 2 implementation record rather than left as a quietly reinterpreted requirement.
- **Adding a plugin or a permission now trips three separate checks**: `capabilities.test.ts` on
  the source, item two on the compiled permission list, and item six on the ACL manifest set. A
  new `core:webview:*` entry additionally fails item five. Each of those is a sentence somebody
  has to argue for rather than a diff that slides through, which is the point.
- **`EXPECTED_ACL_MANIFESTS` will need editing when Tauri's own core module list changes**, and
  item six fails in that case rather than passing quietly. That is deliberate: the alternative —
  asserting only that forbidden plugins are absent — would not notice a *new* plugin being
  registered, which is the thing worth noticing.
