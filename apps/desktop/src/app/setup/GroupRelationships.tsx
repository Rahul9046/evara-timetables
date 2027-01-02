/**
 * Which of a school's groups share students — the pairwise answer, `V20` and ADR 0085.
 *
 * ## Why this panel exists
 *
 * A parent's *"do its subdivisions share students?"* can only ever **narrow**: it says a set
 * of siblings are mutually disjoint, and there is no arrangement of parents that states an
 * overlap. A school whose Year 10 Art option draws from 10A, 10B and 10C knows perfectly
 * well that those four groups share children, and before `V20` had exactly two ways to say
 * so — name two hundred and fifty students, or say nothing and let Evara timetable Art
 * against 10A's Mathematics and report the result as having no confirmed clash.
 *
 * `V20` added the row. Nothing offered it: the migration, the loader, the evaluator and the
 * solver all read it from the day it landed, and no control wrote one. That is the same
 * discoverability failure `children_are_disjoint` had, and a worse one, because the pairwise
 * answer is often the **only** one a school's shape admits.
 *
 * ## Three states, and the third is not a shrug
 *
 * | What the school says | How it is stored | What the engine does |
 * | --- | --- | --- |
 * | They share students | `OVERLAPS` | their lessons are kept apart, as a hard rule |
 * | They share nobody | `DISJOINT` | their lessons may run together |
 * | *Nothing* | **no row** | kept apart, and **disclosed** as unverified |
 *
 * So **Clear** is not *"they may overlap"*. Withdrawing a row says the school has no
 * opinion, which is ADR 0035's `Indeterminate` — the honest third state, counted on every
 * generated timetable. The dialogue says so, because a user reaching for *Clear* after a
 * mistake and a user reaching for it to loosen a constraint want two different things and
 * only one of them gets what they expect.
 *
 * ## Nothing here decides anything
 *
 * Every answer on this panel — what a pair currently resolves to, which pairs are still
 * open, whether a parent could settle one, which declarations the member rows contradict —
 * comes from one backend read that calls `evara_core::scheduling::overlap`. The same
 * evaluator compiles the same rows for a solve. That is what makes this screen, the
 * pre-flight finding and a generated timetable's disclosure agree about a pair rather than
 * merely look as though they do.
 *
 * ## The worklist is filtered, and it says so
 *
 * A pair of groups nothing is taught to cannot collide, so it is undecided and harmless and
 * is not listed. The same filter narrows the pre-flight finding and the solver's disclosure.
 * The pair pickers below the list reach **any** two groups whether or not the worklist drew
 * them, which is what keeps the cap from hiding anything.
 */
import { useCallback, useMemo, useState } from "react";

import type {
  GroupRelationshipOverview,
  OpenGroupPair,
  Overlap,
  School,
  StudentGroup,
} from "@evara/domain";
import {
  declareGroupRelationship,
  describeSetupError,
  groupRelationships,
  withdrawGroupRelationship,
} from "../../ipc/setup";
import { Combobox } from "../ui/Combobox";
import { Banner, ConfirmDialog, EmptyState, Loading, Panel } from "../ui/Shell";
import { useValue } from "./useList";

/** The two things a school can say. Never three — *not stated* is the absence of a row. */
const RELATIONS = [
  {
    value: "OVERLAPS" as const,
    label: "They share students",
    hint: "Their lessons are kept apart.",
  },
  {
    value: "DISJOINT" as const,
    label: "They share nobody",
    hint: "Their lessons may run at the same time.",
  },
];

/** How an evaluated answer reads in a table cell. */
function effectLabel(effect: Overlap): string {
  switch (effect) {
    case "overlaps":
      return "Kept apart";
    case "disjoint":
      return "May run together";
    default:
      return "Undecided";
  }
}

