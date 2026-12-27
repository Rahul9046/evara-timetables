/**
 * The import, export and template actions a configuration screen offers.
 *
 * One component, rendered by the shell on every setup section that has an importable record
 * type, so the three actions sit where a school looks for them — above the records they are
 * about — rather than only on a separate **Import data** screen a school has to know exists.
 * That was the gap manual acceptance testing found: the feature was there and nobody could
 * see it.
 *
 * ## It decides nothing, and it imports nothing
 *
 * **Export** and **Blank template** complete here, because both are the same two steps: ask
 * the backend to prepare bytes, then hand it a path from an OS save dialogue. No content
 * crosses from this window in either direction — see `ImportData`'s header for why a path is
 * involved in the saving direction only.
 *
 * **Import** does not complete here. It sends the user to the import section with this kind
 * already chosen, because importing is a five-step review — choose the file, map the
 * columns, read the plan, answer the questions, apply — and a button that started one in
 * place would either be a second copy of that workflow or a worse one. The one thing it
 * carries over is the kind, so nobody is asked a question they have just answered.
 *
 * ## Why it is collapsed
 *
 * A `<details>`, shut by default. These are the actions a school reaches for twice — once
 * when setting up and once when something changes — and the screen below is the one it uses
 * every day. Open by default, five buttons and a selector would push the actual records
 * down the page for everybody.
 */
import { useCallback, useEffect, useMemo, useState } from "react";

import { save as saveDialog } from "@tauri-apps/plugin-dialog";

import type { ImportKind, ImportKindView, TemplateKindFormat } from "@evara/domain";
import {
  importKinds,
  prepareExport,
  prepareImportTemplate,
  saveImportFile,
} from "../../ipc/import";
import { describeSetupError } from "../../ipc/setup";
import { Banner } from "../ui/Shell";

/** What this row has to say after an action, if anything. */
interface Note {
  readonly tone: "ok" | "error";
  readonly text: string;
}

export function BulkDataBar(props: {
  /**
   * The record types this section covers, in the order a school would import them.
   *
   * Never empty — the shell does not render the bar at all for a section with nothing to
   * import, so there is no "no record types" state to design.
   */
  readonly kinds: readonly ImportKind[];
  /** The school an export reads. */
  readonly schoolId: string;
  /** Sends the user to the import section with the chosen kind. */
  readonly onImport: (kind: ImportKind) => void;
}) {
  const { kinds, schoolId, onImport } = props;

  const [kind, setKind] = useState<ImportKind>(kinds[0] ?? "teachers");
  const [views, setViews] = useState<readonly ImportKindView[] | null>(null);
  const [note, setNote] = useState<Note | null>(null);
  const [busy, setBusy] = useState(false);

  // The labels and the prerequisites are the backend's answer, read once. A second list of
  // thirty names here would be a second thing to keep in step, and the one that drifted
  // would be this one — nothing fails when a label is stale.
  useEffect(() => {
    let live = true;
    void importKinds()
      .then((list) => {
        if (live) setViews(list);
      })
      // A failure here costs the labels and nothing else: the buttons still work, because
      // what they send is the kind and not its name. Reporting it would be an error banner
      // about cosmetics on a screen the user came to for something else.
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, []);

  const mine = useMemo(
    () =>
      kinds.map((wanted) => ({
        kind: wanted,
        view: views?.find((candidate) => candidate.kind === wanted) ?? null,
      })),
    [kinds, views],
  );
  const chosen = mine.find((entry) => entry.kind === kind)?.view ?? null;

  const download = useCallback(
    (what: "template" | "export", format: TemplateKindFormat) => {
      void (async () => {
        setBusy(true);
        setNote(null);
        try {
          const prepared =
            what === "template"
              ? { fileName: await prepareImportTemplate(kind, format), rowCount: null }
              : await prepareExport(schoolId, kind, format);
          const path = await saveDialog({
            title: what === "template" ? "Save the import template" : "Save the export",
            defaultPath: prepared.fileName,
          });
          if (!path) return;
          const written = await saveImportFile(path);
          setNote({ tone: "ok", text: confirmation(written, prepared.rowCount) });
        } catch (error: unknown) {
          setNote({ tone: "error", text: describeSetupError(error) });
        } finally {
          setBusy(false);
        }
      })();
    },
    [kind, schoolId],
  );

  return (
    <details className="bulkData">
      <summary>Import or export these records as a spreadsheet</summary>

      <div className="bulkDataBody">
        {mine.length > 1 && (
          <div className="importKinds">
            <label htmlFor="bulk-kind">Record type</label>
            <select
              id="bulk-kind"
              value={kind}
              disabled={busy}
              onChange={(event) => {
                setKind(event.target.value as ImportKind);
                setNote(null);
              }}
            >
              {mine.map((entry) => (
                <option key={entry.kind} value={entry.kind}>
                  {entry.view?.label ?? entry.kind}
                </option>
              ))}
            </select>
          </div>
        )}

        <p className="bulkDataActions">
          <button type="button" disabled={busy} onClick={() => onImport(kind)}>
            Import from a spreadsheet…
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => download("export", "workbook")}
          >
            Export (Excel)
          </button>
          <button type="button" disabled={busy} onClick={() => download("export", "csv")}>
            Export (CSV)
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => download("template", "workbook")}
          >
            Blank template (Excel)
          </button>
          <button type="button" disabled={busy} onClick={() => download("template", "csv")}>
            Blank template (CSV)
          </button>
        </p>

        <p className="muted">
          An export is written in the same shape as the template, so you can export what this
          school holds, change what you need to, and import the file straight back — every
          row you did not touch comes back as unchanged. <strong>Nothing is written to this
          campus file</strong> until you review an import and apply it.
        </p>
        {chosen?.dependsOn && (
          <p className="muted">
            Importing {chosen.label.toLowerCase()} needs {chosen.dependsOn} to exist already.
            Rows naming something Evara does not hold are reported — nothing is invented to
            fill the gap.
          </p>
        )}
        {note && <Banner tone={note.tone}>{note.text}</Banner>}
      </div>
    </details>
  );
}

/**
 * What to say once a file is on disk.
 *
 * A template has no row count, and an export's count of **nought** is an answer rather than
 * a failure: a school with none of a kind gets the headings, which are what tell somebody
 * what to type. Saying so beats handing over an apparently empty file.
 */
function confirmation(written: string, rowCount: number | null): string {
  if (rowCount === null) {
    return `${written} saved. Fill it in, keeping the headings as they are, then import it.`;
  }
  if (rowCount === 0) {
    return `${written} saved. This school holds none of these yet, so the file has the headings and no rows — fill them in and import it back.`;
  }
  return `${written} saved — ${rowCount} ${rowCount === 1 ? "row" : "rows"}.`;
}
