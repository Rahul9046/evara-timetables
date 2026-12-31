/**
 * The School Setup workflow: navigation, the school context, and the sections behind it.
 *
 * ## Why a sidebar of many sections rather than one long form
 *
 * The brief asks not to put all configuration on one enormous screen, and the model
 * agrees: the entities fall into natural pairs — a campus and its buildings, a cycle and
 * its days — and the repository reads them that way. One section per pair keeps each
 * screen about one decision.
 *
 * The order is the order a school is actually set up in, and it is also a dependency
 * order: rooms need a campus, terms need a year, the grid needs a cycle and a bell
 * schedule. {@link SECTIONS} says so explicitly, and a section whose prerequisite is
 * missing says what to do first instead of failing at a foreign key.
 *
 * ## The project, the school, and the sections
 *
 * Since `V12` a campus file holds several schools, and since Stage 0C there is a screen
 * for them: **Schools** is section 1 and is about the project — which institutions it
 * describes, which one is selected, creating and deleting them. Everything after it is
 * about *one* school, the selected one, and until one exists there is nothing for those
 * sections to be about.
 *
 * ## The selected school is held here, once
 *
 * One answer at any moment. A selector that scoped some screens and not others would be
 * worse than no selector at all, so the shell owns it and hands it down.
 *
 * ### Switching schools remounts the sections, on purpose
 *
 * `key={activeSchoolId}` on the section body is not a rendering convenience — it is the
 * stale-state guarantee. Every section holds state that is *about* a school: an open edit
 * form, a pending delete confirmation, a selected campus or group, a half-typed enrolment.
 * Re-rendering with a new `school` prop re-reads the lists, but it leaves that state
 * standing, and a form opened under Northgate that submits after a switch to Southmoor
 * would write one school's values under the other's name.
 *
 * Remounting discards all of it. That is deliberately a blunt instrument: the alternative
 * is for every section to remember to clear every piece of per-school state, which is a
 * rule that holds until the next section is written. The backend refuses a cross-school
 * write regardless (`DbError::WrongSchool`), and both layers are wanted — the key stops
 * the user being shown a plausible wrong screen, the backend stops the write.
 */
import { useCallback, useEffect, useState, type ReactNode } from "react";

import type { ImportKind, School } from "@evara/domain";
import { listSchools } from "../../ipc/setup";
import { Banner, Loading } from "../ui/Shell";
import { AcademicYearsAndTerms } from "./AcademicYearsAndTerms";
import { BulkDataBar } from "./BulkData";
import { CalendarMapping } from "./CalendarMapping";
import { CampusesAndBuildings } from "./CampusesAndBuildings";
import { CyclesAndCycleDays } from "./CyclesAndCycleDays";
import { Departments } from "./Departments";
import { GridPreviewSection } from "./GridPreviewSection";
import { ImportData } from "./ImportData";
import { Lessons } from "./Lessons";
import { LessonStructures } from "./LessonStructures";
import { LessonWorkbook } from "./LessonWorkbook";
import { PeriodStructuresAndPeriods } from "./PeriodStructuresAndPeriods";
import { ResourcesAndSharing } from "./ResourcesAndSharing";
import { RoomsAndRoomTypes } from "./RoomsAndRoomTypes";
import { SchoolDetails } from "./SchoolDetails";
import { Schools } from "./Schools";
import { StudentGroups } from "./StudentGroups";
import { Subjects } from "./Subjects";
import { Students } from "./Students";
import { Teachers } from "./Teachers";
import { YearLevels } from "./YearLevels";
import { useValue } from "./useList";

/**
 * What a section may know about the project it sits in.
 *
 * Deliberately narrow. A section is about one school and is given that school directly;
 * this is for the few things that are genuinely project-level and that Stage 0C made
 * necessary: naming the school that holds a visiting person's identity, offering a
 * transfer's destination, and sending the user to the school where an edit is allowed.
 *
 * `selectSchool` is the only way a section changes the selection, so switching always goes
 * through the shell and always remounts — see this module's header.
 */
