/**
 * The Constraints area: every rule Evara evaluates, grouped, with what tunes it.
 *
 * ## What the screen is *for*
 *
 * The architecture has called constraints first-class data since ADR 0005 — a table, a
 * repository, a schema per type, a weight column — and until M13 nothing wrote any of it.
 * This is the surface that makes the claim true, and the thing it most has to get right is
 * the one ADR 0039 settled: **the nine mandatory rules are mandatory in the registry, not
 * stored as rows.** One of those with no row is not off. It is running at the level Evara
 * ships, and the listing says so rather than showing an empty table and leaving the user to
 * guess.
 *
 * So nothing here seeds a row, and the level a mandatory rule may run at is read from the
 * registry rather than decided here.
 *
 * ## Since M14 Stage 2, *"a rule with no row is not off"* is true of nine of twelve
 *
 * The three M14 added are **optional and ship off**, which makes two sentences this screen
 * used to be able to say unsafe. *"Not in force"* meant *"the configuration does not
 * compile"* and now also means *"nobody asked for this rule"*; *Remove* meant *"return it to
 * the shipped level"* and now also means *"stop running it"*. Neither is worked out here:
 * `ConstraintRuleView.status` is computed in Rust over five named states and the copy is
 * chosen from it, for the same reason every other fact about a rule is projected rather than
 * restated.
 *
 * ## A number entered and not enforced is disclosed
 *
 * `teacher.max_periods_per_day` has been storable since `V10` and read by nothing until M14.
 * The rule that reads it ships off, so the ordinary state after upgrading is *a limit a
 * school entered that is not being applied*. `ConstraintOverview.unenforced` counts those and
 * the rule's row says so — a fact, next to the switch that changes it. Nothing here turns a
 * rule on.
 *
 * ## One answer about which school, and which term
 *
 * The school is the shell's, handed down, like `SchoolSetup`'s and `TimetableArea`'s — ADR
 * 0023 scopes the interface to one school, and `key={school.id}` discards every piece of
 * per-school state on a switch. The **term** is this area's own, because a configuration can
 * name one and "what is in force" is a different answer for each: viewing the whole year and
 * viewing Autumn are two true statements, and the screen says which one it is showing.
 *
 * ## The lists a parameter can be chosen from are read here, once
 *
 * `subject-time-window` is the first rule whose parameters name **rows** — the school's own
 * subjects — and the first whose form therefore needs data the registry does not carry. The
 * read happens here rather than in the editor for the reason every other read does: it is
 * scoped to the shell's school, it is guarded against a stale response, and a form that issued
 * its own would be a second place a slower request could land under the wrong school's name.
 *
 * The period ordinals come from the same place the grid does — the school's period structures —
 * and are **deduplicated across schedules**, because an ordinal means *"the Nth period of
 * whichever schedule the lesson runs under"*. Offering "period 1" twice because two campuses
 * both have one would be offering the same answer under two labels.
 *
 * ## A stale response cannot populate the screen
 *
 * Every read carries the `(school, term)` it was issued for and is dropped if either has
 * moved on. Without it the slower of two round trips lands last, and a user who switched
 * school mid-request would be looking at one school's configuration under another's name.
 */
import { useCallback, useEffect, useMemo, useState } from "react";

import type {
  ConstraintConfiguredView,
  ConstraintInstance,
  ConstraintOverview,
  ConstraintRecommendationView,
  ConstraintRuleStatus,
  ConstraintRuleView,
  ConstraintScopeEntry,
  School,
  Term,
  UnenforcedInputView,
} from "@evara/domain";

import {
  applyConstraintRecommendation,
  constraintOverview,
  constraintRecommendation,
  constraintScopeOrphans,
  deleteConstraint,
} from "../../ipc/constraints";
import {
  describeSetupError,
  isConflict,
  listAcademicYears,
  listPeriodStructures,
  listPeriods,
  listSchools,
  listSubjects,
  listTerms,
} from "../../ipc/setup";
import type { Choice } from "../ui/Field";
import { Banner, ConfirmDialog, Loading, Panel } from "../ui/Shell";
import { ConstraintEditor } from "./ConstraintEditor";
import type { ChoiceSources } from "./schemaForm";

