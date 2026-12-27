/**
 * The consolidated lesson workbook: five sheets, one review, one transaction.
 *
 * ## Why this exists beside the one-kind import
 *
 * Configuring a school's lessons means courses, class sections, who teaches each one, who
 * attends it, and how often it meets — five record types with a dependency chain running
 * through them. Entering them one kind at a time means five files and five trips through the
 * five-step import, in an order a school has to get right. The workbook is the same five
 * imports as one file, in the order Evara applies them.
 *
 * ## Three steps, not five
 *
 * Choose the file, review every sheet, apply. The **mapping step is gone**, and that is the
 * one real difference: five column mappers is five times the work of correcting five
 * headings, and the headings in question are Evara's own, in a file Evara wrote. So a sheet
 * whose headings do not carry a required column is reported as *missing that column*, and
 * the remedy is the workbook this screen hands out.
 *
 * A school with an unusual file still has the one-kind import, which has the full mapper.
 * That is the escape hatch, and it is why dropping the mapper here costs nothing.
 *
 * ## Everything it promises is the backend's
 *
 * Nothing is written until Apply. Every sheet or none of them. A sheet the file does not
 * hold changes nothing. A plan that has moved since the preview is refused with nothing
 * written. This screen renders those answers; it does not compute any of them — see
 * `tests_import.rs`' workbook suite, which proves each one over the change feed and the row
 * counts.
 */
import { useCallback, useEffect, useState } from "react";

import { save as saveDialog } from "@tauri-apps/plugin-dialog";

import type {
  PlannedRow,
  School,
  SheetPlan,
  WorkbookPlan,
  WorkbookSourceView,
  WorkbookSummary,
} from "@evara/domain";
import {
  applyWorkbook,
  beginWorkbook,
  cancelWorkbook,
  currentWorkbook,
  prepareLessonWorkbook,
  previewWorkbook,
  saveImportFile,
} from "../../ipc/import";
import { describeSetupError, isReviewRequired } from "../../ipc/setup";
import { Banner, Loading, Panel } from "../ui/Shell";

/** A message shown above the step the user is on. */
interface Note {
  readonly tone: "ok" | "warning" | "error" | "info";
  readonly text: string;
}

/** Reads a file's bytes as base64, without the `data:` prefix a `FileReader` adds. */
function readAsBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("That file could not be read."));
    reader.onload = () => {
      const result = typeof reader.result === "string" ? reader.result : "";
      const comma = result.indexOf(",");
      if (comma < 0) {
        reject(new Error("That file could not be read."));
        return;
      }
      resolve(result.slice(comma + 1));
    };
    reader.readAsDataURL(file);
  });
}