export function GroupRelationships(props: {
  school: School;
  /** The groups the screen above already holds, for names the pickers show. */
  groups: readonly StudentGroup[];
  /** Re-reads the group list, because a declaration changes nothing about a group row. */
  onChanged?: () => void;
}) {
  const { school, groups } = props;

  const load = useCallback(() => groupRelationships(school.id), [school.id]);
  const overview = useValue<GroupRelationshipOverview>(load);

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [first, setFirst] = useState("");
  const [second, setSecond] = useState("");
  const [relation, setRelation] = useState<"OVERLAPS" | "DISJOINT">("DISJOINT");
  const [note, setNote] = useState("");

  /** A pending withdrawal, held so the confirmation and the call cannot disagree. */
  const [clearing, setClearing] = useState<{
    id: string;
    rev: number;
    first: string;
    second: string;
  } | null>(null);

  const value = overview.value ?? null;

  const run = useCallback(
    (work: () => Promise<unknown>, said: string) => {
      setBusy(true);
      setError(null);
      setNotice(null);
      void work()
        .then(() => {
          setNotice(said);
          overview.reload();
          props.onChanged?.();
        })
        .catch((cause: unknown) => setError(describeSetupError(cause)))
        .finally(() => setBusy(false));
    },
    // `props.onChanged` is read through the object so a parent that passes an inline
    // function does not re-create this on every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [overview],
  );

  const nameOf = useMemo(() => {
    const names = new Map(groups.map((group) => [group.id, group.name]));
    for (const group of value?.groups ?? []) names.set(group.id, group.name);
    return (id: string) => names.get(id) ?? "a group";
  }, [groups, value]);

  const choices = useMemo(
    () =>
      (value?.groups ?? groups).map((group) => ({
        value: group.id,
        label: group.name,
      })),
    [value, groups],
  );

  const declare = useCallback(
    (a: string, b: string, said: "OVERLAPS" | "DISJOINT", why: string | null) =>
      run(
        () => declareGroupRelationship(school.id, a, b, said, why),
        said === "OVERLAPS"
          ? `Recorded: ${nameOf(a)} and ${nameOf(b)} share students. Their lessons will be kept apart.`
          : `Recorded: ${nameOf(a)} and ${nameOf(b)} share nobody. Their lessons may run at the same time.`,
      ),
    [run, school.id, nameOf],
  );

  if (overview.error !== null) {
    return (
      <Panel title="Which groups share students">
        <Banner tone="error">{overview.error}</Banner>
      </Panel>
    );
  }

  if (value === undefined || value === null) {
    return (
      <Panel title="Which groups share students">
        <Loading what="group relationships" />
      </Panel>
    );
  }

  const { counts } = value;
  const sameGroup = first !== "" && first === second;
  const canSave = !busy && first !== "" && second !== "" && !sameGroup;

  return (
    <Panel
      title="Which groups share students"
      note={
        <>
          Evara keeps two lessons apart only when it can <strong>prove</strong> the same
          child is in both audiences. Where it cannot prove anything either way it still
          keeps them apart and says so — that is the count below. Answering a pair here is
          how a school states what it already knows, without entering a single student.
        </>
      }
    >
      {error !== null && <Banner tone="error">{error}</Banner>}
      {notice !== null && <Banner tone="ok">{notice}</Banner>}

      {counts.taughtGroups === 0 ? (
        <EmptyState title="No lesson is taught to a group yet">
          <p>
            A relationship between two groups only matters once a lesson is taught to each of
            them — two groups nothing is taught to can never collide. Add lessons under{" "}
            <strong>Lessons</strong> and this panel will have something to ask about.
          </p>
        </EmptyState>
      ) : (
        <dl className="counts">
          <div>
            <dt>Pairs that could collide</dt>
            <dd>{counts.reachablePairs}</dd>
            <p className="hint">
              {counts.taughtGroups} group{counts.taughtGroups === 1 ? "" : "s"} have lessons
            </p>
          </div>
          <div>
            <dt>Settled</dt>
            <dd>{counts.decided}</dd>
            <p className="hint">Proved from your groups, sizes, memberships and answers</p>
          </div>
          <div>
            <dt>Still undecided</dt>
            <dd className={counts.undecided > 0 ? "bad" : undefined}>{counts.undecided}</dd>
            <p className="hint">
              {counts.undecided === 0
                ? "Nothing is disclosed as unverified"
                : "Kept apart, and disclosed on every timetable"}
            </p>
          </div>
          {/*
            Which set these figures are over, said where the figures are.

            A generated timetable's own disclosure counts the undecided pairs of **one
            term's** compiled problem; this screen has no cycle and no term to name, so it
            counts them across the school. Same filter, same evaluator, same meaning — a
            different set, and a reader comparing 12 here against 9 there deserves to be
            told why rather than to wonder which is wrong.
          */}
          <div className="countsNote">
            <p className="hint">
              Counted across the whole school. A generated timetable discloses the undecided
              pairs of the term it was built for, so its figure can be smaller than this one.
            </p>
          </div>
          <div>
            <dt>Answered here</dt>
            <dd>{counts.declarations}</dd>
            <p className="hint">
              {counts.overruled > 0
                ? `${counts.overruled} overruled by your own records`
                : "Pairwise statements you have made"}
            </p>
          </div>
        </dl>
      )}

      {counts.settledByParents > 0 && (
        <Banner tone="info">
          <strong>
            {counts.settledByParents} of the undecided pairs would be settled by one answer
            each on a parent group.
          </strong>{" "}
          A parent&rsquo;s <em>&ldquo;do its subdivisions share students?&rdquo;</em> settles
          every pair beneath it at once, so it is the cheaper answer where it applies. Edit
          the parent in the table above. The pairs below that say <em>a parent could answer
          this</em> are the ones it would cover.
        </Banner>
      )}

      <Contradictions rows={value.contradictions} />

      <Declared
        rows={value.declarations}
        busy={busy}
        onChange={(row) => {
          setFirst(row.firstGroupId);
          setSecond(row.secondGroupId);
          setRelation(row.relation === "OVERLAPS" ? "OVERLAPS" : "DISJOINT");
          setNote(row.note ?? "");
          setNotice(null);
        }}
        onClear={(row) =>
          setClearing({
            id: row.id,
            rev: row.rev,
            first: row.firstGroupName,
            second: row.secondGroupName,
          })
        }
      />

      <Open
        rows={value.open}
        notListed={value.openNotListed}
        undecided={counts.undecided}
        busy={busy}
        onAnswer={(pair, said) =>
          declare(pair.firstGroupId, pair.secondGroupId, said, null)
        }
      />

      <section className="subSection">
        <h4 className="subHead">Answer any pair</h4>
        <p className="muted">
          Reaches every pair of this school&rsquo;s groups, including ones the list above does
          not draw. Choosing an answer for a pair that already has one replaces it.
        </p>

        <div className="pairPickers">
          <div className="field">
            <label htmlFor="rel-first">One group</label>
            <Combobox
              id="rel-first"
              value={first}
              options={choices}
              disabled={busy}
              placeholder="Search by name"
              onSelect={setFirst}
            />
          </div>
          <div className="field">
            <label htmlFor="rel-second">The other</label>
            <Combobox
              id="rel-second"
              value={second}
              options={choices}
              disabled={busy}
              placeholder="Search by name"
              onSelect={setSecond}
            />
          </div>
        </div>

        {sameGroup && (
          <p className="fieldError" role="alert">
            A group always shares students with itself, so there is nothing to declare.
            Choose two different groups.
          </p>
        )}

        <fieldset className="choiceSet">
          <legend>What is true of them?</legend>
          {RELATIONS.map((choice) => (
            <label key={choice.value} className="choiceRow">
              <input
                type="radio"
                name="group-relation"
                value={choice.value}
                checked={relation === choice.value}
                disabled={busy}
                onChange={() => setRelation(choice.value)}
              />
              <span>
                <strong>{choice.label}</strong>
                <span className="hint"> {choice.hint}</span>
              </span>
            </label>
          ))}
        </fieldset>

        <div className="field">
          <label htmlFor="rel-note">Why (optional)</label>
          <input
            id="rel-note"
            type="text"
            value={note}
            disabled={busy}
            placeholder="Art draws from all three Year 10 form classes"
            onChange={(event) => setNote(event.currentTarget.value)}
          />
          <p className="hint">
            Shown beside the statement, so somebody who did not enter it can see why a lesson
            was refused.
          </p>
        </div>

        <div className="actions">
          <button
            type="button"
            disabled={!canSave}
            onClick={() => {
              declare(first, second, relation, note.trim() === "" ? null : note.trim());
              setNote("");
            }}
          >
            Record this answer
          </button>
        </div>
      </section>

      <ConfirmDialog
        open={clearing !== null}
        title={
          clearing === null
            ? ""
            : `Clear what you said about ${clearing.first} and ${clearing.second}?`
        }
        confirmLabel="Clear the answer"
        tone="danger"
        busy={busy}
        onConfirm={() => {
          if (clearing === null) return;
          const gone = clearing;
          setClearing(null);
          run(
            () => withdrawGroupRelationship(school.id, gone.id, gone.rev),
            `Cleared. ${gone.first} and ${gone.second} are back to undecided.`,
          );
        }}
        onCancel={() => setClearing(null)}
      >
        <p>
          The pair goes back to <strong>undecided</strong>, which is not the same as saying
          they may overlap. Evara will keep their lessons apart and will disclose the pair as
          unverified on every timetable it generates.
        </p>
        <p className="muted">
          To say they really do share nobody, record <strong>They share nobody</strong>{" "}
          instead of clearing.
        </p>
      </ConfirmDialog>
    </Panel>
  );
}

