/**
 * Section 11 — Student groups and membership.
 *
 * ## One table for every kind of audience
 *
 * A class, a cohort, a homeroom, an elective set and a teaching set are one entity with a
 * `kind`, not five entities — `DATA-MODEL.md` §4 is explicit about it. The payoff shows up
 * the moment a lesson is taught to something: Phase 3 attaches an audience to an activity
 * once, rather than five times with four `if`s.
 *
 * ## Membership is a list, never a field on the student
 *
 * A student is in a homeroom **and** a maths set **and** an elective. The panel below is
 * therefore per-group, and the same student appears in as many groups as they belong to.
 * Anything shaped like "this student's group" would be wrong the first time a school
 * offers an option, which is to say immediately.
 *
 * ## Size and membership answer different questions
 *
 * A group's declared size is what lets a school timetable without entering students at all
 * ([ADR 0006](../../../../../docs/adr/0006-group-based-scheduling-first.md)). It is
 * therefore **not** derived from the member count and is not kept in step with it: a group
 * of 28 with four members listed is a school that has started entering students, not an
 * inconsistency to repair. The panel shows both numbers and lets them disagree, because
 * reconciling them would mean choosing which one to silently overwrite.
 *
 * ## Removing a member asks first
 *
 * Membership is the *only* record that a student was ever in a group: `enrolment` arrives
 * with Phase 3, and the change feed stores which row changed, never what it held. So a
 * mis-clicked "Remove" destroys history that nothing in the file can reconstruct, and the
 * removal is confirmed for the same reason a delete is. It reuses {@link ConfirmDialog} so
 * that what a destructive action asks is worded and behaved the same here as in
 * {@link CrudPanel}.
 *
 * ## The hierarchy is what clash detection will read
 *
 * `parentGroupId` is how a cohort and the sets it was split into are known to be the same
 * students — the sets clash with the cohort, not with each other. Nothing reads it yet;
 * it is collected now because inferring it later from names would be guesswork.
 */
import { useCallback, useEffect, useMemo, useState } from "react";

import type {
  Campus,
  GroupKind,
  School,
  Student,
  StudentGroup,
  StudentGroupInput,
  YearLevel,
} from "@evara/domain";
import {
  addGroupMember,
  countGroupMembers,
  groupClassCount,
  createStudentGroup,
  deleteStudentGroup,
  describeSetupError,
  listCampuses,
  listGroupMembers,
  listStudentGroups,
  listStudents,
  listYearLevels,
  removeGroupMember,
  updateStudentGroup,
} from "../../ipc/setup";
import { CrudPanel, type CrudSpec } from "../ui/CrudPanel";
import type { Choice } from "../ui/Field";
import { Banner, ConfirmDialog, EmptyState } from "../ui/Shell";
import {
  number,
  text,
  textOrNull,
  validateStudentGroup,
} from "../validation";
import { AvailabilityPanel } from "./AvailabilityGrid";
import { GroupRelationships } from "./GroupRelationships";
import type { SetupContext } from "./SchoolSetup";
import { useList } from "./useList";

/** The five audience kinds, labelled for people rather than for the schema. */
const KINDS: readonly { readonly value: GroupKind; readonly label: string }[] = [
  { value: "CLASS", label: "Class" },
  { value: "COHORT", label: "Cohort — a whole year or band" },
  { value: "HOMEROOM", label: "Homeroom — pastoral registration" },
  { value: "ELECTIVE_SET", label: "Elective set — those who chose an option" },
  { value: "TEACHING_SET", label: "Teaching set — formed for one subject" },
];

function kindLabel(kind: GroupKind): string {
  // The short half of the label; the explanation belongs in the form, not the table.
  const found = KINDS.find((entry) => entry.value === kind)?.label ?? kind;
  return found.split(" — ")[0] ?? kind;
}