export interface SetupContext {
  /** Every school in the project, by name. */
  readonly schools: readonly School[];
  /** Makes another school the selected one. Remounts every section. */
  readonly selectSchool: (id: string) => void;
  /** Opens another setup section. */
  readonly openSection: (id: string) => void;
  /**
   * Opens the import section with one kind already chosen.
   *
   * A separate affordance from `openSection("import")` because the kind is the first of the
   * five steps and a user who pressed **Import** on the Rooms screen has already answered
   * it. Re-asking would be the interface forgetting what the user just said.
   *
   * It does **not** skip the step — the chooser is still there and still changeable. The
   * kind is a starting point, not a lock, because the one thing worse than asking again is
   * silently importing the wrong kind.
   */
  readonly openImport: (kind: ImportKind) => void;
  /**
   * The kind the import section should open on, when it was reached through
   * {@link SetupContext.openImport}.
   *
   * Cleared by any other navigation, so coming back to **Import data** later opens on
   * whatever the user last chose there rather than on a screen they have since left.
   */
  readonly pendingImportKind: ImportKind | null;
  /** Re-reads the project's schools, after one is created, renamed or removed. */
  readonly reloadSchools: () => void;
}

/** One entry in the setup navigation. */
interface Section {
  /**
   * Stable identifier, and the only thing anything else may address a section by.
   *
   * Never a position. Stage A reordered the list and split one section in two, and every
   * caller survived it — `SetupContext.openSection`, the empty states that navigate, the
   * tests — because none of them counts. An index would have made the reorder a silent
   * behaviour change in six places.
   */
  readonly id: string;
  readonly label: string;
  /** One line in the sidebar, so the user can tell the sections apart at a glance. */
  readonly blurb: string;
  /** Whether this section can be used before a school record exists. */
  readonly needsSchool: boolean;
  /**
   * What the section shows.
   *
   * Required. Until Stage C one entry — **Lessons** — carried a `comingLater` string
   * instead and had no `render`, so the workflow's shape was visible before the screen
   * existed. Stage C built it, and the mechanism went with it rather than being kept
   * against a future need: a branch nothing takes is a branch nothing tests.
   */
  readonly render: (school: School, context: SetupContext) => ReactNode;
  /**
   * The record types this section's screen is about, for its bulk import and export.
   *
   * Absent where there is nothing to import — the project-level **Schools** screen, the
   * calendar mapping, the grid preview and the import section itself. Several because a
   * section is usually about a pair or a chain: rooms and room types, a cycle and its days,
   * a course and everything hanging off it.
   *
   * The **order** is the order a school would run the imports in, which within one section
   * is the order its own panels are in. `the_bulk_actions_cover_every_importable_kind`
   * asserts that the union of these lists is every kind Evara can import, so a kind added
   * to the engine cannot be left with no way to reach it.
   */
  readonly bulk?: readonly ImportKind[];
}

