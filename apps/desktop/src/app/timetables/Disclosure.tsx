/**
 * What a timetable does not claim: the panels that keep it from being oversold.
 *
 * Every component here exists because a record decided that something should be **visible
 * rather than closed**, and each is written so that it cannot quietly stop saying so.
 *
 * ## Four figures, always four
 *
 * {@link UnverifiedPanel} renders all four `UnverifiedCounts` **including when they are
 * zero**. A panel that disappeared when it had nothing to say would make its absence
 * unreadable, and even at all zeroes the correct phrasing is *"no confirmed clash"* rather
 * than *"conflict-free"* — `SCHEDULING-ARCHITECTURE-DECISIONS.md` §5 rule 4, and
 * `UnverifiedCounts`'s own documentation.
 *
 * ## Three states, never merged
 *
 * A hard violation, a partial timetable and an unplaced lesson are different things:
 *
 * | State | Means |
 * | --- | --- |
 * | a hard violation | the timetable **cannot be run** |
 * | partial | usable, with lessons unplaced — an ordinary state, not an error |
 * | unscheduled | which lessons, and whether anything proves it impossible |
 *
 * Collapsing them into one "problems" list is the failure `is_usable()` is deliberately not
 * called `is_feasible` to avoid.
 *
 * ## The word "impossible" is gated
 *
 * {@link UnscheduledPanel} says *impossible* only where `isImpossible` is true. Everything
 * else is *"this run could not place it"* — because a greedy construction that leaves a
 * lesson unplaced has discovered that **its** arrangement had no room, not that no timetable
 * exists. `CLAUDE.md` §3, and the backend decides it, never this component.
 */
import type {
  FamilyScore,
  FindingCounts,
  FindingView,
  ScoreBreakdownView,
  ScoringView,
  SharedEntity,
  UnscheduledView,
  UnverifiedCounts,
} from "@evara/domain";

/** One of the four disclosures, and the sentence it is worth. */
const UNVERIFIED: ReadonlyArray<{
  key: keyof UnverifiedCounts;
  says: (n: number) => string;
  /** What to do about it, where there is something. */
  fix?: string;
}> = [
  {
    key: "indeterminateStudentPairs",
    // Shortened to the fact and the consequence. The remedy used to be a clause of the
    // same sentence and the sentence was the longest on the panel; it is now a line of
    // its own, below, where a reader looking for "what do I do?" can find it.
    says: (n) =>
      `${n} pair${n === 1 ? "" : "s"} of student groups may share students — Evara has not` +
      " been told, so a pair that does may be timetabled together.",
    // Naming the pairs needs the groups, and a stored timetable's evaluation keeps counts
    // and no names (`timetable_evaluation`). So this points at the screen that *can* name
    // them rather than inventing a list it cannot have — and since `V20` that screen is
    // where a pair is answered too, which is the remedy for the pairs no parent reaches.
    fix: "Answer them under Student groups → “Which groups share students”, which lists every undecided pair and takes one answer each. Where the groups are subdivisions of one parent, answering “do its subdivisions share students?” on that parent settles them all at once.",
  },
  {
    key: "uncheckedCapacities",
    says: (n) =>
      `${n} lesson${n === 1 ? "" : "s"} have no expected attendance, so no room capacity was` +
      " compared.",
  },
  {
    key: "sharedEntities",
    says: (n) =>
      `${n} teacher${n === 1 ? "" : "s"}, room${n === 1 ? "" : "s"} or resource${
        n === 1 ? "" : "s"
      } are also held by another school. Evara cannot compare the two schools' timetables.`,
  },
  {
    key: "unenforcedRestrictions",
    says: (n) =>
      `${n} stored availability restriction${n === 1 ? "" : "s"} are recorded but are not` +
      " enforced by this engine.",
  },
];

/**
 * What this timetable could not check, and who else holds what it uses.
 *
 * `shared` is non-empty only for a compiled view: the names live in the problem, and a
 * stored-only view has the count and nothing more. The panel says which it is showing rather
 * than implying it knows more than it does.
 */