export function StudentGroups(props: { school: School; context?: SetupContext }) {
  const { school } = props;
  const openSection = props.context?.openSection;
  const [selected, setSelected] = useState<StudentGroup | null>(null);

  const loadCampuses = useCallback(() => listCampuses(school.id), [school.id]);
  const campuses = useList<Campus>(loadCampuses);

  const loadYearLevels = useCallback(() => listYearLevels(school.id), [school.id]);
  const yearLevels = useList<YearLevel>(loadYearLevels);

  const loadGroups = useCallback(() => listStudentGroups(school.id), [school.id]);
  const groups = useList<StudentGroup>(loadGroups);

  /**
   * How many students are listed in each group, for the delete confirmation.
   *
   * Asked of the backend per group rather than counted from a member list the screen does
   * not hold, and asked up front rather than when Delete is pressed: a confirmation that
   * has to wait for a round trip either flickers or asks before it knows, and the number
   * is the whole reason the dialogue is worth reading.
   */
  const [memberCounts, setMemberCounts] = useState<Readonly<Record<string, number>>>({});

  /**
   * How many class sections each group attends, for the same confirmation.
   *
   * Stage C's addition, and the reason the delete can now be *refused* rather than merely
   * explained: a group attending three class sections is the audience of three lessons,
   * and `delete_student_group` refuses while any remain. Read up front for the same reason
   * the member counts are — a dialogue that decides whether to offer a destructive button
   * cannot wait for a round trip.
   */
  const [classCounts, setClassCounts] = useState<Readonly<Record<string, number>>>({});

  useEffect(() => {
    const rows = groups.items;
    if (!rows || rows.length === 0) return;
    let live = true;
    void Promise.all(
      rows.map((group) =>
        countGroupMembers(group.id).then(
          (count) => [group.id, count] as const,
          // A count that cannot be read must not take the screen with it. The
          // confirmation falls back to its wording without a number.
          () => null,
        ),
      ),
    ).then((pairs) => {
      if (!live) return;
      setMemberCounts(Object.fromEntries(pairs.filter((pair) => pair !== null)));
    });
    return () => {
      live = false;
    };
  }, [groups.items]);

  useEffect(() => {
    const rows = groups.items;
    if (!rows || rows.length === 0) return;
    let live = true;
    void Promise.all(
      rows.map((group) =>
        groupClassCount(group.id).then(
          (count) => [group.id, count] as const,
          () => null,
        ),
      ),
    ).then((pairs) => {
      if (!live) return;
      setClassCounts(Object.fromEntries(pairs.filter((pair) => pair !== null)));
    });
    return () => {
      live = false;
    };
  }, [groups.items]);

  const campusChoices: readonly Choice[] = useMemo(
    () => (campuses.items ?? []).map((campus) => ({ value: campus.id, label: campus.name })),
    [campuses.items],
  );

  const yearChoices: readonly Choice[] = useMemo(
    () => (yearLevels.items ?? []).map((year) => ({ value: year.id, label: year.name })),
    [yearLevels.items],
  );

  /**
   * Every group, as parent choices.
   *
   * Not filtered to exclude the one being edited. Filtering would catch only the one-step
   * loop, which the schema's `CHECK` already refuses, while the real rule — no cycle
   * anywhere in the ancestry — is walked by the repository before any write. Half a rule
   * in the view layer is the second copy `CLAUDE.md` forbids, and the half it leaves out
   * is the half that matters.
   */
  const parentChoices: readonly Choice[] = useMemo(
    () => (groups.items ?? []).map((group) => ({ value: group.id, label: group.name })),
    [groups.items],
  );

  /**
   * Which groups something is split out of.
   *
   * The parent edge read the other way round, from the list the screen already has. It
   * decides only whether the disjointness column says anything for a row; the *engine*
   * decides what the answer means, and `Hierarchy::unanswered_parents` is the one place
   * that asks which declarations are outstanding.
   */
  const hasChildren = useMemo(
    () =>
      new Set(
        (groups.items ?? [])
          .map((group) => group.parentGroupId)
          .filter((id): id is string => id !== null),
      ),
    [groups.items],
  );

  const spec: CrudSpec<StudentGroup, StudentGroupInput> = {
    noun: "student group",
    plural: "student groups",
    title: "Student groups",
    columns: [
      { header: "Name", render: (row) => row.name },
      { header: "Kind", render: (row) => kindLabel(row.kind) },
      { header: "Code", render: (row) => row.code ?? "—" },
      {
        header: "Year",
        render: (row) =>
          (yearLevels.items ?? []).find((year) => year.id === row.yearLevelId)?.name ?? "—",
      },
      {
        header: "Declared size",
        render: (row) => (row.size === null ? "From members" : String(row.size)),
        numeric: true,
      },
      /*
       * Shown only for a group that has subdivisions, because the question is only about
       * those — a column reading "Not stated" against every leaf group would be forty
       * rows of noise about a question none of them is being asked.
       */
      {
        header: "Subdivisions share students?",
        render: (row) =>
          !hasChildren.has(row.id) ? (
            <span className="muted">—</span>
          ) : row.childrenAreDisjoint === null ? (
            <span className="needsAnswer">Not stated</span>
          ) : row.childrenAreDisjoint ? (
            "No"
          ) : (
            "Yes"
          ),
      },
    ],
    fields: [
      { kind: "text", key: "name", label: "Name", required: true, placeholder: "Grade 8A" },
      {
        kind: "select",
        key: "kind",
        label: "Kind",
        required: true,
        choices: KINDS.map((entry) => ({ value: entry.value, label: entry.label })),
      },
      { kind: "text", key: "code", label: "Code", hint: "Optional, unique within the school." },
      {
        kind: "select",
        key: "yearLevelId",
        label: "Year level",
        emptyLabel: "No year level",
        choices: yearChoices,
      },
      {
        kind: "select",
        key: "parentGroupId",
        label: "Split out of",
        emptyLabel: "Not a subdivision",
        hint: "The larger group these students also belong to — a cohort, when this is one of its teaching sets.",
        choices: parentChoices,
      },
      {
        kind: "number",
        key: "size",
        label: "Declared size",
        min: 0,
        hint: "Leave blank to use the member list. A number lets you timetable this group without entering students.",
      },
      {
        kind: "select",
        key: "campusId",
        label: "Campus",
        emptyLabel: "No campus",
        choices: campusChoices,
      },
      /*
       * ADR 0035 §4's question, finally asked.
       *
       * `children_are_disjoint` was stored, imported, exported and read by the scheduling
       * engine, and **no control offered it** — so the only way a school could answer it
       * was through a spreadsheet import, and the pre-flight warning that asks for an
       * answer pointed at a field nobody could find. That is the discoverability gap
       * acceptance testing reported, and this is the whole of the fix: no new column, no
       * new semantics, and the three states the column already has.
       *
       * Three, not two. "Not stated" and "they may overlap" give the engine the same
       * answer — the pair stays undecided — and are different statements: the first is a
       * question nobody has got to, and the second is a school saying it knows and the
       * answer is yes. `DisjointnessDeclaration` keeps them apart for that reason, and a
       * tick box would collapse them on the way in.
       *
       * Offered on every group, not only on one with children today, because a school
       * fills a cohort in before it splits it.
       */
      {
        kind: "select",
        key: "childrenAreDisjoint",
        label: "Do its subdivisions share students?",
        emptyLabel: "Not stated yet",
        choices: [
          { value: "true", label: "No — a student is in at most one of them" },
          { value: "false", label: "Yes — a student can be in more than one" },
        ],
        hint: "Only about groups split out of this one. Answering “no” lets Evara timetable two of them at the same time; leaving it unanswered keeps them apart, which is the safe guess and a worse timetable.",
      },
    ],
    describe: (row) => row.name,
    validate: validateStudentGroup,
    toDraft: (row) => ({
      name: row?.name ?? "",
      kind: row?.kind ?? "CLASS",
      code: row?.code ?? "",
      yearLevelId: row?.yearLevelId ?? null,
      parentGroupId: row?.parentGroupId ?? null,
      size: row?.size === null || row?.size === undefined ? "" : String(row.size),
      campusId: row?.campusId ?? null,
      /**
       * ADR 0035 §4's answer, now editable — see the field above. The round trip still
       * matters for the same reason it did when nothing offered it: three states, so
       * `null` must survive as `null` rather than collapsing to `false`, and an edit to a
       * group's name must not clear an answer somebody gave.
       */
      childrenAreDisjoint:
        row?.childrenAreDisjoint === null || row?.childrenAreDisjoint === undefined
          ? ""
          : String(row.childrenAreDisjoint),
    }),
    toInput: (draft) => ({
      schoolId: school.id,
      name: text(draft, "name"),
      kind: text(draft, "kind") as GroupKind,
      code: textOrNull(draft, "code"),
      yearLevelId: textOrNull(draft, "yearLevelId"),
      parentGroupId: textOrNull(draft, "parentGroupId"),
      size: text(draft, "size").length === 0 ? null : number(draft, "size"),
      campusId: textOrNull(draft, "campusId"),
      childrenAreDisjoint:
        text(draft, "childrenAreDisjoint").length === 0
          ? null
          : text(draft, "childrenAreDisjoint") === "true",
    }),
    list: () => listStudentGroups(school.id),
    create: (input) => createStudentGroup(input),
    update: (row, input) => updateStudentGroup(row.id, row.rev, input),
    remove: (row) => deleteStudentGroup(school.id, row.id, row.rev),
    emptyHint:
      "No groups yet. A group is whoever a lesson is taught to — a class, a cohort, a homeroom or an elective set.",
    /**
     * A group a lesson is taught to cannot be deleted, and the count says so first.
     *
     * Stage C's `class_group.student_group_id` is `RESTRICT`, for the reason every edge to
     * a substantial record is: deleting the audience out from under three class sections is
     * almost always the wrong row, and the useful answer names what is in the way.
     */
    deleteBlockedBy: (row) => {
      const classes = classCounts[row.id] ?? 0;
      if (classes === 0) return null;
      return (
        <>
          <p>
            {classes === 1
              ? "1 class section is taught to this group"
              : `${classes} class sections are taught to this group`}
            .
          </p>
          <p className="muted">
            A class section&rsquo;s audience is what a timetable is built around, so
            deleting the group will not quietly take it. Remove the group from those
            sections under <strong>Lessons</strong> — each one explicitly — and the delete
            is then offered.
          </p>
        </>
      );
    },
    deleteNote: (row) => {
      const listed = memberCounts[row.id];
      if (listed === undefined || listed === 0) {
        return "The students themselves are kept; only their membership of this group goes.";
      }
      return (
        <p>
          <strong>
            {listed} student{listed === 1 ? "" : "s"} {listed === 1 ? "is" : "are"} listed
            in this group.
          </strong>{" "}
          {listed === 1 ? "That membership goes" : "Those memberships go"} with it and
          nothing else records {listed === 1 ? "it" : "them"} — the students themselves are
          kept.
        </p>
      );
    },
  };

  return (
    <section className="sectionBody">
      <p className="muted">
        A group is whoever a lesson is taught to. One student can be in as many as they
        belong to — a homeroom, a teaching set and an elective are three groups, not a
        choice between them.
      </p>
      {campuses.error && <p className="muted">Campuses could not be loaded: {campuses.error}</p>}
      <CrudPanel spec={spec} reloadKey={school.id} onChanged={groups.reload} />
      <AvailabilityPanel
        school={school}
        entityKind="STUDENT_GROUP"
        noun="group"
        onOpenSection={openSection}
        options={(groups.items ?? []).map((group) => ({
          id: group.id,
          name: group.name,
        }))}
      />
      <GroupMembers
        school={school}
        groups={groups.items ?? []}
        selected={selected}
        onSelect={setSelected}
      />
      {/*
        `V20`'s pairwise answer, ADR 0085.

        Below membership on purpose: the cheapest way to state that two groups share a child
        is to list the child, and a school that has entered its students needs nothing here.
        This is the answer for the shape that cannot be said any other way — an option set
        drawn from several form classes — and for the school that timetables from declared
        sizes alone, which ADR 0006 makes the ordinary case.
      */}
      <GroupRelationships
        school={school}
        groups={groups.items ?? []}
        onChanged={groups.reload}
      />
    </section>
  );
}