/**
 * The twenty sections: eighteen in the order a school is actually configured, and the two
 * bulk-data entries appended after them.
 *
 * Exported so a test can assert the list rather than the rendering: the set of sections and
 * their order is a product decision, and a silently dropped or reordered one would
 * otherwise only be noticed by somebody looking for it.
 *
 * ## Stage A reordered this, and the order now means something different
 *
 * It used to be a *dependency* order, and people came last because nothing about them
 * depends on the grid. That reading was defensible and it produced a workflow nobody
 * follows: a school setting itself up knows who it teaches long before it has decided what
 * its rotation looks like, and being asked for a six-day cycle before being asked for a
 * year level is being asked the abstract question first.
 *
 * So the order is now **what a school knows, then when it happens**:
 *
 * | | Sections | |
 * | --- | --- | --- |
 * | 1–2 | Schools, School details | which institution |
 * | 3–5 | Campuses, Rooms, Resources | where, and with what |
 * | 6–7 | Academic years, Year levels | the shape of a school year |
 * | 8–9 | Departments, Subjects | what is taught |
 * | 10 | Lessons | how often, and to whom |
 * | 11–13 | Teachers, Students, Student groups | who |
 * | 14–17 | Cycles, Bell schedules, Calendar, Grid preview | when |
 *
 * **Stage B inserted Departments and Subjects at 8 and 9**, before the Lessons entry
 * rather than after it, because that is the dependency: a lesson is taught *of* a subject.
 * **Stage C then built Lessons at 10**, where the navigation had been announcing it since
 * Stage A. Nothing addresses a section by position — `openSection` and the tests use the
 * identifier — so neither change moved behaviour anywhere it was not meant to, which is the
 * property Stage A's reorder established and both have relied on.
 *
 * **The one genuine dependency this inverts is availability**, which is set against a
 * cycle's days and a bell schedule's periods and therefore appears on the Teachers, Rooms
 * and Student groups screens before the time model exists. It degrades correctly rather
 * than silently: the grid says "No cycle yet", names the section, and now offers a button
 * that opens it. A school can enter its staff, come back, and fill the grid in afterwards —
 * which is the order it was going to work in anyway.
 *
 * Year levels left Students and became section 7 in the same change, because a year level
 * is part of the structure of a school year rather than an attribute of the children in it,
 * and because Lessons and the Excel imports of Stage D both reference year levels directly.
 */