export function LessonWorkbook(props: { school: School }) {
  const { school } = props;

  const [source, setSource] = useState<WorkbookSourceView | null>(null);
  const [plan, setPlan] = useState<WorkbookPlan | null>(null);
  const [summary, setSummary] = useState<WorkbookSummary | null>(null);
  const [note, setNote] = useState<Note | null>(null);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(true);

  // The session's *file* survives a school switch, which remounts this screen: a file is not
  // about a school, and making the user find it again would punish them for using the school
  // selector. The plan is about a school and does not survive. `ImportData` makes the same
  // split for the same reason.
  useEffect(() => {
    let live = true;
    void currentWorkbook()
      .then((held) => {
        if (live) setSource(held);
      })
      .catch(() => undefined)
      .finally(() => {
        if (live) setLoading(false);
      });
    return () => {
      live = false;
    };
  }, []);

  const resetPlan = useCallback(() => {
    setPlan(null);
    setSummary(null);
  }, []);

  const handleTemplate = useCallback(() => {
    void (async () => {
      setBusy(true);
      setNote(null);
      try {
        const prepared = await prepareLessonWorkbook(school.id);
        const path = await saveDialog({
          title: "Save the lesson workbook",
          defaultPath: prepared.fileName,
        });
        if (!path) return;
        const written = await saveImportFile(path);
        setNote({
          tone: "ok",
          text:
            prepared.rowCount === 0
              ? `${written} saved. Every sheet has its headings and one example row — fill them in and bring the file back.`
              : `${written} saved — ${prepared.rowCount} ${prepared.rowCount === 1 ? "row" : "rows"} across its sheets. Change what you need to and bring it back; the rest comes back unchanged.`,
        });
      } catch (error: unknown) {
        setNote({ tone: "error", text: describeSetupError(error) });
      } finally {
        setBusy(false);
      }
    })();
  }, [school.id]);

  const handleFile = useCallback(
    (file: File) => {
      void (async () => {
        setBusy(true);
        setNote(null);
        resetPlan();
        try {
          const base64 = await readAsBase64(file);
          const read = await beginWorkbook(file.name, base64);
          setSource(read);
          const missing = read.sheets.filter(
            (sheet) => sheet.unmatchedRequired.length > 0,
          );
          if (missing.length > 0) {
            setNote({
              tone: "warning",
              text:
                `Some sheets are missing columns Evara needs: ${missing
                  .map(
                    (sheet) => `${sheet.label} (${sheet.unmatchedRequired.join(", ")})`,
                  )
                  .join("; ")}. ` +
                "Download the workbook above and copy your values into it, or import those record types one at a time, where you can say which column is which.",
            });
          }
        } catch (error: unknown) {
          setSource(null);
          setNote({ tone: "error", text: describeSetupError(error) });
        } finally {
          setBusy(false);
        }
      })();
    },
    [resetPlan],
  );

  const handlePreview = useCallback(() => {
    void (async () => {
      setBusy(true);
      setNote(null);
      setSummary(null);
      try {
        const built = await previewWorkbook(school.id, []);
        setPlan(built);
        setNote(
          built.counts.conflict + built.counts.invalid > 0
            ? {
                tone: "warning",
                text: "Some rows need attention before this workbook can be applied. Correct them in the file and choose it again.",
              }
            : { tone: "info", text: "Nothing has been written. Review the sheets below." },
        );
      } catch (error: unknown) {
        setPlan(null);
        setNote({ tone: "error", text: describeSetupError(error) });
      } finally {
        setBusy(false);
      }
    })();
  }, [school.id]);

  const handleApply = useCallback(() => {
    if (!plan) return;
    void (async () => {
      setBusy(true);
      setNote(null);
      try {
        const applied = await applyWorkbook(school.id, [], plan.fingerprint);
        setSummary(applied);
        setPlan(null);
        setNote({
          tone: "ok",
          text: `Imported. ${applied.created} created, ${applied.updated} changed, ${applied.unchanged} already as the file said.`,
        });
      } catch (error: unknown) {
        if (isReviewRequired(error)) {
          // Nothing was written. The honest answer is to say so and re-read, rather than
          // reporting a failure the user cannot act on.
          setPlan(null);
          setNote({
            tone: "warning",
            text: "This campus file changed while the workbook was being reviewed, so nothing was imported. Review it again.",
          });
        } else {
          setNote({ tone: "error", text: describeSetupError(error) });
        }
      } finally {
        setBusy(false);
      }
    })();
  }, [plan, school.id]);

  const handleClose = useCallback(() => {
    void (async () => {
      await cancelWorkbook().catch(() => undefined);
      setSource(null);
      resetPlan();
      setNote(null);
    })();
  }, [resetPlan]);

  if (loading) return <Loading what="the lesson workbook" />;

  return (
    <div className="section">
      <header className="sectionIntro">
        <h3>Lesson workbook</h3>
        <p>
          One file for the five things a lesson is made of — the course, its class sections,
          who teaches each one, who attends it, and how often it meets. Evara applies the
          sheets in that order, in one go, so a class section may name a course this same
          workbook adds.
        </p>
        <p className="muted">
          <strong>Nothing is written until you apply it</strong>, and then it is every sheet
          or none of them. Sheets you do not need can be deleted or left empty.
        </p>
      </header>

      {note && <Banner tone={note.tone}>{note.text}</Banner>}

      <Panel
        title="1 — Start from this school's workbook"
        note="Filled in with what this school already holds, so it is something to revise rather than retype."
      >
        <p className="importActions">
          <button type="button" disabled={busy} onClick={handleTemplate}>
            Download the lesson workbook
          </button>
        </p>
      </Panel>

      <Panel
        title="2 — Choose the filled-in workbook"
        note="An .xlsx workbook. Each sheet is found by its name, which is the record type it holds."
      >
        <input
          id="workbook-file"
          type="file"
          accept=".xlsx"
          disabled={busy}
          onChange={(event) => {
            const file = event.target.files?.[0];
            if (file) handleFile(file);
          }}
        />
        {source && (
          <>
            <p className="muted">
              Reading <strong>{source.fileName}</strong>.
            </p>
            <SheetSummary sheets={source.sheets} />
            <p className="importActions">
              <button type="button" disabled={busy} onClick={handlePreview}>
                Preview every sheet
              </button>
              <button type="button" disabled={busy} onClick={handleClose}>
                Choose another file
              </button>
            </p>
          </>
        )}
      </Panel>

      {plan && (
        <Panel
          title="3 — Review, then apply"
          note="Still nothing written. Apply is unavailable while any row needs a decision."
        >
          <PlanTotals plan={plan} />
          {plan.sheets.map((sheet) => (
            <SheetReview key={sheet.kind} sheet={sheet} />
          ))}
          <p className="importActions">
            <button
              type="button"
              disabled={busy || blocked(plan)}
              title={
                blocked(plan)
                  ? "Some rows still need attention — see the sheets above."
                  : undefined
              }
              onClick={handleApply}
            >
              Import {plan.counts.create + plan.counts.update} records
            </button>
          </p>
        </Panel>
      )}

      {summary && (
        <Panel title="Imported" note="Every sheet, in one transaction.">
          <ul className="workbookSheets">
            {summary.sheets.map((sheet) => (
              <li key={sheet.kind}>
                <strong>{sheet.kind}</strong> — {sheet.created} created, {sheet.updated}{" "}
                changed, {sheet.unchanged} unchanged
              </li>
            ))}
          </ul>
          {summary.absent.length > 0 && (
            <p className="muted">
              The workbook had no sheet for: {summary.absent.join(", ")}. Nothing was changed
              for those.
            </p>
          )}
        </Panel>
      )}
    </div>
  );
}

