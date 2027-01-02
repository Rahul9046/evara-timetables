/**
 * The application layout contract, as measurable scenarios.
 *
 * ## Why these are skeletons rather than the running application
 *
 * The defect these were written for is a **CSS** defect: `styles.css` named two grid tracks
 * for a shell with three bands, so the area rail was handed every leftover pixel on a short
 * screen and the open area was clipped with no scrolling owner on a tall one. Nothing about
 * it depends on which React component filled the third band, on what the backend returned, or
 * on any interaction — it depends only on the class names in the tree and on the stylesheets.
 *
 * So each scenario is the **real class-name skeleton** of a screen, rendered against the
 * **real stylesheets**, in a **real engine**. That keeps the check fast, hermetic and free of
 * a stubbed backend whose drift would be a second maintenance burden — and it measures
 * exactly the thing that broke.
 *
 * The skeletons cannot silently stop describing the application:
 * `app/layoutContract.test.tsx` renders the actual components in jsdom and fails if a class
 * name a scenario depends on is no longer emitted. jsdom cannot tell us where an element *is*,
 * which is this harness's job; it can tell us what the markup *says*, which is that test's.
 *
 * ## What every scenario asserts
 *
 * - every `data-reach` element is fully painted after the browser has scrolled everything it
 *   can — see `probe.mjs` for why that is not the same as a plausible rectangle;
 * - no band listed in `bands` is taller than its cap;
 * - the document never scrolls sideways.
 */

/** Chrome band used by every scenario inside the shell. */
const TITLE_BAR = `
  <header class="titleBar" data-band="titleBar">
    <div class="titleBarMain">
      <span class="eyebrow">CAMPUS</span>
      <h1>MVP Test Campus</h1>
      <span class="titleBarMeta">Documents - schema v19</span>
    </div>
    <div class="titleBarActions">
      <button type="button" class="secondary">Export campus file</button>
      <button type="button" class="secondary">Close campus</button>
    </div>
  </header>`;

const RAIL = `
  <nav class="workspaceRail" aria-label="Areas" data-band="workspaceRail">
    <button type="button" class="railTab railTab--on">School Setup</button>
    <button type="button" class="railTab">Constraints</button>
    <button type="button" class="railTab">Timetables</button>
  </nav>`;

const shell = (main) =>
  `<div class="appShell">${TITLE_BAR}${RAIL}<main class="appMain">${main}</main></div>`;

/** `n` rows of a School Setup table, the last one marked as the row that must stay reachable. */
function setupRows(n) {
  let out = "";
  for (let i = 1; i <= n; i += 1) {
    const last = i === n;
    out +=
      `<tr><td>Teacher ${i}</td><td>teacher${i}@example.invalid</td><td>Mathematics</td>` +
      `<td class="rowActions">` +
      `<button type="button" class="linkish">Edit</button>` +
      `<button type="button" class="linkish danger"${
        last ? ' data-reach="last-row-delete"' : ""
      }>Delete</button>` +
      `</td></tr>`;
  }
  return out;
}

/**
 * `n` rows of a table far wider than any window: twelve columns of long values.
 *
 * Wide *and* long, because the two pinned things fail independently — a header that is not
 * sticky is lost by scrolling down, and an actions column that is not pinned is lost by
 * scrolling right — and a scenario that only did one would pass with the other broken.
 */
function wideRows(n) {
  let out = "";
  for (let i = 1; i <= n; i += 1) {
    const last = i === n;
    let cells = "";
    for (let c = 1; c <= 11; c += 1) {
      cells += `<td>Mathematics Higher Set ${c} &mdash; value ${i}</td>`;
    }
    out +=
      `<tr>${cells}<td class="rowActions"${last ? ' data-sticky="pinned-row-actions" data-sticky-scroll="y" data-sticky-home="x"' : ""}>` +
      `<button type="button" class="linkish">Edit</button>` +
      `<button type="button" class="linkish danger"${
        last ? ' data-reach="wide-last-row-delete"' : ""
      }>Delete</button>` +
      `</td></tr>`;
  }
  return out;
}

/** The head of that table, with the first column marked as the one that must stay. */
function wideHead() {
  let head = `<th scope="col" data-sticky="sticky-table-header" data-sticky-scroll="y">Name</th>`;
  for (let c = 2; c <= 11; c += 1) head += `<th scope="col">Column ${c}</th>`;
  return `${head}<th scope="col" class="rowActions">Actions</th>`;
}

