<!--
  The one section of THIRD-PARTY-NOTICES.md that no generator can discover, kept as prose so it
  is reviewable, with the version facts substituted from the actual vendored source at
  generation time so they cannot drift. Placeholders: {{SQLITE_VERSION}},
  {{SQLITE_SOURCE_ID}}, {{LIBSQLITE3_SYS_VERSION}}.

  Why this file exists: `cargo about` sees crates. It reports `libsqlite3-sys` as MIT, which is
  true of the Rust wrapper and says nothing about the ~9 MB of C that crate vendors and
  compiles into Evara. A notice assembled only from crate metadata would therefore omit the
  single largest piece of third-party code in the binary.
-->
## Bundled native components

These are not Rust crates or npm packages. They are third-party source compiled directly into
Evara's binary, and a notice assembled from package metadata alone would miss them.

### SQLite

**Version {{SQLITE_VERSION}}**, vendored and compiled from source by
`libsqlite3-sys {{LIBSQLITE3_SYS_VERSION}}` (the `bundled` feature of `rusqlite`).
Source id `{{SQLITE_SOURCE_ID}}`.

SQLite is statically linked rather than taken from the host, deliberately: a desktop
application cannot rely on whatever SQLite happens to sit on a user's machine, and every Evara
installation therefore runs an identical, known engine version. `rusqlite`'s own entry in the
Rust section above covers the wrapper; this entry covers the engine.

**SQLite is in the public domain.** Its authors have dedicated the code to the public domain,
and the amalgamation carries the dedication the project has used since 2000:

```text
The author disclaims copyright to this source code.  In place of
a legal notice, here is a blessing:

   May you do good and not evil.
   May you find forgiveness for yourself and forgive others.
   May you share freely, never taking more than you give.
```

No attribution is required and no licence conditions attach. It is listed here because the
honest answer to *"what third-party code is in this binary?"* includes it, not because anything
obliges us to say so. See <https://www.sqlite.org/copyright.html>.

### Microsoft Edge WebView2 — *not* redistributed

Recorded as an explicit **absence**, because a reader is entitled to wonder.

Evara renders its interface in the platform webview. On Windows that is the Microsoft Edge
WebView2 Runtime, and Evara's installers are configured with
`webviewInstallMode: downloadBootstrapper` — so **no Microsoft binary is copied into, or
redistributed by, any Evara artefact.** The runtime is part of Windows 11 and present on the
vast majority of Windows 10 machines; where it is absent, the installer invokes Microsoft's own
~2 MB bootstrapper, which Microsoft serves and licenses directly to the user.

This is why no Microsoft licence text appears in this document. Bundling the offline installer
or a fixed runtime version would change that, and would mean accepting Microsoft's
redistribution terms — which is one of the reasons M12 declined both (proposal §3.4).

On macOS the webview is WKWebView, a component of the operating system. Nothing is
redistributed there either.
