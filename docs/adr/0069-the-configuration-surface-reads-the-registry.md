# ADR 0069 — The configuration surface reads the registry, and never seeds a row

- Status: **Accepted**
- Date: 2026-12-20
- Milestone: **M13**, the constraint configuration surface
  ([POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](../POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) §8.1)
- Builds on: [ADR 0005](0005-constraints-as-data.md) (constraints are data and the schema
  generates the form), [ADR 0039](0039-a-mandatory-constraint-lives-in-the-registry.md) (a
  rule whose absence would make a timetable wrong lives in the registry, not in a row),
  [ADR 0012](0012-records-are-the-ipc-contract.md), [ADR 0027](0027-revisions-are-checked-on-write.md)
- Closes: §2.9 **G-1**. Corrects **G-5**.

## Context

The architecture has called constraints *first-class data* since ADR 0005. `V16` shipped the
two tables in M5, `evara-db` shipped the repository, `evara-constraints` shipped the registry,
nine evaluators and a JSON Schema each, and `Registry::compile` turns a stored row into a rule.

**Nothing wrote any of it.** There was no `constraint_*` command and no screen, so the weight
column, the level column, the term column and the `params` column were reachable only from a
test. The post-M12 analysis called this the gap that gates everything else, and acceptance row
**B-09** — *"Constraints: weights, term scoping, parameters; a mandatory rule cannot be
weakened"* — was unsatisfiable for a reason that had nothing to do with the deferred manual
pass.

Four things about the existing design make the obvious screen the wrong one.

1. **No row does not mean off.** All nine rules are mandatory in the registry. A table of
   `constraint_instance` rows is empty in every project that exists, and a screen that
   rendered that table would show a school nine rules it was not running — the exact
   impression ADR 0039 was written to prevent.
2. **Compilation is all-or-nothing.** One stored row this build cannot read makes
   `Registry::compile` refuse the whole set, so *nothing* is in force, not merely that row.
3. **Two authorities refuse a write**, and only one of them can see the parameter schemas.
4. **The data model permits several rows per rule.** There is no uniqueness index on
   `(school_id, type_key, term_id)`, and `Registry::compile` keeps the first that applies.

## Decision

### 1. Every fact about a rule is read from the registry; nothing is restated

`ConstraintType` gains `display_name`, `description`, `family`, `permits_level`,
`permits_disabling` and `permitted_levels`, beside the `key`, `default_level`, `is_mandatory`
and `supports_narrowing` it already had. `ConstraintTypeView` projects them and holds no table
of its own, and **no list of rules, levels or families exists in TypeScript**.

The alternative — a small metadata table in the Tauri crate, or a `CONSTRAINT_LABELS` map in
React — was rejected for the reason ADR 0001 and ADR 0009 reject every mirror: it is right on
the day it is written. A tenth type would be registered, evaluated, and invisible on the
screen that claims to list every rule.

`permits_level` is the load-bearing one. ADR 0039 §3's raise-only floor was written out twice
— once in `Registry::compile`, once in the repository's `validate` — and M13 needed it a third
time, to decide which severities a `<select>` offers. Three copies of `level > shipped` is two
too many, so the predicate moved to `ConstraintType` and all three callers read it. **The floor
the interface explains and the floor the engine enforces are now the same function.**

### 2. The overview is a projection of `Registry::compile`, not a second merge

`constraint_overview` reads the rows, calls `Registry::compile_row` on each and
`Registry::compile` on the set, and reports what came back. It does not decide which row wins,
which rows apply to a term, or what an unconfigured rule runs at — all three are answers the
registry already gives, and a second implementation of any of them is `CLAUDE.md` §2's most
important rule broken in the place a configuration screen usually breaks it.

`Registry::compile_row` is `compile`'s existing per-row body, made public. It is **not** a new
validator: a row it accepts is a row `compile` accepts, because it is the same function, and a
test drives both over the same candidates and insists they agree.

Three consequences are visible on the screen and each is deliberate:

- a rule with no row shows the **shipped** level and weight, labelled *Evara default*;
- a second row for one rule shows as **shadowed**, because the engine ignores it and a screen
  that showed it as in force would be describing a configuration that does not run;
- when any row is unreadable, **every** rule shows *Not in force*, with the refusal named.
  That is `compile`'s all-or-nothing rule told honestly. Falling back to the nine shipped
  defaults would have been friendlier and would have been a lie: a solve in that state refuses
  to start.

### 3. Nothing is seeded, and a delete is described as a restore

No command creates a default row, and the deletion confirmation says, in those words, that
removing a configuration *does not switch the rule off* — it returns it to the level and weight
Evara ships. The obvious reading of a **Remove** button is the opposite of what it does, and
ADR 0039's whole value is that no deletion can disable a safety check.

### 4. The two refusals stay apart, and both run before the write

`SetupError::ConstraintRefused { type_key, part, message }` is a new kind, carrying which part
of the configuration the **registry** would not accept. `SetupError::Invalid` stays the
**project's** refusal.