export const SECTIONS: readonly Section[] = [
  {
    id: "schools",
    label: "Schools",
    blurb: "Every institution this campus file describes",
    needsSchool: false,
    render: () => null, // Rendered specially; see `SchoolSetup`.
  },
  {
    id: "school",
    label: "School details",
    blurb: "Name, code, time zone, locale",
    needsSchool: false,
    render: () => null, // Rendered specially; see `SchoolSetup`.
  },
  // Where the school is, and what is in it.
  {
    id: "campuses",
    label: "Campuses and buildings",
    blurb: "Sites, and how they are divided",
    needsSchool: true,
    render: (school, context) => (
      <CampusesAndBuildings school={school} context={context} />
    ),
    bulk: ["campuses", "buildings"],
  },
  {
    id: "rooms",
    label: "Rooms and room types",
    blurb: "Teaching spaces and their kinds",
    needsSchool: true,
    render: (school, context) => <RoomsAndRoomTypes school={school} context={context} />,
    bulk: ["roomTypes", "rooms"],
  },
  {
    id: "resources",
    label: "Resources",
    blurb: "Shared equipment — and who else may use it",
    needsSchool: true,
    render: (school, context) => (
      <ResourcesAndSharing school={school} context={context} />
    ),
    bulk: ["resources"],
  },
  // The shape of a school year: how long it runs, and what stages it has.
  {
    id: "years",
    label: "Academic years and terms",
    blurb: "The year, and its divisions",
    needsSchool: true,
    render: (school) => <AcademicYearsAndTerms school={school} />,
    bulk: ["academicYears", "terms"],
  },
  {
    id: "yearLevels",
    label: "Year levels",
    blurb: "The stages this school teaches",
    needsSchool: true,
    render: (school) => <YearLevels school={school} />,
    bulk: ["yearLevels"],
  },
  // What is taught, to whom, and how often.
  {
    id: "departments",
    label: "Departments",
    blurb: "How the teaching of this school is organised",
    needsSchool: true,
    render: (school, context) => <Departments school={school} context={context} />,
    bulk: ["departments"],
  },
  {
    id: "subjects",
    label: "Subjects",
    blurb: "What this school teaches",
    needsSchool: true,
    render: (school, context) => <Subjects school={school} context={context} />,
    bulk: ["subjects"],
  },
  {
    id: "lessons",
    label: "Lessons",
    blurb: "What is taught, to whom, and how often",
    needsSchool: true,
    render: (school, context) => <Lessons school={school} context={context} />,
    bulk: ["courses", "classSections", "classTeachers", "classGroups", "classEnrolments", "activities", "sectionRooms", "sectionResources"],
  },
  // M15, straight after Lessons: both of its structures are statements **about** lessons, so
  // there is nothing to say here until there are some, and the order makes that obvious
  // rather than leaving a school to discover it from an empty picker.
  {
    id: "structures",
    label: "Lines and relationships",
    blurb: "What runs together, and what runs apart",
    needsSchool: true,
    render: (school, context) => <LessonStructures school={school} context={context} />,
    bulk: ["lines", "lineMembers", "lessonRelationships"],
  },
  // Who. After the year levels they are placed in, and before the rotation they are
  // timetabled into.
  {
    id: "teachers",
    label: "Teachers",
    blurb: "The staff a timetable is built around",
    needsSchool: true,
    render: (school, context) => <Teachers school={school} context={context} />,
    bulk: ["teachers", "teacherQualifications"],
  },
  {
    id: "students",
    label: "Students",
    blurb: "Optional — a timetable can be built without them",
    needsSchool: true,
    render: (school, context) => <Students school={school} context={context} />,
    bulk: ["students"],
  },
  {
    id: "groups",
    label: "Student groups",
    blurb: "Whoever a lesson is taught to",
    needsSchool: true,
    render: (school, context) => <StudentGroups school={school} context={context} />,
    bulk: ["studentGroups", "groupMembers"],
  },
  // When. The time model last, because it is the part a school verifies against the grid
  // rather than the part it already knows.
  {
    id: "cycles",
    label: "Cycles and cycle days",
    blurb: "The repeating pattern — not necessarily a week",
    needsSchool: true,
    render: (school) => <CyclesAndCycleDays school={school} />,
    bulk: ["cycles", "cycleDays"],
  },
  {
    id: "periods",
    label: "Bell schedules and periods",
    blurb: "The shape of one day",
    needsSchool: true,
    render: (school) => <PeriodStructuresAndPeriods school={school} />,
    bulk: ["bellSchedules", "periods"],
  },
  {
    id: "calendar",
    label: "Calendar mapping",
    blurb: "Which real dates are which cycle day",
    needsSchool: true,
    render: (school) => <CalendarMapping school={school} />,
  },
  {
    id: "grid",
    label: "Timetable grid preview",
    blurb: "Every slot a lesson could occupy",
    needsSchool: true,
    render: (school) => <GridPreviewSection school={school} />,
  },
  // Stage D, appended rather than inserted. An import is a way of filling the sections
  // above rather than a step between any two of them, and a school reaches for it at
  // whatever point it has a file -- so it has no place in the order, and giving it one
  // would have moved every section after it for no gain.
  {
    id: "import",
    label: "Import data",
    blurb: "Bring a spreadsheet of records into this school",
    needsSchool: true,
    render: (school, context) => (
      <ImportData
        school={school}
        initialKind={context.pendingImportKind}
        destinationFor={(kind) => {
          const section = sectionForKind(kind);
          return section === null
            ? null
            : { label: section.label, onOpen: () => context.openSection(section.id) };
        }}
      />
    ),
  },
  // Beside the one-kind import rather than inside it: the workbook has three steps where the
  // import has five, because it drops the column mapper, and interleaving the two would have
  // meant one screen explaining which of its steps applied. A school uses one or the other.
  {
    id: "workbook",
    label: "Lesson workbook",
    blurb: "Courses, sections, teachers, groups and lessons in one file",
    needsSchool: true,
    render: (school) => <LessonWorkbook school={school} />,
  },
];

/**
 * Which section a record type's records can be seen on, once they are imported.
 *
 * Read off `SECTIONS[].bulk` rather than written a second time, so a kind that moves
 * sections moves here with it and a kind added to the engine cannot be given a wrong
 * answer here by omission — `the_bulk_actions_cover_every_importable_kind` already proves
 * the union is complete.
 *
 * It exists for the end of an import: the records are somewhere, that somewhere is one
 * click away, and leaving the reader to find it was the last avoidable step of a long
 * workflow.
 */