/**
 * Whether the workbook still holds something a human has to answer.
 *
 * The same predicate `ImportData` applies to a single plan, over the workbook's added-up
 * counts — and it is all of it or none of it: one sheet's unanswered row blocks the whole
 * workbook, because the sheets that would apply are the ones the blocked sheet refers to.
 * `WorkbookPlan::can_apply` is the backend's half of the same answer, and the one the apply
 * path actually enforces.
 */
function blocked(plan: WorkbookPlan): boolean {
  return plan.counts.invalid > 0 || plan.counts.conflict > 0;
}

/** What the file turned out to hold, sheet by sheet, before anything is planned. */
function SheetSummary(props: { sheets: WorkbookSourceView["sheets"] }) {
  return (
    <ul className="workbookSheets">
      {props.sheets.map((sheet) => (
        <li key={sheet.kind}>
          <strong>{sheet.label}</strong>{" "}
          {sheet.present ? (
            <>
              — {sheet.rowCount} {sheet.rowCount === 1 ? "row" : "rows"}
              {sheet.truncatedAt !== null && (
                <> (stopped at row {sheet.truncatedAt} — the file is longer than Evara reads)</>
              )}
              {sheet.unmatchedRequired.length > 0 && (
                <> — missing {sheet.unmatchedRequired.join(", ")}</>
              )}
            </>
          ) : (
            <span className="muted"> — no sheet in this file, so nothing changes for it</span>
          )}
        </li>
      ))}
    </ul>
  );
}

/** The whole workbook's tally. */
function PlanTotals(props: { plan: WorkbookPlan }) {
  const { counts } = props.plan;
  return (
    <p className="muted">
      {counts.create} to create, {counts.update} to change, {counts.unchanged} already as the
      file says, {counts.skipped} left alone
      {counts.conflict > 0 && <>, {counts.conflict} needing a decision</>}
      {counts.invalid > 0 && <>, {counts.invalid} that cannot be imported</>}
      {counts.warnings > 0 && <> — and {counts.warnings} worth reading</>}.
    </p>
  );
}

/** One sheet's rows, with the ones that need attention first. */
function SheetReview(props: { sheet: SheetPlan }) {
  const { sheet } = props;
  if (!sheet.present || !sheet.plan) {
    return (
      <p className="muted">
        <strong>{sheet.kind}</strong> — no sheet in this file.
      </p>
    );
  }

  // The rows worth reading, and nothing else: a school reviewing five sheets at once cannot
  // read four hundred unchanged rows, and the counts above already say how many there were.
  const notable = sheet.plan.rows.filter(
    (row: PlannedRow) => row.action !== "unchanged" || row.findings.length > 0,
  );

  return (
    <details className="bulkData">
      <summary>
        {sheet.kind} — {sheet.plan.counts.create} to create, {sheet.plan.counts.update} to
        change, {sheet.plan.counts.unchanged} unchanged
      </summary>
      <div className="bulkDataBody">
        {notable.length === 0 ? (
          <p className="muted">Every row of this sheet is already as the project says.</p>
        ) : (
          <table className="importRows">
            <thead>
              <tr>
                <th scope="col">Row</th>
                <th scope="col">What it says</th>
                <th scope="col">What would happen</th>
                <th scope="col">Notes</th>
              </tr>
            </thead>
            <tbody>
              {notable.map((row: PlannedRow) => (
                <tr key={row.line}>
                  <td>{row.line}</td>
                  <td>{row.sourceLabel}</td>
                  <td>{row.action}</td>
                  <td>
                    {row.findings.map((finding, index) => (
                      <p key={index} className={finding.severity === "error" ? "" : "muted"}>
                        {finding.message}
                      </p>
                    ))}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </details>
  );
}