/** The declarations the school has made. */
function Declared(props: {
  rows: GroupRelationshipOverview["declarations"];
  busy: boolean;
  onChange: (row: GroupRelationshipOverview["declarations"][number]) => void;
  onClear: (row: GroupRelationshipOverview["declarations"][number]) => void;
}) {
  const { rows, busy, onChange, onClear } = props;

  if (rows.length === 0) {
    return (
      <section className="subSection">
        <h4 className="subHead">What you have answered</h4>
        <EmptyState title="No pair has been answered directly">
          <p>
            That is an ordinary state: most schools express what they know through the group
            hierarchy, and answer a pair here only where the hierarchy cannot say it — an
            option set drawn from several form classes being the usual one.
          </p>
        </EmptyState>
      </section>
    );
  }

  return (
    <section className="subSection">
      <h4 className="subHead">What you have answered</h4>
      <div className="tableScroll">
        <table className="dataTable">
          <caption className="srOnly">Pairs of groups this school has answered directly</caption>
          <thead>
            <tr>
              <th scope="col">One group</th>
              <th scope="col">The other</th>
              <th scope="col">You said</th>
              <th scope="col">In force</th>
              <th scope="col">Why</th>
              <th scope="col" className="rowActions">
                <span className="srOnly">Actions</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.id}>
                <td>{row.firstGroupName}</td>
                <td>{row.secondGroupName}</td>
                <td>
                  {row.relation === "OVERLAPS" ? "They share students" : "They share nobody"}
                </td>
                <td>
                  {row.isOverruled ? (
                    <span className="needsAnswer">
                      {effectLabel(row.effect)} — overruled
                    </span>
                  ) : (
                    effectLabel(row.effect)
                  )}
                </td>
                <td>{row.note ?? <span className="absent">—</span>}</td>
                <td className="rowActions">
                  <button
                    type="button"
                    className="linkish"
                    disabled={busy}
                    onClick={() => onChange(row)}
                  >
                    Change
                  </button>
                  <button
                    type="button"
                    className="linkish danger"
                    disabled={busy}
                    onClick={() => onClear(row)}
                  >
                    Clear
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {rows.some((row) => row.isOverruled) && (
        <p className="panelNote" role="note">
          An <strong>overruled</strong> statement is one your own records contradict: a
          student listed in both groups, or one group being part of the other. Evara reports
          it rather than honouring it, because hiding a data error that matters is worse than
          ignoring an answer.
        </p>
      )}
    </section>
  );
}