/** A timetable grid of `days` columns and `periods` rows, inside its own scroller. */
function gridTable(days, periods) {
  const head = Array.from({ length: days }, (_, d) => `<th scope="col">Day ${d + 1}</th>`).join("");
  let body = "";
  for (let p = 1; p <= periods; p += 1) {
    const cells = Array.from(
      { length: days },
      (_, d) =>
        `<td><div class="ttCell"><span class="ttCellTitle">Mathematics ${p}.${d + 1}</span>` +
        `<span class="ttCellLine">9A - T. Ahmed - R12</span></div></td>`,
    ).join("");
    body += `<tr><th scope="row" class="ttPeriodHead">Period ${p}</th>${cells}</tr>`;
  }
  return (
    `<div class="ttScroll" data-reach="grid-scroller"><table class="ttTable">` +
    `<thead><tr><th scope="col">Period</th>${head}</tr></thead><tbody>${body}</tbody></table></div>`
  );
}

/** The diagnostic panels an open timetable carries, as a closed disclosure. */
const DIAGNOSTICS = `
  <details class="ttDiagnostics">
    <summary class="ttDiagnosticsSummary">Scoring, findings and how this was generated</summary>
    <div class="ttDiagnosticsBody">
      <section class="ttPanel"><h3>Scoring</h3><p>hard 0, medium 0, soft -44</p></section>
      <section class="ttPanel"><h3>Findings</h3><p>Nothing to report.</p></section>
    </div>
  </details>`;

export const VIEWPORTS = [
  // A 1366x768 laptop, the commonest Windows size, and the one the defect was reported on.
  { name: "1366x768", width: 1366, height: 768, deviceScaleFactor: 1 },
  { name: "1920x1080", width: 1920, height: 1080, deviceScaleFactor: 1 },
  { name: "2048x1152", width: 2048, height: 1152, deviceScaleFactor: 1 },
  // Windows display scaling is a *viewport* change, not a pixel-ratio change, as far as CSS
  // is concerned: a 1920x1080 panel at 125% is a 1536x864 CSS viewport and at 150% a
  // 1280x720 one. Those are the two the 1280px media query sits between, so both are here.
  { name: "1920x1080 at 125%", width: 1536, height: 864, deviceScaleFactor: 1.25 },
  { name: "1920x1080 at 150%", width: 1280, height: 720, deviceScaleFactor: 1.5 },
  // A small resized window. Narrower than the 1280 breakpoint and shorter than anything
  // above, which is where a fixed offset or a `calc(100vh - ...)` would show.
  { name: "1024x640", width: 1024, height: 640, deviceScaleFactor: 1 },
];

/**
 * Caps, in CSS pixels, for the chrome bands.
 *
 * Generous — the point is not to freeze a design, it is to fail when a band stops being
 * chrome. The rail measured **569px** with the defect in place and measures 40px without it.
 */
const BAND_CAPS = { titleBar: 140, workspaceRail: 60, ttAreaHead: 120 };