export function ConstraintArea(props: {
  schoolId: string | null;
  onOpenSection?: (section: string) => void;
}) {
  const { schoolId, onOpenSection } = props;
  const [schools, setSchools] = useState<School[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    listSchools()
      .then((found) => {
        if (live) setSchools(found);
      })
      .catch((e: unknown) => {
        if (live) setError(describeSetupError(e));
      });
    return () => {
      live = false;
    };
  }, []);

  if (error !== null) return <Banner tone="error">{error}</Banner>;
  if (schools === null) return <Loading what="constraints" />;

  const school = schools.find((one) => one.id === schoolId) ?? schools[0] ?? null;
  if (school === null) {
    return (
      <div className="constraintArea">
        <h2>Constraints</h2>
        <p className="muted">
          This campus file describes no school yet. A rule is configured for one school, so
          there is nothing to configure until one exists.{" "}
          <button
            type="button"
            className="linkish"
            onClick={() => onOpenSection?.("schools")}
          >
            Create one under Schools
          </button>
          .
        </p>
      </div>
    );
  }

  // Remounts on a school switch, discarding the open editor, the pending delete and the
  // term selection below. See this module's header.
  return <Area key={school.id} school={school} />;
}

/** What the editor is open on, if anything. */
interface Editing {
  readonly rule: ConstraintRuleView;
  readonly instance: ConstraintInstance | null;
}