export function UnverifiedPanel(props: {
  counts: UnverifiedCounts;
  shared?: readonly SharedEntity[];
  canName?: boolean;
}) {
  const { counts, shared = [], canName = true } = props;
  const disclosed = UNVERIFIED.filter(({ key }) => counts[key] > 0);

  return (
    <section className="ttPanel ttPanel--disclose" aria-labelledby="ttUnverified">
      <h3 id="ttUnverified">What this timetable could not check</h3>

      {disclosed.length === 0 ? (
        <p className="ttDiscloseNone">
          Nothing undisclosed. Every check this engine implements was applied — which means{" "}
          <strong>no confirmed clash</strong> within this school, not that the timetable is
          conflict-free.
        </p>
      ) : (
        <ul className="ttDiscloseList">
          {disclosed.map(({ key, says, fix }) => (
            <li key={key}>
              {says(counts[key])}
              {fix !== undefined && <span className="ttRemedy"> {fix}</span>}
            </li>
          ))}
        </ul>
      )}

      {counts.sharedEntities > 0 ? (
        shared.length > 0 ? (
          <div className="ttShared">
            <h4>Shared with another school</h4>
            <ul>
              {shared.map((entity) => (
                <li key={`${entity.kind}-${entity.id}`}>
                  <strong>{entity.name}</strong> ({entity.kind}) is also held by{" "}
                  {entity.alsoAt.join(" and ")}. Evara cannot compare the two schools'
                  timetables and will not detect a clash between them.
                </li>
              ))}
            </ul>
          </div>
        ) : canName ? null : (
          <p className="ttSharedUnnamed">
            {counts.sharedEntities} shared{" "}
            {counts.sharedEntities === 1 ? "entity" : "entities"} — open this timetable to see
            which.
          </p>
        )
      ) : null}
    </section>
  );
}

/**
 * The two scorings, side by side, each labelled with when it was taken.
 *
 * A screen showing one number would have to choose which, and either choice is a lie about
 * the other: a `GENERATION` scoring is what the solver found when it built the timetable and
 * is immutable; a `REVALIDATION` is what the rules find *now*.
 */
