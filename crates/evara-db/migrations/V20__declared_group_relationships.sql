-- A pair of student groups, answered directly.
--
-- Forward-only and additive. V1-V19 are untouched, nothing is rebuilt and no existing row is
-- rewritten: one new table, its indexes and its triggers. A V19 project opens, migrates and
-- keeps every identifier, every revision and every timetable entry it held, because this
-- migration adds and changes nothing that existed.
--
-- =======================================================================================
-- What a parent declaration cannot say
-- =======================================================================================
--
-- `V16` added `student_group.children_are_disjoint`, which is ADR 0035 Sect. 4's answer: one
-- flag on a parent settles every pair beneath it, quadratically, and a school records what it
-- already knows instead of naming two hundred and fifty children.
--
-- It has one shape it cannot describe, and that shape is the ordinary one. A group has **one**
-- parent, so a parent's children are **one** set, and a flag on that set has to answer every
-- question about it the same way. Two partitions of one cohort -- form classes and option
-- blocks, or form classes and ability sets -- are two sets, and placing both under the cohort
-- leaves a single flag covering both. Worse, the flag can only ever narrow: rules 1 to 6 can
-- *prove* an overlap from a member row, from containment or from arithmetic, and there is no
-- way at all for a school to state one. A school that knows perfectly well that its Year 10
-- Art option draws from 10A, 10B and 10C has, before this table, exactly two options: name
-- every child, or let Evara schedule Art against 10A's Mathematics and report the result as
-- having no confirmed clash.
--
-- A declaration that can only make a timetable **less** constrained is the wrong half to have
-- built first. This is the other half.
--
-- =======================================================================================
-- Why a pair and not a partition
-- =======================================================================================
--
-- A "partition" object -- a named set of sibling groups declared mutually disjoint -- was the
-- other candidate and is a better *interface* for the common case. It is a worse *primitive*:
-- it cannot state an overlap at all, which is the half that is missing, and every partition
-- is expressible as the pairs it implies while the reverse is false. So the stored primitive
-- is the pair, and a partition is something a screen may offer later by writing several rows
-- at once. ADR 0085 records the choice.
--
-- =======================================================================================
-- Unordered, canonically
-- =======================================================================================
--
-- A relationship between two groups is symmetric, and a table that stored (A, B) and (B, A)
-- as two rows would let a school hold two answers to one question. `CHECK (first < second)`
-- on the text identifiers makes one of the two orderings unrepresentable, which is what makes
-- the UNIQUE index an exact statement of "one answer per pair" rather than an approximate
-- one. The repository canonicalises before it writes; the CHECK is what holds when something
-- else does not.
--
-- No COALESCE is needed in the uniqueness rule, because neither column is nullable --
-- `CLAUDE.md`'s rule about a nullable column in a UNIQUE index is why that is worth saying
-- out loud rather than leaving to inspection.
--
-- =======================================================================================
-- No school_id column
-- =======================================================================================
--
-- `student_group` carries one, so this resolves a school through its parents the way every
-- school-owned child does -- `CLAUDE.md`: "A child's school is resolved through its parent
-- chain, never by adding it a second school_id column." `line` and `activity_link` carry one
-- directly because a line has no parent in the lesson chain to resolve through; a group pair
-- has two. A trigger pair refuses a pair whose two groups belong to different schools: such a
-- row would be read by neither school's solve, because generation is scoped to one school
-- (ADR 0032).

-- =======================================================================================
-- student_group_overlap -- what a school has said about one pair of its groups
-- =======================================================================================

CREATE TABLE student_group_overlap (
    id              TEXT    PRIMARY KEY NOT NULL,
    first_group_id  TEXT    NOT NULL REFERENCES student_group (id) ON DELETE RESTRICT,
    second_group_id TEXT    NOT NULL REFERENCES student_group (id) ON DELETE RESTRICT,
    -- Two values, and deliberately not three. "Not stated" is the absence of a row, exactly
    -- as it is for `children_are_disjoint`; a stored row that says nothing would be a state
    -- the repository then has to keep apart from no row at all, for no gain.
    relation        TEXT    NOT NULL CHECK (relation IN ('OVERLAPS', 'DISJOINT')),
    -- Why the school said it, for a report that has to explain a refusal to somebody who did
    -- not enter it. The same role `activity_link.reason` plays.
    note            TEXT             CHECK (note IS NULL OR length(trim(note)) > 0),
    created_at      TEXT    NOT NULL,
    updated_at      TEXT    NOT NULL,
    rev             INTEGER NOT NULL DEFAULT 1 CHECK (rev >= 1),
    -- A group against itself is rule 2's business and is answered without asking anybody.
    CHECK (first_group_id <> second_group_id),
    -- Canonical ordering, so (A, B) and (B, A) are one row and not two answers.
    CHECK (first_group_id < second_group_id),
    UNIQUE (first_group_id, second_group_id)
) STRICT;

CREATE INDEX idx_student_group_overlap_first ON student_group_overlap (first_group_id);
CREATE INDEX idx_student_group_overlap_second ON student_group_overlap (second_group_id);

-- Both groups belong to one school.
CREATE TRIGGER student_group_overlap_same_school_insert
BEFORE INSERT ON student_group_overlap FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'both groups of a declared relationship must belong to one school')
    WHERE (SELECT school_id FROM student_group WHERE id = NEW.first_group_id)
       <> (SELECT school_id FROM student_group WHERE id = NEW.second_group_id);
END;

CREATE TRIGGER student_group_overlap_same_school_update
BEFORE UPDATE ON student_group_overlap FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'both groups of a declared relationship must belong to one school')
    WHERE (SELECT school_id FROM student_group WHERE id = NEW.first_group_id)
       <> (SELECT school_id FROM student_group WHERE id = NEW.second_group_id);
END;