/** The undecided pairs that a lesson could actually place together. */
function Open(props: {
  rows: readonly OpenGroupPair[];
  notListed: number;
  undecided: number;
  busy: boolean;
  onAnswer: (pair: OpenGroupPair, said: "OVERLAPS" | "DISJOINT") => void;
}) {
  const { rows, notListed, undecided, busy, onAnswer } = props;

  if (undecided === 0) {
    return (
      <section className="subSection">
        <h4 className="subHead">Still undecided</h4>
        <EmptyState title="Every pair that could collide is settled">
          <p>
            Nothing will be disclosed as an unverified student-group pair on a timetable
            generated from this school.
          </p>
        </EmptyState>
      </section>
    );
  }

  return (
    <section className="subSection">
      <h4 className="subHead">Still undecided</h4>
      <p className="muted">
        Lessons are taught to both halves of each of these, and nothing in your records
        settles whether they share a child. Evara keeps them apart and discloses the pair.
      </p>
      <div className="tableScroll">
        <table className="dataTable">
          <caption className="srOnly">
            Pairs of groups whose relationship is undecided
          </caption>
          <thead>
            <tr>
              <th scope="col">One group</th>
              <th scope="col">The other</th>
              <th scope="col">Cheaper answer</th>
              <th scope="col" className="rowActions">
                <span className="srOnly">Answer this pair</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((pair) => (
              <tr key={`${pair.firstGroupId}:${pair.secondGroupId}`}>
                <td>{pair.firstGroupName}</td>
                <td>{pair.secondGroupName}</td>
                <td>
                  {pair.settledByParent ? (
                    <span className="muted">A parent could answer this</span>
                  ) : (
                    <span className="absent">—</span>
                  )}
                </td>
                <td className="rowActions">
                  <button
                    type="button"
                    className="linkish"
                    disabled={busy}
                    onClick={() => onAnswer(pair, "OVERLAPS")}
                  >
                    Share students
                  </button>
                  <button
                    type="button"
                    className="linkish"
                    disabled={busy}
                    onClick={() => onAnswer(pair, "DISJOINT")}
                  >
                    Share nobody
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {notListed > 0 && (
        <p className="panelNote" role="note">
          {notListed} further undecided pair{notListed === 1 ? " is" : "s are"} not listed
          here. The list is capped so it stays readable; every pair can still be answered
          with the two pickers below, and answering a parent group settles many at once.
        </p>
      )}
    </section>
  );
}

/** Declarations the school's own member rows contradict. */
function Contradictions(props: { rows: GroupRelationshipOverview["contradictions"] }) {
  if (props.rows.length === 0) return null;

  return (
    <Banner tone="warning">
      <strong>
        {props.rows.length === 1
          ? "One statement is contradicted by your own records."
          : `${props.rows.length} statements are contradicted by your own records.`}
      </strong>{" "}
      Evara names them rather than resolving them — the member rows win, and the pair is
      treated as sharing students.
      <ul className="planList">
        {props.rows.map((row) => (
          <li key={`${row.firstGroupId}:${row.secondGroupId}`}>
            {row.parentGroupName === null ? (
              <>
                You said <strong>{row.firstGroupName}</strong> and{" "}
                <strong>{row.secondGroupName}</strong> share nobody, but{" "}
                <strong>{row.studentName}</strong> is in both.
              </>
            ) : (
              <>
                <strong>{row.parentGroupName}</strong> says its subdivisions share nobody, but{" "}
                <strong>{row.studentName}</strong> is in both{" "}
                <strong>{row.firstGroupName}</strong> and{" "}
                <strong>{row.secondGroupName}</strong>.
              </>
            )}
          </li>
        ))}
      </ul>
    </Banner>
  );
}