export const SCENARIOS = [
  {
    name: "school setup: a short section must not inflate the area rail",
    // The defect's *other* face: with content shorter than the viewport, the rail took the
    // leftover `1fr` track. This scenario has almost no content on purpose.
    body: shell(
      `<div class="setup">
        <nav class="setupNav"><p class="setupNavHead">SETUP</p></nav>
        <div class="setupBody"><div class="section"><h2 data-reach="section-heading">Departments</h2>
          <p class="muted">This school has no departments yet.</p></div></div>
      </div>`,
    ),
    bands: BAND_CAPS,
  },
  {
    name: "school setup: the last row of a long table keeps its actions",
    body: shell(
      `<div class="setup">
        <nav class="setupNav"><p class="setupNavHead">SETUP</p></nav>
        <div class="setupBody"><div class="section"><h2>Teachers</h2>
          <div class="tableScroll"><table class="dataTable"><thead><tr>
            <th scope="col">Name</th><th scope="col">Email</th><th scope="col">Department</th>
            <th scope="col" class="rowActions">Actions</th></tr></thead>
            <tbody>${setupRows(60)}</tbody></table></div>
        </div></div>
      </div>`,
    ),
    bands: BAND_CAPS,
  },
  {
    // Round 2's defect. The actions column was the last of twelve and the first thing off
    // the right-hand edge, and the header was not sticky at all because `.tableScroll` had
    // no height bound — so the box a `position: sticky` header sticks to was as tall as the
    // table and never scrolled.
    name: "school setup: a wide, long table keeps its header and its actions",
    body: shell(
      `<div class="setup">
        <nav class="setupNav"><p class="setupNavHead">SETUP</p></nav>
        <div class="setupBody"><div class="section"><h2>Lessons</h2>
          <div class="tableScroll"><table class="dataTable">
            <thead><tr>${wideHead()}</tr></thead>
            <tbody>${wideRows(60)}</tbody></table></div>
        </div></div>
      </div>`,
    ),
    bands: BAND_CAPS,
  },
  {
    name: "timetables: an open timetable's grid is reachable and above its diagnostics",
    body: shell(
      `<div class="ttArea">
        <div class="ttAreaHead" data-band="ttAreaHead">
          <nav class="ttTabs"><button class="ttTab ttTab--on">Saved timetables</button>
            <button class="ttTab">Generate</button></nav>
        </div>
        <div class="ttScreen">
          <button type="button" class="linkish" data-reach="back-link">All timetables</button>
          <div class="ttOpenHead"><h2>Northgate Secondary, Term 1</h2>
            <p class="ttOpenMeta">Generated 1 January 2027 at 09:14</p></div>
          <div class="ttActions">
            <button type="button" class="primary">Edit this timetable</button>
            <button type="button">Repair this timetable</button>
            <button type="button" class="secondary">Download</button>
            <button type="button" class="secondary">Print</button>
            <button type="button" class="secondary" data-reach="rescore">Re-score against today's inputs</button>
          </div>
          <section class="ttPanel ttPanel--wide"><h3>Timetable</h3>
            ${gridTable(5, 8)}
          </section>
          ${DIAGNOSTICS}
        </div>
      </div>`,
    ),
    bands: BAND_CAPS,
  },
  {
    name: "timetables: the editor's grid is reachable under its banners",
    body: shell(
      `<div class="ttArea">
        <div class="ttAreaHead" data-band="ttAreaHead">
          <nav class="ttTabs"><button class="ttTab ttTab--on">Saved timetables</button></nav>
        </div>
        <div class="ttScreen">
          <button type="button" class="linkish">Back to this timetable</button>
          <div class="ttOpenHead"><h2>Editing Northgate Secondary, Term 1</h2>
            <p class="ttOpenMeta">Changes are written as you make them, to this timetable.</p></div>
          <p class="banner banner--warning">Editing changes this timetable. Copy it first if you
            want to keep the generated version as it is.</p>
          <div class="ttActions">
            <button type="button" class="secondary" data-reach="undo">Undo</button>
            <button type="button" class="secondary">Redo</button>
            <button type="button" class="secondary">Copy this timetable</button>
          </div>
          <section class="ttPanel"><h3>Lessons with nowhere to go</h3>
            <p>3 lessons are not placed.</p></section>
          <section class="ttPanel ttPanel--wide"><h3>Timetable</h3>
            ${gridTable(5, 8)}
          </section>
        </div>
      </div>`,
    ),
    bands: BAND_CAPS,
  },
  {
    name: "timetables: Repair and Cancel are reachable under a long pre-repair summary",
    body: shell(
      `<div class="ttArea">
        <div class="ttAreaHead" data-band="ttAreaHead">
          <nav class="ttTabs"><button class="ttTab ttTab--on">Saved timetables</button></nav>
        </div>
        <div class="ttScreen ttRepair">
          <header class="ttRepairHead"><h2>Repair Northgate Secondary, Term 1</h2>
            <p class="ttRepairLead">A repair makes a <strong>new</strong> timetable.</p></header>
          <section class="ttPanel"><h3>What may move</h3>
            <div class="ttRepairScopeList">
              ${Array.from(
                { length: 54 },
                (_, i) =>
                  `<label class="ttRepairScope"><input type="radio" name="scope"><span>Section ${
                    i + 1
                  }</span><span>Year 10 Art 10-ART</span><span>1 lesson</span></label>`,
              ).join("")}
            </div>
          </section>
          <section class="ttPanel"><h3>Before you run it</h3>
            <p>1 lesson may move. 125 lessons are frozen and will keep their slot and room.</p>
            <p>The repair writes a new timetable. This one is left exactly as it is.</p>
          </section>
          <div class="ttActions">
            <button type="button" class="primary" data-reach="repair">Repair</button>
            <button type="button" class="secondary" data-reach="cancel">Cancel</button>
          </div>
        </div>
      </div>`,
    ),
    bands: BAND_CAPS,
  },
  {
    /*
     * Requirement 1g: an expandable section must stay reachable once it is open.
     *
     * The scenario above renders the diagnostics **shut**, which is how they load and which
     * is the easy case: a closed `<details>` is one row tall and cannot push anything
     * anywhere. Open, it is six panels of findings below a grid that is already taller than
     * the window, and the last of them is the thing a reader opened it for.
     */
    name: "timetables: an expanded diagnostics disclosure stays reachable to its last panel",
    body: shell(
      `<div class="ttArea">
        <div class="ttAreaHead" data-band="ttAreaHead">
          <nav class="ttTabs"><button class="ttTab ttTab--on">Saved timetables</button></nav>
        </div>
        <div class="ttScreen">
          <div class="ttOpenHead"><h2>Northgate Secondary, Term 1</h2></div>
          <section class="ttPanel ttPanel--wide"><h3>Timetable</h3>
            ${gridTable(5, 8)}
          </section>
          <details class="ttDiagnostics" open>
            <summary class="ttDiagnosticsSummary" data-reach="diagnostics-summary">
              Scoring, findings and how this was generated
            </summary>
            <div class="ttDiagnosticsBody">
              <section class="ttPanel"><h3>Scoring</h3><p>hard 0, medium 0, soft -44</p></section>
              <section class="ttPanel"><h3>By family</h3>
                <p>Clashes 0 · Availability 0 · Comfort -44 · Structure 0</p></section>
              <section class="ttPanel"><h3>Findings</h3>
                ${Array.from(
                  { length: 24 },
                  (_, i) => `<p>Finding ${i + 1}: 9B Mathematics is the third lesson that day.</p>`,
                ).join("")}
              </section>
              <section class="ttPanel"><h3>What this timetable could not check</h3>
                <p data-reach="last-diagnostic">Nothing undisclosed.</p></section>
            </div>
          </details>
        </div>
      </div>`,
    ),
    bands: BAND_CAPS,
  },
  {
    /*
     * The same rule in School Setup, where the disclosure holds *controls* rather than
     * prose — so an unreachable one is not merely unread, it is a feature that cannot be
     * used. `GridPreviewSection` opens its own whenever an exclusion is set, which is
     * exactly when it is longest.
     */
    name: "school setup: an expanded disclosure keeps the controls inside it reachable",
    body: shell(
      `<div class="setup">
        <nav class="setupNav"><p class="setupNavHead">SETUP</p></nav>
        <div class="setupBody"><div class="section"><h2>Timetable grid preview</h2>
          <div class="tableScroll"><table class="dataTable">
            <thead><tr><th scope="col">Day</th><th scope="col">Period</th>
              <th scope="col" class="rowActions">Actions</th></tr></thead>
            <tbody>${setupRows(24)}</tbody></table></div>
          <details class="bulkData" open>
            <summary data-reach="disclosure-summary">Identifiers and impact analysis</summary>
            <div class="bulkDataBody">
              ${Array.from(
                { length: 20 },
                (_, i) =>
                  `<label class="choiceRow"><input type="checkbox"><span>Exclude Day ${
                    i + 1
                  }</span></label>`,
              ).join("")}
              <div class="actions">
                <button type="button" class="secondary" data-reach="clear-exclusions">
                  Clear every exclusion
                </button>
              </div>
            </div>
          </details>
        </div></div>
      </div>`,
    ),
    bands: BAND_CAPS,
  },
  {
    name: "dialogues: a long Download dialogue keeps its footer on screen",
    body:
      shell(
        `<div class="ttArea"><div class="ttAreaHead" data-band="ttAreaHead"></div>
        <div class="ttScreen"><h2>Saved timetables</h2></div></div>`,
      ) +
      `<dialog class="confirm ttDownload" data-modal>
        <h3>Download timetable</h3>
        <div class="confirmBody">
          ${Array.from(
            { length: 40 },
            (_, i) =>
              `<fieldset class="ttDownloadGroup"><legend>Question ${i + 1}</legend>
             <label><input type="radio" name="q${i}"> One option</label>
             <label><input type="radio" name="q${i}"> Another option</label></fieldset>`,
          ).join("")}
        </div>
        <div class="actions">
          <button type="button" class="primary" data-reach="dialog-confirm">Choose a file</button>
          <button type="button" class="secondary" data-reach="dialog-cancel">Cancel</button>
        </div>
      </dialog>`,
    bands: {},
  },
  {
    name: "constraints: the last rule of a long list is reachable",
    body: shell(
      `<div class="constraintArea">
        <div class="constraintHead"><h2>Constraints</h2></div>
        ${Array.from(
          { length: 31 },
          (_, i) =>
            `<section class="ttPanel"><h3>Rule ${i + 1}</h3><p>A sentence about the rule.</p>
           <button type="button" class="secondary"${
             i === 30 ? ' data-reach="last-rule-configure"' : ""
           }>Configure</button></section>`,
        ).join("")}
      </div>`,
    ),
    bands: BAND_CAPS,
  },
];