function Area(props: { school: School }) {
  const { school } = props;

  const [termId, setTermId] = useState<string | null>(null);
  const [terms, setTerms] = useState<readonly Term[]>([]);
  const [overview, setOverview] = useState<ConstraintOverview | null>(null);
  const [recommendation, setRecommendation] = useState<ConstraintRecommendationView | null>(
    null,
  );
  const [orphans, setOrphans] = useState<readonly ConstraintScopeEntry[]>([]);
  const [subjectChoices, setSubjectChoices] = useState<readonly Choice[]>([]);
  const [periodChoices, setPeriodChoices] = useState<readonly Choice[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [stale, setStale] = useState<string | null>(null);
  const [editing, setEditing] = useState<Editing | null>(null);
  const [pendingDelete, setPendingDelete] = useState<ConstraintConfiguredView | null>(null);
  const [busy, setBusy] = useState(false);
  const [nonce, setNonce] = useState(0);

  const reload = useCallback(() => {
    setStale(null);
    setNonce((n) => n + 1);
  }, []);

  // Terms belong to academic years, and every one of the school's is offered: a rule can be
  // scoped to any term of any year, and `term_id` carries no year of its own.
  useEffect(() => {
    let live = true;
    listAcademicYears(school.id)
      .then(async (years) => {
        const found = await Promise.all(years.map((year) => listTerms(year.id)));
        if (live) setTerms(found.flat());
      })
      .catch(() => {
        if (live) setTerms([]);
      });
    return () => {
      live = false;
    };
  }, [school.id]);

  useEffect(() => {
    let live = true;
    setOverview(null);
    constraintOverview(school.id, termId)
      .then((found) => {
        // The guard that matters: a response for a school or term that is no longer in view
        // must not reach the screen. `live` closes over this effect's own arguments, so a
        // slower earlier request cannot land after a faster later one.
        if (!live) return;
        setOverview(found);
        setError(null);
      })
      .catch((e: unknown) => {
        if (!live) return;
        setOverview(null);
        setError(describeSetupError(e));
      });
    return () => {
      live = false;
    };
  }, [school.id, termId, nonce]);

  useEffect(() => {
    let live = true;
    constraintScopeOrphans()
      .then((found) => {
        if (live) setOrphans(found);
      })
      .catch(() => {
        if (live) setOrphans([]);
      });
    return () => {
      live = false;
    };
  }, [school.id, nonce]);

  // The lists a schema-declared array is chosen from. Both reads are guarded the same way every
  // other read on this screen is, and a failure leaves the picker **empty** rather than
  // unusable: a rule whose subjects could not be listed is a rule that cannot be configured
  // right now, which is a truthful thing for a form to show.
  useEffect(() => {
    let live = true;
    listSubjects(school.id)
      .then((found) => {
        if (!live) return;
        setSubjectChoices(
          found.map((subject) => ({ value: subject.id, label: subject.name })),
        );
      })
      .catch(() => {
        if (live) setSubjectChoices([]);
      });
    return () => {
      live = false;
    };
  }, [school.id, nonce]);

  useEffect(() => {
    let live = true;
    listPeriodStructures(school.id)
      .then((structures) =>
        Promise.all(structures.map((structure) => listPeriods(structure.id))),
      )
      .then((lists) => {
        if (!live) return;
        // Deduplicated across schedules: an ordinal is a position within one schedule, so two
        // campuses both having a period 1 is one choice and not two.
        const ordinals = new Set<number>();
        for (const periods of lists) {
          for (const period of periods) ordinals.add(period.ordinal);
        }
        setPeriodChoices(
          [...ordinals]
            .sort((left, right) => left - right)
            .map((ordinal) => ({ value: String(ordinal), label: `Period ${ordinal}` })),
        );
      })
      .catch(() => {
        if (live) setPeriodChoices([]);
      });
    return () => {
      live = false;
    };
  }, [school.id, nonce]);

  // What Evara suggests, and what applying it would change. Its own read rather than a
  // field on the overview: the overview answers "what is in force" and this answers "what
  // is not and probably should be", and a screen that conflated them would have to explain
  // why a rule appears twice. Guarded against a stale response like every other read here.
  useEffect(() => {
    let live = true;
    setRecommendation(null);
    constraintRecommendation(school.id)
      .then((found) => {
        if (live) setRecommendation(found);
      })
      .catch(() => {
        // A recommendation nobody can read is not an error the screen should shout about:
        // everything below still works, and the panel simply does not appear.
        if (live) setRecommendation(null);
      });
    return () => {
      live = false;
    };
  }, [school.id, nonce]);

  const applyRecommendation = useCallback(() => {
    if (busy) return;
    setBusy(true);
    setError(null);
    applyConstraintRecommendation(school.id, termId)
      // The returned view is deliberately **not** written into state. `reload` re-reads both
      // the overview and the recommendation, and two writers for one fact is a race the
      // stale-response guard above does not cover: the slower of the two would win. The
      // command returns it because a caller that is not this screen wants it.
      .then(() => reload())
      .catch((e: unknown) => setError(describeSetupError(e)))
      .finally(() => setBusy(false));
  }, [busy, reload, school.id, termId]);

  const confirmDelete = useCallback(() => {
    if (pendingDelete === null || busy) return;
    const row = pendingDelete.instance;
    setBusy(true);
    setError(null);
    deleteConstraint(school.id, row.id, row.rev)
      .then(() => {
        setPendingDelete(null);
        setEditing(null);
        reload();
      })
      .catch((e: unknown) => {
        setPendingDelete(null);
        if (isConflict(e)) setStale(describeSetupError(e));
        else setError(describeSetupError(e));
      })
      .finally(() => setBusy(false));
  }, [busy, pendingDelete, reload, school.id]);

  /** The rules, in the registry's order, grouped by the family each declares. */
  const families = useMemo(() => grouped(overview?.rules ?? []), [overview]);

  /** The lists a schema-declared array parameter is chosen from. */
  const choiceSources = useMemo<ChoiceSources>(
    () => ({ subjects: subjectChoices, periodOrdinals: periodChoices }),
    [subjectChoices, periodChoices],
  );

  return (
    <div className="constraintArea">
      <header className="constraintHead">
        <div>
          <span className="eyebrow">CONSTRAINTS</span>
          <h2>What Evara checks when it builds a timetable</h2>
          <p className="muted">
            Most of the rules below are evaluated whether or not they have been configured
            here, and configuring one of those changes how much it matters rather than
            whether it is checked. A few ship switched off and run only once a school asks
            for them — each row says which it is.
          </p>
        </div>
        <TermPicker terms={terms} value={termId} onChange={setTermId} />
      </header>

      {error !== null && <Banner tone="error">{error}</Banner>}

      {stale !== null && (
        <Banner tone="warning">
          <span>{stale}</span>{" "}
          <button type="button" className="linkish" onClick={reload}>
            Reload the configuration
          </button>
        </Banner>
      )}

      {overview === null ? (
        <Loading what="constraints" />
      ) : (
        <>
          {overview.refusal !== null && (
            <Banner tone="error">
              <strong>This school&apos;s configuration cannot be run.</strong>{" "}
              {overview.refusal.message}. Until it is corrected, generating a timetable will
              refuse to start — so none of the levels and weights below is in force.
            </Banner>
          )}

          {overview.unsupported.length > 0 && (
            <Panel
              title="Rules this version of Evara does not implement"
              note={
                "These were configured by a newer version. They are kept exactly as they " +
                "are — nothing here rewrites them — but this build has no rule to run for " +
                "them, so it refuses the whole configuration rather than pretending to."
              }
            >
              <ul className="constraintUnknown">
                {overview.unsupported.map((held) => (
                  <li key={held.instance.id}>
                    <code>{held.instance.typeKey}</code>
                    <span>
                      {held.refusal?.message ??
                        "This build cannot say what this rule means."}
                    </span>
                    <button
                      type="button"
                      className="linkish danger"
                      disabled={busy}
                      onClick={() => setPendingDelete(held)}
                    >
                      Remove
                    </button>
                  </li>
                ))}
              </ul>
            </Panel>
          )}

          {recommendation !== null && recommendation.rules.length > 0 && (
            <Panel
              title="What most schools switch on"
              note={
                "Evara ships these switched off, because turning a rule on changes the " +
                "timetable a school generates and nobody should have that decided for " +
                "them. They are the three it suggests, and applying them writes exactly " +
                "the rows you could type below — nothing is hidden and anything already " +
                "configured is left alone."
              }
            >
              <ul className="constraintRecommendation">
                {recommendation.rules.map((rule) => (
                  <li key={rule.typeKey}>
                    <div className="recommendedRule">
                      <span className="recommendedName">{rule.name}</span>
                      <span className="recommendedWeight">
                        {rule.level} · weight {rule.weight}
                      </span>
                    </div>
                    <p className="muted">{rule.why}</p>
                    {rule.alreadyConfigured && (
                      <p className="recommendedHeld">
                        Already configured for this school. Applying leaves it as it is.
                      </p>
                    )}
                  </li>
                ))}
              </ul>
              {recommendation.wouldAdd > 0 ? (
                <div className="actions">
                  <button
                    type="button"
                    className="primary"
                    disabled={busy}
                    onClick={applyRecommendation}
                  >
                    Switch on {recommendation.wouldAdd}{" "}
                    {recommendation.wouldAdd === 1 ? "rule" : "rules"}
                  </button>
                </div>
              ) : (
                <p className="muted">
                  Every suggested rule is already configured for this school.
                </p>
              )}
            </Panel>
          )}

          {families.map(([label, rules]) => (
            <Panel key={label} title={label}>
              <ul className="constraintList">
                {rules.map((rule) => (
                  <RuleRow
                    key={rule.meta.key}
                    rule={rule}
                    // The stored values this rule would read and is not. Matched by key
                    // rather than by position: the backend emits an entry only when there
                    // is something to disclose, so the two lists are different lengths.
                    unenforced={
                      overview.unenforced.find(
                        (held) => held.typeKey === rule.meta.key,
                      ) ?? null
                    }
                    busy={busy}
                    onConfigure={() => setEditing({ rule, instance: null })}
                    onEdit={(instance) => setEditing({ rule, instance })}
                    onRemove={setPendingDelete}
                  />
                ))}
              </ul>
            </Panel>
          ))}

          {orphans.length > 0 && (
            <Panel
              title="Scope references pointing at records that are gone"
              note={
                "Reported, never repaired: a dangling reference is evidence about a record " +
                "that was removed, and deleting it would destroy the evidence."
              }
            >
              <ul className="constraintUnknown">
                {orphans.map((row) => (
                  <li key={row.id}>
                    <code>
                      {row.entityKind} {row.entityId}
                    </code>
                    <span>This record no longer exists.</span>
                  </li>
                ))}
              </ul>
            </Panel>
          )}
        </>
      )}

      {editing !== null && (
        <ConstraintEditor
          key={`${editing.rule.meta.key}-${editing.instance?.id ?? "new"}`}
          schoolId={school.id}
          rule={editing.rule}
          instance={editing.instance}
          terms={terms}
          choiceSources={choiceSources}
          onCancel={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            reload();
          }}
          // Re-reads the list underneath and leaves the form standing. ADR 0027 §6:
          // reloading is offered, never performed, and nothing typed is discarded.
          onReload={reload}
        />
      )}

      <ConfirmDialog
        open={pendingDelete !== null}
        title="Remove this configuration?"
        confirmLabel="Remove configuration"
        tone="danger"
        busy={busy}
        onConfirm={confirmDelete}
        onCancel={() => setPendingDelete(null)}
      >
        {pendingDelete && (
          <DeleteExplanation
            held={pendingDelete}
            // Whether this build has a rule to fall back to. Read from the overview rather
            // than guessed: a row naming a rule this version does not implement restores
            // nothing, and saying otherwise would be a promise Evara cannot keep.
            known={(overview?.rules ?? []).some(
              (rule) => rule.meta.key === pendingDelete.instance.typeKey,
            )}
            // Whether there is a shipped rule underneath to fall back *to*. A mandatory
            // rule always runs, so removing a row retunes it; an optional one ships off, so
            // removing the row stops it. Read from the registry's own `mandatory`, never
            // guessed from whether a row happens to exist.
            mandatory={(overview?.rules ?? []).some(
              (rule) =>
                rule.meta.key === pendingDelete.instance.typeKey && rule.meta.mandatory,
            )}
          />
        )}
      </ConfirmDialog>
    </div>
  );
}