export function sectionForKind(kind: ImportKind): { id: string; label: string } | null {
  const found = SECTIONS.find((section) => section.bulk?.includes(kind));
  return found ? { id: found.id, label: found.label } : null;
}

/**
 * Chooses which school the sections below are about.
 *
 * Shown only when the project holds more than one, so a project with a single school looks
 * and behaves exactly as it did before `V12`: there is no choice to make, and a selector
 * offering one option is furniture.
 *
 * The value is the school's **identifier**, never its name. A name is unique and would
 * work until the day somebody renames a school mid-session, at which point a name-keyed
 * selection silently points at nothing.
 */
function SchoolPicker(props: {
  schools: readonly School[];
  activeId: string | null;
  onSelect: (id: string) => void;
}) {
  const { schools, activeId, onSelect } = props;
  return (
    <div className="setupSchoolPicker">
      <label className="setupSchoolPickerLabel" htmlFor="setup-active-school">
        School
      </label>
      <select
        id="setup-active-school"
        className="setupSchoolPickerSelect"
        value={activeId ?? ""}
        onChange={(event) => onSelect(event.target.value)}
      >
        {schools.map((school) => (
          <option key={school.id} value={school.id}>
            {school.code ? `${school.name} (${school.code})` : school.name}
          </option>
        ))}
      </select>
    </div>
  );
}