/**
 * The membership editor for one group.
 *
 * Deliberately a separate panel rather than a field on the group form. Membership is the
 * one part of this screen that is a *relationship* and not an attribute, it is edited far
 * more often than the group itself, and a multi-select of two thousand students inside a
 * form would be unusable at exactly the schools that need it most.
 */
function GroupMembers(props: {
  school: School;
  groups: readonly StudentGroup[];
  selected: StudentGroup | null;
  onSelect: (group: StudentGroup | null) => void;
}) {
  const { school, groups, selected, onSelect } = props;

  const loadStudents = useCallback(() => listStudents(school.id), [school.id]);
  const students = useList<Student>(loadStudents);

  const [members, setMembers] = useState<readonly Student[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [adding, setAdding] = useState<string>("");
  const [pending, setPending] = useState<Student | null>(null);

  const refresh = useCallback((groupId: string) => {
    void listGroupMembers(groupId)
      .then((rows) => {
        setMembers(rows);
        setError(null);
      })
      .catch((cause: unknown) => {
        setMembers([]);
        setError(describeSetupError(cause));
      });
  }, []);

  const choose = useCallback(
    (groupId: string) => {
      const group = groups.find((entry) => entry.id === groupId) ?? null;
      onSelect(group);
      setMembers(null);
      setError(null);
      if (group) refresh(group.id);
    },
    [groups, onSelect, refresh],
  );

  const add = useCallback(() => {
    if (!selected || adding.length === 0) return;
    setBusy(true);
    void addGroupMember({ studentGroupId: selected.id, studentId: adding })
      .then(() => {
        setAdding("");
        refresh(selected.id);
      })
      .catch((cause: unknown) => setError(describeSetupError(cause)))
      .finally(() => setBusy(false));
  }, [adding, refresh, selected]);

  const remove = useCallback(() => {
    if (!selected || pending === null) return;
    const studentId = pending.id;
    setBusy(true);
    void removeGroupMember(school.id, selected.id, studentId)
      .then(() => {
        setPending(null);
        refresh(selected.id);
      })
      // The banner is on the page rather than in the dialogue, which is closing either
      // way — the same choice CrudPanel makes for a delete that was refused.
      .catch((cause: unknown) => {
        setPending(null);
        setError(describeSetupError(cause));
      })
      .finally(() => setBusy(false));
  }, [pending, refresh, selected]);

  // Only students not already in the group, so adding one is never a no-op that fails.
  const addable = useMemo(() => {
    const present = new Set((members ?? []).map((student) => student.id));
    return (students.items ?? []).filter((student) => !present.has(student.id));
  }, [members, students.items]);

  if (groups.length === 0) return null;

  return (
    <div className="panel">
      <div className="panelHead">
        <h3>Members</h3>
      </div>

      <label className="field">
        <span className="fieldLabel">Group</span>
        <select
          value={selected?.id ?? ""}
          onChange={(event) => choose(event.target.value)}
          aria-label="Group to edit members of"
        >
          <option value="">Choose a group…</option>
          {groups.map((group) => (
            <option key={group.id} value={group.id}>
              {group.name}
            </option>
          ))}
        </select>
      </label>

      {error && <Banner tone="error">{error}</Banner>}

      {selected === null ? (
        <EmptyState title="No group chosen">Choose a group to see and edit who is in it.</EmptyState>
      ) : (
        <>
          <p className="muted">
            {selected.size === null
              ? "This group has no declared size, so its member list is its size."
              : `This group declares a size of ${selected.size}. The member list below is kept separately and the two are allowed to differ.`}
          </p>

          {(students.items ?? []).length === 0 ? (
            <EmptyState title="No students entered">
              Add students under “Students and year levels” first — or leave this group's
              declared size set and timetable without them.
            </EmptyState>
          ) : (
            <div className="actions">
              <label className="field">
                <span className="fieldLabel">Add a student</span>
                <select
                  value={adding}
                  onChange={(event) => setAdding(event.target.value)}
                  disabled={busy || addable.length === 0}
                  aria-label="Student to add"
                >
                  <option value="">
                    {addable.length === 0 ? "Everyone is already in this group" : "Choose a student…"}
                  </option>
                  {addable.map((student) => (
                    <option key={student.id} value={student.id}>
                      {student.familyName}, {student.givenName}
                      {student.isActive ? "" : " (left)"}
                    </option>
                  ))}
                </select>
              </label>
              <button type="button" onClick={add} disabled={busy || adding.length === 0}>
                Add to group
              </button>
            </div>
          )}

          {members === null ? null : members.length === 0 ? (
            <EmptyState title="No members yet">Nobody has been added to this group.</EmptyState>
          ) : (
            <div className="tableScroll">
              <table className="dataTable">
                <caption className="srOnly">Students in {selected.name}</caption>
                <thead>
                  <tr>
                    <th scope="col">Last name</th>
                    <th scope="col">First name</th>
                    <th scope="col">Status</th>
                    <th scope="col">
                      <span className="srOnly">Actions</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {members.map((student) => (
                    <tr key={student.id}>
                      <td>{student.familyName}</td>
                      <td>{student.givenName}</td>
                      <td>{student.isActive ? "Enrolled" : "Left"}</td>
                      <td>
                        <button
                          type="button"
                          className="secondary"
                          disabled={busy}
                          onClick={() => setPending(student)}
                        >
                          Remove
                          <span className="srOnly">
                            {" "}
                            {student.givenName} {student.familyName} from {selected.name}
                          </span>
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}

      <ConfirmDialog
        open={pending !== null && selected !== null}
        title="Remove from group"
        confirmLabel="Remove from group"
        tone="danger"
        busy={busy}
        onConfirm={remove}
        onCancel={() => setPending(null)}
      >
        {pending !== null && selected !== null && (
          <>
            <p>
              {pending.givenName} {pending.familyName} stops being a member of{" "}
              {selected.name}. The student record itself, and every other group they belong
              to, are untouched.
            </p>
            <p>
              This membership is the only record that they were ever in this group — Evara
              keeps no enrolment history yet — so removing it cannot be undone. To record
              that a student has left the school, clear “Currently enrolled” on them
              instead and their groups are kept.
            </p>
          </>
        )}
      </ConfirmDialog>
    </div>
  );
}