export function ScoringPanel(props: { scorings: readonly ScoringView[] }) {
  const { scorings } = props;
  if (scorings.length === 0) {
    return (
      <section className="ttPanel" aria-labelledby="ttScores">
        <h3 id="ttScores">Score</h3>
        <p className="ttDiscloseNone">This timetable has never been scored.</p>
      </section>
    );
  }

  return (
    <section className="ttPanel" aria-labelledby="ttScores">
      <h3 id="ttScores">Score</h3>
      <div className="ttScroll">
        <table className="ttScoreTable">
          <caption className="srOnly">
            Each scoring, with the time it was taken and the penalties it found.
          </caption>
          <thead>
            <tr>
              <th scope="col">Scoring</th>
              <th scope="col">Taken</th>
              <th scope="col">Hard</th>
              <th scope="col">Medium</th>
              <th scope="col">Soft</th>
              <th scope="col">Placed</th>
            </tr>
          </thead>
          <tbody>
            {scorings.map((scoring) => (
              <tr key={scoring.kind}>
                <th scope="row">
                  {scoring.isGeneration ? "As generated" : "As it stands"}
                  <span className="ttScoreKindNote">
                    {scoring.isGeneration
                      ? " — what the solver found, and never changes"
                      : " — what the rules find now"}
                  </span>
                </th>
                <td>{scoring.evaluatedAt}</td>
                <td className="ttNum">{scoring.hard}</td>
                <td className="ttNum">{scoring.medium}</td>
                <td className="ttNum">{scoring.soft}</td>
                <td className="ttNum">
                  {scoring.placed} of {scoring.required}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

/** Whether a timetable can be run at all, and whether it is complete. */
export function UsabilityLine(props: {
  counts: FindingCounts;
  placed: number;
  required: number;
  schoolName: string;
}) {
  const { counts, placed, required, schoolName } = props;
  const complete = placed >= required;

  return (
    <p className="ttVerdict">
      {counts.hard > 0 ? (
        <span className="ttVerdict--hard">
          <span aria-hidden="true">⚠</span> {counts.hard} hard violation
          {counts.hard === 1 ? "" : "s"} — this timetable cannot be run.
        </span>
      ) : (
        <span className="ttVerdict--ok">
          No confirmed clash within {schoolName}.
        </span>
      )}{" "}
      {complete ? (
        <span>Every lesson is placed.</span>
      ) : (
        <span className="ttVerdict--partial">
          {placed} of {required} lessons placed — usable, with {required - placed} unplaced.
        </span>
      )}
    </p>
  );
}

/** The findings, with the rule's own sentence where one was available. */
export function FindingsPanel(props: {
  findings: readonly FindingView[];
  counts: FindingCounts;
}) {
  const { findings, counts } = props;

  return (
    <section className="ttPanel" aria-labelledby="ttFindings">
      <h3 id="ttFindings">Findings</h3>
      <p className="ttFindingCounts">
        {counts.hard} hard · {counts.medium} medium · {counts.soft} soft
        {counts.unknown > 0 ? ` · ${counts.unknown} from a newer version of Evara` : ""}
      </p>

      {findings.length === 0 ? (
        <p className="ttDiscloseNone">
          Of the rules this version implements, none is broken by this timetable. That is not
          a claim that the timetable is good or complete.
        </p>
      ) : (
        <ul className="ttFindings">
          {findings.map((finding, at) => (
            <li
              key={`${finding.typeKey}-${at}`}
              className={`ttFinding ttFinding--${finding.level.toLowerCase()}`}
            >
              <p className="ttFindingHead">
                <span className="ttFindingLevel">{finding.level}</span>{" "}
                <code>{finding.typeKey}</code>
                {finding.knownType ? null : (
                  <span className="ttFindingUnknown">
                    {" "}
                    — recorded by a newer version of Evara, which this one cannot evaluate
                  </span>
                )}
              </p>
              {/* The rule's own words where a problem was compiled; the stored fact
                  otherwise. Never a sentence this component composed. */}
              <p className="ttFindingBody">{finding.message ?? finding.detail}</p>
              {finding.startsAt === null ? null : (
                <p className="ttFindingWhen">
                  {finding.startsAt}–{finding.endsAt}
                </p>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

/** What could not be placed, grouped by whether anything proves it impossible. */
export function UnscheduledPanel(props: { unscheduled: readonly UnscheduledView[] }) {
  const { unscheduled } = props;
  if (unscheduled.length === 0) return null;

  const impossible = unscheduled.filter((one) => one.isImpossible);
  const difficult = unscheduled.filter((one) => !one.isImpossible);

  return (
    <section className="ttPanel" aria-labelledby="ttUnplaced">
      <h3 id="ttUnplaced">
        {unscheduled.length} lesson{unscheduled.length === 1 ? "" : "s"} not placed
      </h3>

      {impossible.length > 0 ? (
        <>
          <h4>No timetable can place these</h4>
          <p className="ttUnplacedNote">
            Each of these is impossible as the school is set up now. The setup has to change
            before any timetable can place them.
          </p>
          <ul className="ttUnplaced">
            {impossible.map((one) => (
              <li key={one.activityId}>
                <strong>{one.label ?? one.activityId}</strong>
                {one.reason === null ? null : <span> — {one.reason}</span>}
                {one.diagnosticCode === null ? null : (
                  <code className="ttUnplacedCode">{one.diagnosticCode}</code>
                )}
              </li>
            ))}
          </ul>
        </>
      ) : null}

      {difficult.length > 0 ? (
        <>
          <h4>This run could not place these</h4>
          <p className="ttUnplacedNote">
            {/* Deliberately not "impossible". A construction that ran out of room has
                learnt that *its* arrangement had none, which is a different claim. */}
            These are not impossible — this run simply did not find room for them. Generating
            again with a different seed may place them.
          </p>
          <ul className="ttUnplaced">
            {difficult.map((one) => (
              <li key={one.activityId}>
                <strong>{one.label ?? one.activityId}</strong>
                {one.reason === null ? (
                  <span className="ttUnplacedCause">
                    {" "}
                    — the reason was recorded as <code>{one.cause}</code>
                  </span>
                ) : (
                  <span> — {one.reason}</span>
                )}
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </section>
  );
}

/**
 * Which families a score came from, and the four states that are not the same.
 *
 * ## Nothing here decides which family a rule is in
 *
 * The grouping is `ConstraintType::family`'s, projected by `evara_report::ScoreBreakdown` and
 * carried across as data. This component reads `key`, `label`, three penalties and a count —
 * `ADR 0069` established that the configuration surface reads the registry and never a
 * TypeScript copy, and the findings surface is the same surface asking a different question.
 *
 * ## Four states, rendered four ways
 *
 * | State | How it arrives | What is said |
 * | --- | --- | --- |
 * | the score is unavailable | `breakdown` is `null` | there is nothing to break down |
 * | no findings | `families` is empty, `source` is `EXPLAINED` | of the rules this version implements, none is broken |
 * | a family is not switched on | absent from both `families` and `familiesInForce` | it contributed nothing because it did not run |
 * | not reconstructable | `source` is `STORED` | these are the rows the scoring recorded |
 *
 * Collapsing *"found nothing"* into *"was never asked"* is the failure this table exists to
 * avoid, and `familiesInForce` is the only field that distinguishes them.
 *
 * ## Not a percentage, not a rating, not one number
 *
 * A penalty has no denominator — nothing in Evara knows what a *good* score is for a school —
 * so there is no share-of-total column. And the three severities are compared
 * lexicographically with hard dominating, so they are never summed: three columns, always.
 */
export function BreakdownPanel(props: {
  breakdown: ScoreBreakdownView | null;
  /** What the score is a breakdown *of*, for the heading. */
  of?: string;
}) {
  const { breakdown, of = "this timetable" } = props;

  if (breakdown === null) {
    return (
      <section className="ttPanel" aria-labelledby="ttBreakdown">
        <h3 id="ttBreakdown">Where the score comes from</h3>
        <p className="ttDiscloseNone">
          {/* Deliberately not "the score is zero". A score nobody could compute and a score of
              nought are different facts about a timetable. */}
          This timetable has no score to break down, so there is nothing to attribute.
        </p>
      </section>
    );
  }

  const stored = breakdown.source === "STORED";
  const quiet = breakdown.familiesInForce.filter(
    (key) => !breakdown.families.some((family) => family.key === key),
  );

  return (
    <section className="ttPanel" aria-labelledby="ttBreakdown">
      <h3 id="ttBreakdown">Where the score comes from</h3>

      {breakdown.reconciles ? null : (
        <p className="ttVerdict--hard">
          {/* Not a state — a defect. The components were built from a different set of findings
              from the one the score was computed over, and saying nothing would show a table
              that does not add up. */}
          <span aria-hidden="true">⚠</span> These parts do not add up to the score they
          describe. This is a defect in Evara, not in your data; please report it.
        </p>
      )}

      {breakdown.families.length === 0 && breakdown.unknown.findingCount === 0 ? (
        <p className="ttDiscloseNone">
          Of the rules this version implements, none is broken by {of}. That is not a claim
          that the timetable is good or complete.
        </p>
      ) : (
        <div className="ttScroll">
          <table className="ttScoreTable">
            <caption className="srOnly">
              Each group of rules, the penalties it contributed at each severity, and how many
              findings it holds. The three severities are never added together.
            </caption>
            <thead>
              <tr>
                <th scope="col">Group</th>
                <th scope="col">Hard</th>
                <th scope="col">Medium</th>
                <th scope="col">Soft</th>
                <th scope="col">Findings</th>
              </tr>
            </thead>
            <tbody>
              {breakdown.families.map((family) => (
                <FamilyRow key={family.key} family={family} />
              ))}
              {breakdown.unknown.findingCount > 0 ? (
                <FamilyRow key="unknown" family={breakdown.unknown} unknown />
              ) : null}
            </tbody>
            <tfoot>
              <tr>
                <th scope="row">Total</th>
                <td className="ttNum">{breakdown.total.hard}</td>
                <td className="ttNum">{breakdown.total.medium}</td>
                <td className="ttNum">{breakdown.total.soft}</td>
                <td />
              </tr>
            </tfoot>
          </table>
        </div>
      )}

      {quiet.length > 0 ? (
        <p className="ttBreakdownQuiet">
          {quiet.length} group{quiet.length === 1 ? " has" : "s have"} rules in force that found
          nothing: {quiet.join(", ")}.
        </p>
      ) : null}

      {stored ? (
        <p className="ttBreakdownSource">
          {/* `familiesInForce` is empty with no meaning here, so the screen must not read it as
              "no rule is running". */}
          These are the findings the scoring recorded. Evara could not rebuild this timetable's
          problem, so it cannot say which rules are in force now.
        </p>
      ) : null}
    </section>
  );
}

/** One group's row. */
function FamilyRow(props: { family: FamilyScore; unknown?: boolean }) {
  const { family, unknown = false } = props;
  return (
    <tr>
      <th scope="row">
        {family.label}
        {unknown ? null : (
          <span className="ttBreakdownRules"> — {family.typeKeys.join(", ")}</span>
        )}
      </th>
      <td className="ttNum">{family.hard === 0 ? "—" : family.hard}</td>
      <td className="ttNum">{family.medium === 0 ? "—" : family.medium}</td>
      <td className="ttNum">{family.soft === 0 ? "—" : family.soft}</td>
      <td className="ttNum">{family.findingCount}</td>
    </tr>
  );
}