export function SchoolSetup(props: {
  /**
   * The selected school, when the shell owns the selection.
   *
   * Since M8 there is a second area — Timetables — and both have to be about the *same*
   * school: a rail that switched area while quietly changing which school was in view would
   * be worse than no rail at all. So the shell may hoist the selection and hand it down,
   * and this component then holds none of its own.
   *
   * Omitted, it keeps its own, which is what the Stage A–D tests exercise and what a
   * stand-alone mount needs.
   */
  schoolId?: string | null;
  /** Told when the user picks a different school, when the shell owns the selection. */
  onSchoolChange?: (schoolId: string | null) => void;
} = {}) {
  const load = useCallback(() => listSchools(), []);
  const { value: schools, error, reload } = useValue<School[]>(load);
  const [activeId, setActiveId] = useState<string>("schools");
  // Which record type the import section should open on, when a screen sent the user there.
  // Held by the shell rather than by the import section, because the section remounts on a
  // school switch and this has to survive being navigated *to*.
  const [pendingKind, setPendingKind] = useState<ImportKind | null>(null);
  // Which school every section below is about. One answer at any moment — held by the shell
  // when it offers one, so the Timetables area cannot be about a different school.
  const [ownSchoolId, setOwnSchoolId] = useState<string | null>(null);
  const hoisted = props.schoolId !== undefined;
  const activeSchoolId = hoisted ? (props.schoolId ?? null) : ownSchoolId;
  const setActiveSchoolId = useCallback(
    (next: string | null) => {
      if (hoisted) props.onSchoolChange?.(next);
      else setOwnSchoolId(next);
    },
    // `props.onSchoolChange` is read through `props` so a parent passing a fresh closure
    // each render does not re-create this on every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [hoisted],
  );

  // The active school follows the project: it settles on the only school when there is
  // one, and survives a reload as long as that school still exists. A school that has
  // just been deleted therefore hands the selection to another one rather than leaving
  // every section pointed at a row that is gone.
  useEffect(() => {
    if (schools === undefined) return;
    if (schools.length === 0) {
      setActiveSchoolId(null);
      return;
    }
    const stillThere = schools.some((candidate) => candidate.id === activeSchoolId);
    if (!stillThere) setActiveSchoolId(schools[0]?.id ?? null);
  }, [schools, activeSchoolId]);

  const school = schools?.find((candidate) => candidate.id === activeSchoolId) ?? null;
  const ready = school !== null;
  const many = (schools?.length ?? 0) > 1;

  /**
   * The section on screen.
   *
   * Resolved by identifier, and a request for one that does not exist falls back to the
   * first rather than rendering nothing. An unknown identifier is a caller's mistake, so it
   * should not happen — but "should not happen" is not the same as "cannot", and a blank
   * body would be the worst way to find out.
   */
  const active = SECTIONS.find((section) => section.id === activeId) ?? SECTIONS[0];

  const context: SetupContext = {
    schools: schools ?? [],
    selectSchool: setActiveSchoolId,
    openSection: (id) => {
      setPendingKind(null);
      setActiveId(id);
    },
    openImport: (kind) => {
      setPendingKind(kind);
      setActiveId("import");
    },
    pendingImportKind: pendingKind,
    reloadSchools: reload,
  };

  return (
    <div className="setup">
      <nav className="setupNav" aria-label="School setup sections">
        <h2 className="setupNavHead">School setup</h2>
        {many && (
          <SchoolPicker
            schools={schools ?? []}
            activeId={activeSchoolId}
            onSelect={setActiveSchoolId}
          />
        )}
        <ol>
          {SECTIONS.map((section, index) => {
            // One reason a step cannot be opened, and it is temporary and about this
            // campus file: there is no school for the section to be about yet.
            const locked = section.needsSchool && !ready;
            return (
              <li key={section.id}>
                <button
                  type="button"
                  className={
                    section.id === activeId ? "navItem navItem--on" : "navItem"
                  }
                  aria-current={section.id === activeId ? "page" : undefined}
                  disabled={locked}
                  title={locked ? "Add a school first" : undefined}
                  onClick={() => setActiveId(section.id)}
                >
                  <span className="navIndex" aria-hidden="true">
                    {index + 1}
                  </span>
                  <span className="navText">
                    <span className="navLabel">{section.label}</span>
                    <span className="navBlurb">
                      {locked ? "Needs a school" : section.blurb}
                    </span>
                  </span>
                </button>
              </li>
            );
          })}
        </ol>
      </nav>

      <div className="setupBody">
        {error && <Banner tone="error">{error}</Banner>}
        {/* Which school the body is about, stated above it whenever there is more than
            one. Without this a screen is identified only by the sidebar selector, which
            is the one thing a user scanning a table is not looking at — and "data from
            School A under School B's heading" is the failure this stage exists to
            prevent. Not shown for the project-level Schools section, which is about all
            of them. */}
        {many && school !== null && active?.id !== "schools" && (
          <p className="setupScope" role="note">
            <span className="eyebrow">SCHOOL</span>
            <strong>{school.code ? `${school.name} (${school.code})` : school.name}</strong>
          </p>
        )}
        {schools === undefined ? (
          <Loading what="this campus file" />
        ) : active?.id === "schools" ? (
          <Schools
            activeSchoolId={activeSchoolId}
            onSelect={setActiveSchoolId}
            onOpenSection={setActiveId}
            onChanged={reload}
          />
        ) : active?.id === "school" ? (
          <SchoolDetails
            key={activeSchoolId ?? "none"}
            school={school}
            onChanged={reload}
            onOpenSchools={() => setActiveId("schools")}
          />
        ) : school === null ? (
          <Banner tone="warning">
            This section needs a school. Open <strong>Schools</strong> and add one first.
          </Banner>
        ) : (
          // Keyed by school, so switching discards every form, dialogue and selection the
          // previous school's screen was holding. See this module's header.
          <div key={school.id}>
            {/*
              The bulk actions, rendered by the shell rather than by each screen. Which
              record types a section covers is a property of the *navigation* — it is the
              same answer the sidebar's grouping is — so it lives beside the section list
              instead of being threaded into fifteen components that would each have to
              remember to offer it. A section with no importable type gets nothing.
            */}
            {(active?.bulk?.length ?? 0) > 0 && (
              <BulkDataBar
                kinds={active?.bulk ?? []}
                schoolId={school.id}
                onImport={context.openImport}
              />
            )}
            {active?.render(school, context) ?? null}
          </div>
        )}
      </div>
    </div>
  );
}