A write runs `Constraints::check` — the repository's existing value-level validation, made
public — and then `Registry::compile_row`, both **before** `Constraints::create`. The order is
deliberate: the repository's messages name the remedy (*"remove the configuration to return it
to HARD"*) and the registry's are the engine's own, so a user who weakened a mandatory rule
gets the first and a user who mistyped a parameter gets the second, attached to the parameter
control.

Rejected: letting `create` be the only gate. The repository cannot see the schemas, so it would
have accepted `{"allowBreakSpan": "yes"}` and the next solve would have been the first thing to
notice — a stored configuration that refuses to compile, written by Evara's own screen.

Rejected also: giving `evara-db` a dependency on `evara-constraints` to close the gap at the
repository. `ARCHITECTURE.md` §3 forbids it, and ADR 0039 §5 already records the division as
the price of that rule rather than an oversight.

### 5. A disabled control is not an explanation

A mandatory rule has **no** enable switch rather than a greyed-out one, and the severities it
cannot run at are **absent from the list** with a sentence saying why. A disabled input cannot
be focused, so a reason reachable only through its `title` is unreachable by keyboard and by
touch — the same argument `CrudSpec.deleteBlockedBy` makes about a delete that will never work.

The sentences are composed in Rust (`levelNote`, `enabledNote`, `narrowingNote`) for the reason
`SetupError` carries its own wording: one place, rather than one per screen that shows it.

### 6. The parameter form is generated, and an unsupported construct is an error

`readSchema` turns a published JSON Schema into the existing `FieldSpec[]` the School Setup
forms already use — booleans, integers, numbers, strings, enumerations, bounds, required
fields, defaults. It is **not** a general-purpose JSON Schema framework, and a construct it
cannot draw is a **named refusal** rather than a missing control: drawing nothing and then
saving would silently discard whatever the form could not show. The same rule covers a stored
key the schema does not declare, which is reported with the key in it.

Round-tripping is exact rather than equivalent: the reader carries which keys the stored object
actually held, and the writer emits a key when it was held, when it is required, or when its
value differs from the schema's default. `{}` stays `{}` and `{"allowBreakSpan": false}` stays
`{"allowBreakSpan": false}` — the two mean the same thing to the evaluator and are different
things to a reader. Zero, `false` and the empty string are values; only a *blank* optional input
is an absence, and the control's hint says that blank restores the rule's own default.

### 7. Scope narrowing is an explanation, not a control

None of the nine can be narrowed. M13 ships the sentence and no picker, which is ADR 0039 §4
surfaced rather than re-litigated — a picker that refused every selection would be worse than
an absent one. The orphan sweep **is** exposed, read-only: a dangling scope reference is
evidence about a record that was removed, and repairing it automatically would destroy the
evidence.

### 8. The mutation inventory, extended

ADR 0027 §3 classified the 84 mutation commands that existed when it was written; ADR 0029 §8
added Stage C's 16, for 100. M13 adds **three**, and every one is classified so neither
inventory has a hole.

| ADR 0027 category | M13's | Contract |
| --- | --- | --- |
| 1. Single-record update | `constraint_update` | `expectedRev`, checked atomically |
| 2. Single-record delete | `constraint_delete` | `expectedRev`, checked atomically |
| 8. Creation | `constraint_create` | none: there is no previous version of a row that does not exist |

**Two of the three take `expectedRev`**, bringing the project to **103 mutations of which 55
carry a revision**. No command handler constructs an `Expected::Any`; the only one in the
constraint path is `Constraints::delete`'s cascade over `constraint_ref`, which predates M13
and is ADR 0027 §4's first documented kind.

The six read-only commands — `constraint_types`, `constraint_overview`, `constraint_list`,
`constraint_get`, `constraint_validate`, `constraint_scope_orphans` — write nothing.
`constraint_validate` in particular is a **question**: it runs both authorities and returns a
verdict, and a test asserts that asking leaves the table as it found it.

## Consequences

- A school can set a severity, a weight, a term and a rule's parameters on any of the nine,
  and **B-09 becomes satisfiable** — it moves from *unsatisfiable* to *implementable, awaiting
  the deferred manual pass*.
- `ConstraintType` is now where a rule's *presentation* lives as well as its semantics. That is
  a deliberate widening of `evara-core`: a static string is not I/O, and splitting one type's
  metadata across two crates would have made "the registry is the authority" false in detail
  while remaining true in outline.
- **No migration, no new type, no evaluator change, no solver change, no scoring change.** The
  differential gate, the determinism assertions and every existing constraint test are
  untouched, and `Registry::compile(&[], None) == Registry::mandatory()` is asserted from the
  command layer as well as from the registry's own suite.
- **A weight cannot buy its way past the floor**, and that is now asserted from two directions:
  the level is refused at the boundary, and `Score`'s lexicographic order means one hard
  violation outranks any soft penalty. The second is existing behaviour; the test exists so a
  future scoring change cannot quietly make the first the only protection.
- **Not claimed**: that the nine rules are the useful set. They are the *correctness* set. No
  soft constraint exists and nothing optimises preferences — M14. The README said otherwise and
  no longer does (**G-5**).
- **Not claimed either**: that the screen has been used. No manual GUI or installed-application
  acceptance has been performed; M22 owns all of it.
