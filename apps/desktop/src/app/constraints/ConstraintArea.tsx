/**
 * The Constraints area: every rule Evara evaluates, grouped, with what tunes it.
 *
 * ## What the screen is *for*
 *
 * The architecture has called constraints first-class data since ADR 0005 — a table, a
 * repository, a schema per type, a weight column — and until M13 nothing wrote any of it.
 * This is the surface that makes the claim true, and the thing it most has to get right is
 * the one ADR 0039 settled: **the nine rules are mandatory in the registry, not stored as
 * rows.** A rule with no row is not off. It is running at the level Evara ships, and the
 * listing says so rather than showing an empty table and leaving the user to guess.
 *
 * So nothing here seeds a row, a delete is described as *returning a rule to its shipped
 * level*, and the level a mandatory rule may run at is read from the registry rather than
 * decided here.
 *
 * ## One answer about which school, and which term
 *
 * The school is the shell's, handed down, like `SchoolSetup`'s and `TimetableArea`'s — ADR
 * 0023 scopes the interface to one school, and `key={school.id}` discards every piece of
 * per-school state on a switch. The **term** is this area's own, because a configuration can
 * name one and "what is in force" is a different answer for each: viewing the whole year and
 * viewing Autumn are two true statements, and the screen says which one it is showing.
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
  ConstraintRuleView,
  ConstraintScopeEntry,
  School,
  Term,
} from "@evara/domain";

import {
  constraintOverview,
  constraintScopeOrphans,
  deleteConstraint,
} from "../../ipc/constraints";
import {
  describeSetupError,
  isConflict,
  listAcademicYears,
  listSchools,
  listTerms,
} from "../../ipc/setup";
import { Banner, ConfirmDialog, Loading, Panel } from "../ui/Shell";
import { ConstraintEditor } from "./ConstraintEditor";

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
  const [orphans, setOrphans] = useState<readonly ConstraintScopeEntry[]>([]);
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

  return (
    <div className="constraintArea">
      <header className="constraintHead">
        <div>
          <span className="eyebrow">CONSTRAINTS</span>
          <h2>What Evara checks when it builds a timetable</h2>
          <p className="muted">
            Every rule below is evaluated whether or not it has been configured here.
            Configuring one changes how much it matters, not whether it is checked.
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

          {families.map(([label, rules]) => (
            <Panel key={label} title={label}>
              <ul className="constraintList">
                {rules.map((rule) => (
                  <RuleRow
                    key={rule.meta.key}
                    rule={rule}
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
          />
        )}
      </ConfirmDialog>
    </div>
  );
}

/**
 * What removing a configuration actually does.
 *
 * Said before it happens, because the obvious reading is the wrong one: removing a row looks
 * like switching a rule off and is the opposite — it returns the rule to the level Evara
 * ships. ADR 0039 is what makes that true, and a confirmation that did not say so would be
 * inviting somebody to "disable" a clash check.
 */
function DeleteExplanation(props: { held: ConstraintConfiguredView; known: boolean }) {
  const key = props.held.instance.typeKey;
  return (
    <>
      <p>
        The configuration for <strong>{key}</strong> will be removed from this campus file.
      </p>
      {props.known ? (
        <p>
          <strong>This does not switch the rule off.</strong> Evara evaluates it whatever this
          table holds; removing the configuration returns it to the severity and weight Evara
          ships with.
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

/** One rule, with what the registry says and what the school has made of it. */
function RuleRow(props: {
  rule: ConstraintRuleView;
  busy: boolean;
  onConfigure: () => void;
  onEdit: (instance: ConstraintInstance) => void;
  onRemove: (held: ConstraintConfiguredView) => void;
}) {
  const { rule, busy, onConfigure, onEdit, onRemove } = props;
  const { meta, effective, instances } = rule;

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
        </h4>
        <p className="muted">{meta.description}</p>
        <dl className="constraintFacts">
          <div>
            <dt>Severity</dt>
            <dd>{effective === null ? "Not in force" : effective.level}</dd>
          </div>
          <div>
            <dt>Weight</dt>
            <dd>{effective === null ? "—" : effective.weight}</dd>
          </div>
          <div>
            <dt>Configuration</dt>
            <dd>
              {instances.length === 0
                ? "Evara default"
                : effective?.instanceId
                  ? "Configured"
                  : "Configured, not in force"}
            </dd>
          </div>
        </dl>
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
          {instances.length === 0 ? "Configure…" : "Add another…"}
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