/**
 * What removing a configuration actually does.
 *
 * Said before it happens, because the obvious reading is wrong for two of the three cases
 * and they are opposite to each other. For a **mandatory** rule, removing a row looks like
 * switching the rule off and is the reverse — it returns the rule to the level Evara ships
 * (ADR 0039), and a confirmation that did not say so would be inviting somebody to "disable"
 * a clash check. For an **optional** rule, which ships off, removing the row really does stop
 * the rule, and a confirmation reassuring the user that it does not would be the same
 * mistake pointed the other way.
 *
 * `mandatory` comes from the registry's projection rather than from anything inferred here.
 */
function DeleteExplanation(props: {
  held: ConstraintConfiguredView;
  known: boolean;
  mandatory: boolean;
}) {
  const key = props.held.instance.typeKey;
  return (
    <>
      <p>
        The configuration for <strong>{key}</strong> will be removed from this campus file.
      </p>
      {props.known && props.mandatory ? (
        <p>
          <strong>This does not switch the rule off.</strong> Evara evaluates it whatever this
          table holds; removing the configuration returns it to the severity and weight Evara
          ships with.
        </p>
      ) : props.known ? (
        <p>
          <strong>This rule will stop running.</strong> Evara ships it switched off, so there
          is no default underneath for it to fall back to — removing the configuration is how
          it is turned off. Any value the rule reads stays exactly where it is, and switching
          the rule on again later is all it takes to apply it.
        </p>
      ) : (
        <p>
          <strong>This version of Evara has no rule of that name</strong>, so there is nothing
          for it to fall back to — the setting goes away entirely. A newer version of Evara
          would be able to run it. Removing it is what lets this version compile the rest of
          this school&apos;s configuration again.
        </p>
      )}
    </>
  );
}

