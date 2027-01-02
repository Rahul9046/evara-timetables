/**
 * Lines and lesson relationships: what has to run together, and what has to run apart.
 *
 * ## What a line is
 *
 * A named set of lessons that run at the **same time**. It is what an option block is built
 * on: Year 11 Line A holds Chemistry, Economics and Art, every student takes one of them, and
 * the three must be timetabled together or the choice is not a choice.
 *
 * It is **not** sectioning. Nothing here allocates a child to an option — that is post-MVP —
 * and this screen never asks which student takes what. A line says *"these lessons run
 * together"* and nothing else.
 *
 * ## Lessons are paired in order, which the screen has to say out loud
 *
 * Three options meeting twice a cycle is **two** simultaneity groups of three, not six pairs:
 * the first lesson of each member runs with the first of the others, the second with the
 * second. Where one member meets more often than the rest, the surplus is paired with nothing
 * and is not held to the line. That is reported before a solve rather than hidden, and the
 * panel says so where a school can act on it — when it is adding members.
 *
 * ## Five relationships, and the one that is ordered
 *
 * `CONSECUTIVE` is the only kind for which the two sides mean different things, so its form
 * says which lesson is first. For the other four, `(A, B)` and `(B, A)` are the same statement
 * and the backend stores one row — the mirror is refused as a duplicate rather than silently
 * accepted as a second rule.
 *
 * The kinds, their names and their descriptions come from the backend
 * (`setup_relationship_kinds`). Nothing here restates them: a screen that invented its own
 * wording would drift from the finding the engine produces, which is the rule M13 established
 * for the Constraints area.
 *
 * ## There is no "edit a relationship"
 *
 * A relationship is a statement about two lessons and a kind, and changing any of the three
 * makes it a different statement. So it is created and deleted, never edited — and Edit is
 * disabled with that as its reason rather than opening a form that would refuse every save.
 */
import { useCallback, useMemo, useState } from "react";

import type {
  ClassSectionView,
  CourseView,
  LessonRelationship,
  LessonRelationshipInput,
  Line,
  LineDependents,
  LineInput,
  LineMemberView,
  RelationshipKindView,
  School,
} from "@evara/domain";
import {
  addLineMember,
  createLine,
  createRelationship,
  deleteLine,
  deleteRelationship,
  lineDependents,
  listLineMembers,
  listLines,
  listRelationships,
  relationshipKinds,
  removeLineMember,
} from "../../ipc/relationships";
import {
  describeSetupError,
  isConflict,
  listClassSections,
  listCourses,
} from "../../ipc/setup";
import { CrudPanel, type CrudSpec } from "../ui/CrudPanel";
import { Banner, ConfirmDialog, EmptyState, Loading } from "../ui/Shell";
import { problems, required, text, textOrNull, type Draft } from "../validation";
import type { SetupContext } from "./SchoolSetup";
import { useList } from "./useList";

/** One lesson of this school, with the name a picker needs. */
interface LessonChoice {
  readonly id: string;
  readonly label: string;
}

/**
 * Every class section of one school, labelled "Subject — Course — Section".
 *
 * Read as courses, then sections per course, because that is the shape the backend offers:
 * a section belongs to a course and a course to a subject, and there is deliberately no
 * per-school section list that would have to flatten the chain somewhere.
 */