/**
 * What one rule's state is called, and what it means.
 *
 * One table for the five states `ConstraintRuleStatus` names, so the label and the sentence
 * under it cannot drift apart. The distinction that matters most is the last two against the
 * first three: *not running* is an ordinary state for an optional rule and a defect for a
 * configuration that will not compile, and before M14 the screen had one blank for both.
 */
const STATUS: Record<
  ConstraintRuleStatus,
  { readonly label: string; readonly running: boolean; readonly note: string | null }
> = {
  shippedDefault: {
    label: "Evara default",
    running: true,
    note: null,
  },
  configured: {
    label: "Configured",
    running: true,
    note: null,
  },
  inactiveDefault: {
    label: "Available, not switched on",
    running: false,
    note: "Evara ships this rule off. Nothing evaluates it until this school configures it, so no timetable is being shaped by it today.",
  },
  turnedOff: {
    label: "Switched off",
    running: false,
    note: "A stored configuration for this rule says off. The settings are kept — switching it back on restores them.",
  },
  notCompiled: {
    label: "Nothing is in force",
    running: false,
    note: "This school's configuration cannot be compiled, so no rule is running at all — not only this one. The banner above says which row.",
  },
};

/** One rule, with what the registry says and what the school has made of it. */
function RuleRow(props: {
  rule: ConstraintRuleView;
  unenforced: UnenforcedInputView | null;
  busy: boolean;
  onConfigure: () => void;
  onEdit: (instance: ConstraintInstance) => void;
  onRemove: (held: ConstraintConfiguredView) => void;
}) {
  const { rule, unenforced, busy, onConfigure, onEdit, onRemove } = props;
  const { meta, effective, instances, status } = rule;
  const state = STATUS[status];

  return (
    <li className="constraintRow">
      <div className="constraintRowMain">
        <h4>
          {meta.name}
          {meta.mandatory && (
            <span className="constraintBadge" title={meta.enabledNote ?? undefined}>
              Always evaluated
            </span>
          )}
          {!meta.mandatory && !state.running && (
            <span className="constraintBadge constraintBadge--off">Not running</span>
          )}
        </h4>
        <p className="muted">{meta.description}</p>
        <dl className="constraintFacts">
          <div>
            <dt>Severity</dt>
            {/* Never the shipped level for a rule that is not running: a severity shown
                beside an inactive rule reads as the severity it is being enforced at. */}
            <dd>{effective === null ? "Not in force" : effective.level}</dd>
          </div>
          <div>
            <dt>Weight</dt>
            <dd>{effective === null ? "—" : effective.weight}</dd>
          </div>
          <div>
            <dt>Configuration</dt>
            <dd>{state.label}</dd>
          </div>
        </dl>
        {state.note !== null && <p className="constraintStatusNote">{state.note}</p>}
        {unenforced !== null && (
          <p className="constraintStatusNote constraintStatusNote--attention">
            <strong>
              {unenforced.count} {unenforced.records} in this school{" "}
              {unenforced.count === 1 ? "has" : "have"} {unenforced.holding}
            </strong>
            , and nothing is applying {unenforced.count === 1 ? "it" : "them"} while this rule
            is not running. Switching the rule on here is what makes{" "}
            {unenforced.count === 1 ? "that value" : "those values"} take effect; Evara will
            not do it for you.
          </p>
        )}
        {instances.length > 0 && (
          <ul className="constraintInstances">
            {instances.map((held) => (
              <li key={held.instance.id}>
                <span className={`constraintState constraintState--${held.state}`}>
                  {stateLabel(held)}
                </span>
                <span>
                  {held.instance.level} · weight {held.instance.weight}
                  {held.instance.termId === null ? " · all year" : " · one term"}
                </span>
                <button
                  type="button"
                  className="linkish"
                  disabled={busy}
                  aria-label={`Edit the configuration of ${meta.name}`}
                  onClick={() => onEdit(held.instance)}
                >
                  Edit
                </button>
                <button
                  type="button"
                  className="linkish danger"
                  disabled={busy}
                  aria-label={`Remove the configuration of ${meta.name}`}
                  onClick={() => onRemove(held)}
                >
                  Remove
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
      <div className="constraintRowActions">
        <button
          type="button"
          className="secondary"
          disabled={busy}
          onClick={onConfigure}
          aria-label={`Configure ${meta.name}`}
        >
          {instances.length > 0
            ? "Add another…"
            : meta.mandatory
              ? "Configure…"
              : // An optional rule with no row is not being tuned by configuring it; it is
                // being switched on. The verb has to say which, or the one button on the
                // row understates what pressing it does.
                "Switch on…"}
        </button>
      </div>
    </li>
  );
}

/** What one stored row's state is called on screen. */
function stateLabel(held: ConstraintConfiguredView): string {
  switch (held.state) {
    case "effective":
      return "In force";
    case "otherTerm":
      return "Another term";
    case "shadowed":
      return "Not in force";
    default:
      return "Cannot be read";
  }
}

/** Groups the rules by family, keeping the registry's order within each. */
function grouped(
  rules: readonly ConstraintRuleView[],
): ReadonlyArray<readonly [string, readonly ConstraintRuleView[]]> {
  const order: string[] = [];
  const held = new Map<string, ConstraintRuleView[]>();
  for (const rule of rules) {
    const label = rule.meta.familyLabel;
    if (!held.has(label)) {
      held.set(label, []);
      order.push(label);
    }
    held.get(label)?.push(rule);
  }
  return order.map((label) => [label, held.get(label) ?? []] as const);
}

/**
 * Which term the effective answers are resolved for.
 *
 * "The whole year" is an ordinary selection and the default, because a rule with no term
 * applies all year and that is what every one of the nine does until somebody says
 * otherwise. Hidden entirely when the school has no terms: a selector offering one option
 * is furniture.
 */
function TermPicker(props: {
  terms: readonly Term[];
  value: string | null;
  onChange: (termId: string | null) => void;
}) {
  if (props.terms.length === 0) return null;
  return (
    <div className="constraintTermPicker">
      <label htmlFor="constraint-term">Showing what applies in</label>
      <select
        id="constraint-term"
        value={props.value ?? ""}
        onChange={(event) => props.onChange(event.target.value === "" ? null : event.target.value)}
      >
        <option value="">The whole year</option>
        {props.terms.map((term) => (
          <option key={term.id} value={term.id}>
            {term.name}
          </option>
        ))}
      </select>
    </div>
  );
}