function useLessons(schoolId: string) {
  const loadCourses = useCallback(() => listCourses(schoolId), [schoolId]);
  const courses = useList<CourseView>(loadCourses);

  const [lessons, setLessons] = useState<readonly LessonChoice[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const key = useMemo(
    () => (courses.items ?? []).map((course) => course.course.id).join(","),
    [courses.items],
  );

  const reload = useCallback(() => {
    if (courses.items === null) return;
    const held = courses.items;
    Promise.all(held.map((course) => listClassSections(schoolId, course.course.id)))
      .then((batches) => {
        const found: LessonChoice[] = [];
        batches.forEach((batch: ClassSectionView[], at: number) => {
          const course = held[at];
          if (course === undefined) return;
          for (const view of batch) {
            found.push({
              id: view.section.id,
              label: `${course.subject.name} — ${course.course.name} — ${view.section.name}`,
            });
          }
        });
        found.sort((a, b) => a.label.localeCompare(b.label));
        setLessons(found);
        setError(null);
      })
      .catch((cause: unknown) => setError(describeSetupError(cause)));
    // `key` is the dependency that matters: the course identifiers, not the array object.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, courses.items, schoolId]);

  useMemo(() => reload(), [reload]);

  return { lessons, error, loading: courses.items === null };
}

/** Runs one mutation, keeping a conflict distinguishable from everything else. */
function useMutation(refresh: () => void) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [stale, setStale] = useState<string | null>(null);

  const run = useCallback(
    (work: () => Promise<unknown>, after?: () => void) => {
      setBusy(true);
      setError(null);
      void work()
        .then(() => {
          setStale(null);
          after?.();
          refresh();
        })
        .catch((cause: unknown) => {
          if (isConflict(cause)) setStale(describeSetupError(cause));
          else setError(describeSetupError(cause));
        })
        .finally(() => setBusy(false));
    },
    [refresh],
  );

  const banners = (
    <>
      {error !== null && <Banner tone="error">{error}</Banner>}
      {stale !== null && (
        <Banner tone="warning">
          <span>{stale}</span>{" "}
          <button
            type="button"
            className="linkish"
            onClick={() => {
              setStale(null);
              refresh();
            }}
          >
            Reload
          </button>
        </Banner>
      )}
    </>
  );

  return { busy, run, banners };
}

/** The section where a school says what runs together and what runs apart. */
export function LessonStructures(props: { school: School; context?: SetupContext }) {
  const { school } = props;
  const openSection = props.context?.openSection;
  const lessons = useLessons(school.id);
  const [chosen, setChosen] = useState<Line | null>(null);

  return (
    <>
      <p className="muted">
        Two kinds of statement about lessons that already exist. A <strong>line</strong> holds
        several lessons at the same time, which is what an option block needs. A{" "}
        <strong>relationship</strong> says that two lessons run one after another, together, or
        apart.
      </p>
      {lessons.error !== null && (
        <Banner tone="warning">This school&rsquo;s lessons could not be loaded: {lessons.error}</Banner>
      )}
      {!lessons.loading && (lessons.lessons ?? []).length === 0 && (
        <EmptyState title="This school has no lessons yet">
          <p className="muted">
            A line and a relationship are both statements <em>about</em> lessons, so there is
            nothing to say until there are some. Add courses and class sections under{" "}
            <strong>Lessons</strong> first.
            {openSection !== undefined && (
              <>
                {" "}
                <button type="button" className="linkish" onClick={() => openSection("lessons")}>
                  Open Lessons
                </button>
              </>
            )}
          </p>
        </EmptyState>
      )}

      <Lines school={school} chosen={chosen} onChoose={setChosen} />
      {chosen !== null && (
        <LineMembers
          school={school}
          line={chosen}
          lessons={lessons.lessons ?? []}
          onChanged={() => setChosen({ ...chosen })}
        />
      )}
      <Relationships school={school} lessons={lessons.lessons ?? []} />
    </>
  );
}

// ------------------------------------------------------------------------------- lines

function Lines(props: {
  school: School;
  chosen: Line | null;
  onChoose: (line: Line | null) => void;
}) {
  const { school, chosen, onChoose } = props;
  const [reports, setReports] = useState<ReadonlyMap<string, LineDependents>>(new Map());

  const noteDependents = useCallback((id: string) => {
    void lineDependents(id)
      .then((report) => setReports((current) => new Map(current).set(id, report)))
      // A failed count is not worth a banner: the delete still works and the only thing lost
      // is the member count arriving a moment earlier.
      .catch(() => undefined);
  }, []);

  const spec: CrudSpec<Line, LineInput> = {
    noun: "line",
    plural: "lines",
    title: "Lines",
    columns: [
      { header: "Name", render: (row) => row.name },
      { header: "Code", render: (row) => row.code ?? "—" },
      {
        header: "Lessons in it",
        numeric: true,
        render: (row) => {
          const held = reports.get(row.id)?.members;
          return held === undefined ? <span className="absent">—</span> : String(held);
        },
      },
    ],
    fields: [
      {
        kind: "text",
        key: "name",
        label: "Line name",
        required: true,
        placeholder: "Year 11 Line A",
        hint: "Unique within this school. Whatever this school calls its option blocks.",
      },
      {
        kind: "text",
        key: "code",
        label: "Line code",
        hint: "Optional. Unique within this school when given — for a report with no room for the full name.",
      },
    ],
    describe: (row) => row.name,
    validate: (draft: Draft) => problems([["name", required(text(draft, "name"), "Line name")]]),
    toDraft: (row) => ({ name: row?.name ?? "", code: row?.code ?? "" }),
    toInput: (draft) => ({
      schoolId: school.id,
      name: text(draft, "name"),
      code: textOrNull(draft, "code"),
    }),
    list: () =>
      listLines(school.id).then((rows) => {
        for (const row of rows) noteDependents(row.id);
        return rows;
      }),
    create: (input) => createLine(input),
    update: (row, input) => updateLineRow(school.id, row, input),
    remove: (row) => deleteLine(school.id, row.id, row.rev),
    emptyHint: (
      <>
        No lines yet. Add one where a group of lessons has to run at the same time — the
        options a student chooses between.
        <br />
        A line is not sectioning: it says the lessons run together, and never which student
        takes which.
      </>
    ),
    deleteNote: (row) => {
      const held = reports.get(row.id)?.members ?? 0;
      if (held === 0) return null;
      return (
        <p className="muted">
          {held === 1 ? "1 lesson is" : `${held} lessons are`} in this line. They will no
          longer be held together — the lessons themselves, their teachers and their rooms are
          untouched.
        </p>
      );
    },
    // `RowAction::label` is a plain string rather than a function of the row, so the button
    // reads the same on every row and the *panel below* is what shows which line is open.
    // Toggling the label per row would be the one place in this screen a reader had to work
    // out which of several identical buttons was the active one.
    rowActions: [
      {
        label: "Lessons…",
        onClick: (row) => onChoose(chosen?.id === row.id ? null : row),
      },
    ],
  };

  return <CrudPanel spec={spec} />;
}

/** Renames a line, keeping the revision the panel read it at as the precondition. */
function updateLineRow(schoolId: string, row: Line, input: LineInput): Promise<Line> {
  return import("../../ipc/relationships").then((module) =>
    module.updateLine(schoolId, row.id, input, row.rev),
  );
}

// ---------------------------------------------------------------------- line membership

function LineMembers(props: {
  school: School;
  line: Line;
  lessons: readonly LessonChoice[];
  onChanged: () => void;
}) {
  const { school, line, lessons, onChanged } = props;
  const lineId = line.id;

  const loadMembers = useCallback(() => listLineMembers(lineId), [lineId]);
  const members = useList<LineMemberView>(loadMembers);

  const refresh = useCallback(() => {
    members.reload();
    onChanged();
  }, [members, onChanged]);

  const { busy, run, banners } = useMutation(refresh);
  const [picked, setPicked] = useState("");
  const [pending, setPending] = useState<LineMemberView | null>(null);

  const addable = useMemo(() => {
    const present = new Set((members.items ?? []).map((entry) => entry.member.classSectionId));
    return lessons.filter((lesson) => !present.has(lesson.id));
  }, [members.items, lessons]);

  return (
    <div className="crudPanel">
      <div className="panelHead">
        <h3>Lessons in {line.name}</h3>
      </div>

      <p className="muted">
        Every lesson here runs at the same time as the others. Lessons are paired{" "}
        <strong>in order</strong>: the first lesson of each one runs with the first of the
        others, the second with the second, and so on. A lesson that meets more often than the
        rest has its extra occurrences left free, which Evara reports before it generates.
      </p>

      {banners}
      {members.error !== null && <Banner tone="error">{members.error}</Banner>}

      {members.items === null ? (
        <Loading what="the lessons in this line" />
      ) : members.items.length === 0 ? (
        <EmptyState title="Nothing is in this line yet">
          <p>
            Add two or more lessons. A line with fewer than two holds nothing together, which
            Evara reports rather than treats as an error — a half-built line is ordinary.
          </p>
        </EmptyState>
      ) : (
        <>
          <div className="tableScroll">
            <table className="dataTable">
              <caption className="srOnly">Lessons held together by this line</caption>
              <thead>
                <tr>
                  <th scope="col">Subject</th>
                  <th scope="col">Course</th>
                  <th scope="col">Lesson</th>
                  <th scope="col">
                    <span className="srOnly">Actions</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {members.items.map((entry) => (
                  <tr key={entry.member.id}>
                    <td>{entry.subjectName}</td>
                    <td>{entry.courseName}</td>
                    <td>{entry.sectionName}</td>
                    <td className="rowActions">
                      <button
                        type="button"
                        className="linkish danger"
                        disabled={busy}
                        onClick={() => setPending(entry)}
                      >
                        Remove
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {members.items.length === 1 && (
            <p className="panelNote" role="note">
              One lesson is not a line. Add at least one more, or this line will hold nothing
              together.
            </p>
          )}
        </>
      )}

      <div className="actions">
        <label className="field">
          <span className="fieldLabel">Add a lesson to this line</span>
          <select
            value={picked}
            onChange={(event) => setPicked(event.target.value)}
            disabled={busy || addable.length === 0}
            aria-label="Lesson to add to this line"
          >
            <option value="">
              {addable.length === 0
                ? "Every lesson of this school is already in it"
                : "Choose a lesson…"}
            </option>
            {addable.map((lesson) => (
              <option key={lesson.id} value={lesson.id}>
                {lesson.label}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          disabled={busy || picked.length === 0}
          onClick={() =>
            run(
              () => addLineMember(school.id, { lineId, classSectionId: picked }),
              () => setPicked(""),
            )
          }
        >
          Add
        </button>
      </div>

      <ConfirmDialog
        open={pending !== null}
        title="Remove this lesson from the line?"
        confirmLabel="Remove"
        tone="danger"
        busy={busy}
        onConfirm={() => {
          if (pending === null) return;
          run(
            () => removeLineMember(school.id, lineId, pending.member.classSectionId),
            () => setPending(null),
          );
        }}
        onCancel={() => setPending(null)}
      >
        {pending !== null && (
          <>
            <p>
              <strong>{pending.sectionName}</strong> will no longer run with the other lessons
              in {line.name}.
            </p>
            <p className="muted">
              The lesson itself, its teachers, its audience and its rooms are untouched.
            </p>
          </>
        )}
      </ConfirmDialog>
    </div>
  );
}

// ------------------------------------------------------------------------ relationships

function Relationships(props: { school: School; lessons: readonly LessonChoice[] }) {
  const { school, lessons } = props;

  const loadKinds = useCallback(() => relationshipKinds(), []);
  const kinds = useList<RelationshipKindView>(loadKinds);

  const label = useCallback(
    (id: string) => lessons.find((lesson) => lesson.id === id)?.label ?? "a lesson",
    [lessons],
  );
  const kindName = useCallback(
    (key: string) => (kinds.items ?? []).find((kind) => kind.key === key)?.name ?? key,
    [kinds.items],
  );

  const lessonChoices = useMemo(
    () => lessons.map((lesson) => ({ value: lesson.id, label: lesson.label })),
    [lessons],
  );
  const kindChoices = useMemo(
    () => (kinds.items ?? []).map((kind) => ({ value: kind.key, label: kind.name })),
    [kinds.items],
  );

  const spec: CrudSpec<LessonRelationship, LessonRelationshipInput> = {
    noun: "relationship",
    plural: "relationships",
    title: "Lesson relationships",
    columns: [
      { header: "Relationship", render: (row) => kindName(row.kind) },
      { header: "First lesson", render: (row) => label(row.firstClassSectionId) },
      { header: "Second lesson", render: (row) => label(row.secondClassSectionId) },
      {
        header: "Why",
        render: (row) => (row.reason === null ? <span className="absent">—</span> : row.reason),
      },
    ],
    fields: [
      {
        kind: "select",
        key: "kind",
        label: "Relationship",
        required: true,
        choices: kindChoices,
        hint: (kinds.items ?? [])
          .map((kind) => `${kind.name}: ${kind.description}`)
          .join(" "),
      },
      {
        kind: "select",
        key: "firstClassSectionId",
        label: "First lesson",
        required: true,
        choices: lessonChoices,
        hint: "For “Runs immediately after”, this is the earlier lesson. For the other four the order does not matter, and Evara stores one row either way.",
      },
      {
        kind: "select",
        key: "secondClassSectionId",
        label: "Second lesson",
        required: true,
        choices: lessonChoices,
      },
      {
        kind: "textarea",
        key: "reason",
        label: "Why",
        hint: "Optional. Shown beside a refusal, so somebody who did not enter the relationship can see what it is for.",
      },
    ],
    describe: (row) =>
      `${kindName(row.kind)}: ${label(row.firstClassSectionId)} and ${label(row.secondClassSectionId)}`,
    validate: (draft: Draft) =>
      problems([
        ["kind", required(text(draft, "kind"), "Relationship")],
        ["firstClassSectionId", required(text(draft, "firstClassSectionId"), "First lesson")],
        [
          "secondClassSectionId",
          text(draft, "secondClassSectionId") === text(draft, "firstClassSectionId") &&
          text(draft, "firstClassSectionId") !== ""
            ? "Choose two different lessons: a lesson cannot be related to itself."
            : required(text(draft, "secondClassSectionId"), "Second lesson"),
        ],
      ]),
    toDraft: (row) => ({
      kind: row?.kind ?? "",
      firstClassSectionId: row?.firstClassSectionId ?? "",
      secondClassSectionId: row?.secondClassSectionId ?? "",
      reason: row?.reason ?? "",
    }),
    toInput: (draft) => ({
      schoolId: school.id,
      kind: text(draft, "kind"),
      firstClassSectionId: text(draft, "firstClassSectionId"),
      secondClassSectionId: text(draft, "secondClassSectionId"),
      reason: textOrNull(draft, "reason"),
    }),
    list: () => listRelationships(school.id),
    create: (input) => createRelationship(input),
    // Unreachable: `editBlockedBy` below disables Edit for every row. A relationship is a
    // statement about two lessons and a kind, and changing any of the three makes it a
    // different statement -- so it is created and deleted, never edited.
    update: () =>
      Promise.reject(
        new Error("A relationship is removed and re-added rather than edited."),
      ),
    remove: (row) => deleteRelationship(school.id, row.id, row.rev),
    addBlockedBy:
      lessons.length < 2
        ? "A relationship needs two lessons. Add class sections under Lessons first."
        : null,
    editBlockedBy: () =>
      "A relationship is removed and re-added rather than edited: changing the lessons or the kind makes it a different statement.",
    emptyHint: (
      <>
        No relationships yet. Add one where two lessons have to run one after another, at the
        same time, on the same day, or apart.
        <br />
        Each relationship pairs the two lessons&rsquo; occurrences <strong>in order</strong>,
        so a pair that meets a different number of times leaves the surplus unconstrained —
        which Evara reports before it generates.
      </>
    ),
  };

  return (
    <>
      {kinds.error !== null && (
        <Banner tone="error">The relationship kinds could not be read: {kinds.error}</Banner>
      )}
      <CrudPanel spec={spec} />
    </>
  );
}
