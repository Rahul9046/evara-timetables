-- Lines, lesson relationships, permitted rooms, resource demand and expected attendance.
--
-- M15's one migration. Forward-only. V1-V18 are untouched, **nothing is rebuilt**, and no
-- existing row is rewritten: four new tables, one added nullable column, their indexes and
-- their triggers. A released migration is immutable, so additive is not a style preference
-- here -- it is what lets an existing project open without a data migration.
--
-- =======================================================================================
-- What this file deliberately does NOT contain
-- =======================================================================================
--
-- `POST-M12-FUNCTIONAL-GAP-ANALYSIS.md` Sect. 8.3 plans seven tables and four columns for
-- `V19`. The MVP-first reduction of M15 builds five of the eleven and defers the rest, and
-- two of the omissions are worth naming because their absence is what keeps this migration
-- additive:
--
--   * **No `activity.school_id` and no `activity.kind`.** Those are what non-lesson
--     activities -- assembly, meeting, homeroom, yard duty -- need, and **D43** is the
--     decision that gates them. Adding them means a complement CHECK on `activity`, which is
--     a STRICT table, and widening a CHECK is ADR 0020's twelve-step in-place rebuild. The
--     reduced scope does not include non-lesson activities, so D43 stays open and
--     `CLAUDE.md`'s rule that no table in the `subject -> course -> class_section ->
--     activity` chain carries a `school_id` stands unamended.
--   * **No `campus_travel`.** Campus travel-time optimisation is explicitly deferred.
--
-- Also absent: a load-weighting column on `teacher_school`, `course_request`, and anything a
-- duty roster would need. Each is in the post-MVP backlog with its own row in ROADMAP.md.
--
-- =======================================================================================
-- Where each structure hangs, and why it is the class_section and not the activity
-- =======================================================================================
--
-- The gap analysis names `activity_room_candidate` and `activity_resource`; this file writes
-- `class_section_room` and `class_section_resource`. The departure is deliberate and is
-- recorded in docs/adr/0079-a-lesson-owns-its-rooms-and-its-resources.md. The short version:
-- every other room and resource fact a lesson has already hangs off the section -- the
-- required room type is on the `course`, the campus on the `class_section`, and
-- `SectionFact::room_candidates` is compiled per section -- so a per-occurrence list would be
-- a second place for the same question to be answered, and the question a school actually
-- asks is "which rooms may Chemistry 11A use?" rather than "which rooms may its third period
-- of the week use?".
--
-- A line and a relationship also address **sections**, and their occurrences are paired
-- positionally: the first lesson of each member runs with the first of the others. That rule
-- is `evara_core::scheduling::relationships::pair_positionally` and is stated in
-- docs/adr/0077-a-line-is-a-set-of-sections-paired-by-position.md. Nothing here stores a
-- pairing, because a pairing derived from `split_index` cannot drift from the rows it is
-- derived from and a stored one can.
--
-- =======================================================================================
-- Ownership, and the one column that is not resolved through the chain
-- =======================================================================================
--
-- `line` and `activity_link` carry `school_id` directly. They are **not** in the lesson
-- chain: a line is an object a school builds and names, and a relationship is a statement a
-- school makes, so neither has a parent to resolve a school through. The membership tables
-- resolve theirs through `class_section -> course -> subject` as every school-owned child
-- does, and a trigger pair on each refuses a member whose school is not the parent's.
--
-- ON DELETE is RESTRICT on every ownership edge and CASCADE nowhere, per `CLAUDE.md`. The
-- membership rows are the one place a repository clears children itself, inside the same
-- transaction, so `rev` stays truthful -- which is the same shape `remove_teacher_from_school`
-- already has.

-- =======================================================================================
-- line -- a named set of sections whose corresponding lessons run together
-- =======================================================================================

CREATE TABLE line (
    id         TEXT    PRIMARY KEY NOT NULL,
    -- Direct, because a line has no parent in the lesson chain to resolve one through. See
    -- this file's header.
    school_id  TEXT    NOT NULL REFERENCES school (id) ON DELETE RESTRICT,
    name       TEXT    NOT NULL CHECK (length(trim(name)) > 0),
    -- Optional short form, for a report that has no room for "Year 11 Line A".
    code       TEXT             CHECK (code IS NULL OR length(trim(code)) > 0),
    created_at TEXT    NOT NULL,
    updated_at TEXT    NOT NULL,
    rev        INTEGER NOT NULL DEFAULT 1 CHECK (rev >= 1),
    UNIQUE (school_id, name)
) STRICT;

-- Unique when given, which is the `teacher_code_unique` shape and not the
-- `idx_availability_identity` one: two lines without a code are not the same line.
CREATE UNIQUE INDEX line_code_unique ON line (school_id, code) WHERE code IS NOT NULL;

CREATE INDEX idx_line_school ON line (school_id);

-- =======================================================================================
-- line_member -- which sections are in a line
-- =======================================================================================

CREATE TABLE line_member (
    id               TEXT    PRIMARY KEY NOT NULL,
    line_id          TEXT    NOT NULL REFERENCES line (id) ON DELETE RESTRICT,
    class_section_id TEXT    NOT NULL REFERENCES class_section (id) ON DELETE RESTRICT,
    created_at       TEXT    NOT NULL,
    updated_at       TEXT    NOT NULL,
    rev              INTEGER NOT NULL DEFAULT 1 CHECK (rev >= 1),
    -- One row per (line, section). A section named twice in one line is not a line with four
    -- options, it is two contradictory rows -- the same argument `class_teacher` makes about
    -- a person being a section's PRIMARY and its ASSISTANT at once.
    UNIQUE (line_id, class_section_id)
) STRICT;

CREATE INDEX idx_line_member_line ON line_member (line_id);
CREATE INDEX idx_line_member_section ON line_member (class_section_id);

-- A line's members belong to the line's own school. Resolved through the chain, which is how
-- every school-owned child of a section resolves one.
CREATE TRIGGER line_member_same_school_insert
BEFORE INSERT ON line_member FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'a line''s member sections must belong to the line''s school')
    WHERE NOT EXISTS (
        SELECT 1
        FROM class_section
        JOIN course  ON course.id  = class_section.course_id
        JOIN subject ON subject.id = course.subject_id
        JOIN line    ON line.id    = NEW.line_id
        WHERE class_section.id = NEW.class_section_id
          AND subject.school_id = line.school_id
    );
END;

CREATE TRIGGER line_member_same_school_update
BEFORE UPDATE ON line_member FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'a line''s member sections must belong to the line''s school')
    WHERE NOT EXISTS (
        SELECT 1
        FROM class_section
        JOIN course  ON course.id  = class_section.course_id
        JOIN subject ON subject.id = course.subject_id
        JOIN line    ON line.id    = NEW.line_id
        WHERE class_section.id = NEW.class_section_id
          AND subject.school_id = line.school_id
    );
END;

-- =======================================================================================
-- activity_link -- one stored relationship between two sections' lessons
-- =======================================================================================
--
-- Five kinds, which is the reduced scope: A-17 lists nine and `before`/`after`,
-- `min-days-between`, `same-room` and `different-room` stay in the post-MVP backlog. The
-- CHECK is the stored contract, and widening it later is an ADR 0020 rebuild -- which is why
-- the five were chosen as the set a school cannot express any other way rather than as a
-- convenient subset.
--
-- Only CONSECUTIVE is ordered. For the other four, `(A, B)` and `(B, A)` say the same thing,
-- so `Relationships::create` normalises the pair before writing and the unique index refuses
-- the duplicate -- stated in Rust rather than in SQL because a CHECK cannot look up a kind's
-- orderedness.
CREATE TABLE activity_link (
    id                      TEXT    PRIMARY KEY NOT NULL,
    school_id               TEXT    NOT NULL REFERENCES school (id) ON DELETE RESTRICT,
    kind                    TEXT    NOT NULL CHECK (kind IN ('CONSECUTIVE', 'SAME_PERIOD',
                                                             'DIFFERENT_PERIOD', 'SAME_DAY',
                                                             'DIFFERENT_DAY')),
    first_class_section_id  TEXT    NOT NULL REFERENCES class_section (id) ON DELETE RESTRICT,
    second_class_section_id TEXT    NOT NULL REFERENCES class_section (id) ON DELETE RESTRICT,
    -- Why the school entered it, for a report that has to explain a refusal to somebody who
    -- did not enter it.
    reason                  TEXT,
    created_at              TEXT    NOT NULL,
    updated_at              TEXT    NOT NULL,
    rev                     INTEGER NOT NULL DEFAULT 1 CHECK (rev >= 1),
    -- A relationship between a lesson and itself is a statement about nothing, and for
    -- DIFFERENT_PERIOD it is one no timetable can satisfy.
    CHECK (first_class_section_id <> second_class_section_id),
    UNIQUE (kind, first_class_section_id, second_class_section_id)
) STRICT;

CREATE INDEX idx_activity_link_school ON activity_link (school_id);
CREATE INDEX idx_activity_link_first ON activity_link (first_class_section_id);
CREATE INDEX idx_activity_link_second ON activity_link (second_class_section_id);

-- Both sides belong to the link's own school. One trigger per operation, checking both sides
-- in one statement: a relationship spanning two schools would be scored by neither, because
-- generation is scoped to one school (ADR 0032).
CREATE TRIGGER activity_link_same_school_insert
BEFORE INSERT ON activity_link FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'both sections of a lesson relationship must belong to its school')
    WHERE (
        SELECT COUNT(*)
        FROM class_section
        JOIN course  ON course.id  = class_section.course_id
        JOIN subject ON subject.id = course.subject_id
        WHERE class_section.id IN (NEW.first_class_section_id, NEW.second_class_section_id)
          AND subject.school_id = NEW.school_id
    ) <> 2;
END;

CREATE TRIGGER activity_link_same_school_update
BEFORE UPDATE ON activity_link FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'both sections of a lesson relationship must belong to its school')
    WHERE (
        SELECT COUNT(*)
        FROM class_section
        JOIN course  ON course.id  = class_section.course_id
        JOIN subject ON subject.id = course.subject_id
        WHERE class_section.id IN (NEW.first_class_section_id, NEW.second_class_section_id)
          AND subject.school_id = NEW.school_id
    ) <> 2;
END;

-- =======================================================================================
-- class_section_room -- the rooms a school named for one lesson
-- =======================================================================================
--
-- The presence of ANY row narrows the section's candidate rooms to exactly these; the absence
-- of every row means the school has not narrowed it, which is not the same as narrowing it to
-- nothing. That distinction is `SectionFact::permitted_rooms` being `Option<Vec<RoomIx>>`
-- rather than a possibly-empty `Vec`, and the repository refuses the last removal rather than
-- storing a section that may go nowhere.
--
-- No CHECK can state it: "zero rows means unconstrained" is a property of the set, not of a
-- row. `Rooms::remove_permitted_room` is where it is enforced, with a named remedy.
CREATE TABLE class_section_room (
    id               TEXT    PRIMARY KEY NOT NULL,
    class_section_id TEXT    NOT NULL REFERENCES class_section (id) ON DELETE RESTRICT,
    room_id          TEXT    NOT NULL REFERENCES room (id) ON DELETE RESTRICT,
    created_at       TEXT    NOT NULL,
    updated_at       TEXT    NOT NULL,
    rev              INTEGER NOT NULL DEFAULT 1 CHECK (rev >= 1),
    UNIQUE (class_section_id, room_id)
) STRICT;

CREATE INDEX idx_class_section_room_section ON class_section_room (class_section_id);
CREATE INDEX idx_class_section_room_room ON class_section_room (room_id);

-- The room must be reachable from a campus of the section's own school.
--
-- `room_campus` is the reach, and it deliberately spans schools (ADR 0014, ADR 0019): a
-- shared hall is one room with several campuses. What this refuses is naming a room no campus
-- of this school reaches, which would be a permitted list with nothing in it that the solver
-- could use -- and which the user would read as "Evara will not place my lesson" rather than
-- as "that room is not ours".
CREATE TRIGGER class_section_room_reachable_insert
BEFORE INSERT ON class_section_room FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'a permitted room must be reachable from a campus of the section''s school')
    WHERE NOT EXISTS (
        SELECT 1
        FROM room_campus
        JOIN campus        ON campus.id        = room_campus.campus_id
        JOIN class_section ON class_section.id = NEW.class_section_id
        JOIN course        ON course.id        = class_section.course_id
        JOIN subject       ON subject.id       = course.subject_id
        WHERE room_campus.room_id = NEW.room_id
          AND campus.school_id = subject.school_id
    );
END;

CREATE TRIGGER class_section_room_reachable_update
BEFORE UPDATE ON class_section_room FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'a permitted room must be reachable from a campus of the section''s school')
    WHERE NOT EXISTS (
        SELECT 1
        FROM room_campus
        JOIN campus        ON campus.id        = room_campus.campus_id
        JOIN class_section ON class_section.id = NEW.class_section_id
        JOIN course        ON course.id        = class_section.course_id
        JOIN subject       ON subject.id       = course.subject_id
        WHERE room_campus.room_id = NEW.room_id
          AND campus.school_id = subject.school_id
    );
END;

-- =======================================================================================
-- class_section_resource -- what one lesson of a section holds while it runs
-- =======================================================================================
--
-- `quantity` is per **occurrence**, not per section: a section meeting four times holds the
-- trolleys four times, once each, and never four at once. `CHECK (quantity >= 1)` because a
-- demand of zero is the absence of the row, and storing both would make "does this lesson
-- need a trolley?" a question with two answers.
CREATE TABLE class_section_resource (
    id               TEXT    PRIMARY KEY NOT NULL,
    class_section_id TEXT    NOT NULL REFERENCES class_section (id) ON DELETE RESTRICT,
    resource_id      TEXT    NOT NULL REFERENCES resource (id) ON DELETE RESTRICT,
    quantity         INTEGER NOT NULL DEFAULT 1 CHECK (quantity >= 1),
    created_at       TEXT    NOT NULL,
    updated_at       TEXT    NOT NULL,
    rev              INTEGER NOT NULL DEFAULT 1 CHECK (rev >= 1),
    UNIQUE (class_section_id, resource_id)
) STRICT;

CREATE INDEX idx_class_section_resource_section ON class_section_resource (class_section_id);
CREATE INDEX idx_class_section_resource_resource ON class_section_resource (resource_id);

-- A resource belongs to one school (`resource.school_id`, V3), so unlike a room it cannot be
-- shared -- and a lesson may only demand its own school's.
CREATE TRIGGER class_section_resource_same_school_insert
BEFORE INSERT ON class_section_resource FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'a lesson may only require a resource of its own school')
    WHERE NOT EXISTS (
        SELECT 1
        FROM resource
        JOIN class_section ON class_section.id = NEW.class_section_id
        JOIN course        ON course.id        = class_section.course_id
        JOIN subject       ON subject.id       = course.subject_id
        WHERE resource.id = NEW.resource_id
          AND resource.school_id = subject.school_id
    );
END;

CREATE TRIGGER class_section_resource_same_school_update
BEFORE UPDATE ON class_section_resource FOR EACH ROW
BEGIN
    SELECT RAISE(ABORT, 'a lesson may only require a resource of its own school')
    WHERE NOT EXISTS (
        SELECT 1
        FROM resource
        JOIN class_section ON class_section.id = NEW.class_section_id
        JOIN course        ON course.id        = class_section.course_id
        JOIN subject       ON subject.id       = course.subject_id
        WHERE resource.id = NEW.resource_id
          AND resource.school_id = subject.school_id
    );
END;

-- =======================================================================================
-- class_section.expected_attendance -- D41, answered
-- =======================================================================================
--
-- **An explicit nullable column, never derived into.** ADR 0034's whole point is that
-- `ExpectedAttendance::Unknown` carries no number, so there is no `0` to leak into a
-- comparison; a column defaulting to 0 would undo that, and a figure written here from
-- `student_group.size` would contradict the rule that a section's audience is its student
-- groups while the individual roster is never added to it.
--
-- NULL is therefore the ordinary state and is what every existing row gets, which is why this
-- is one ALTER and no data migration. The loader reads it as clause 1 of ADR 0034 Sect. 3's
-- derivation -- the explicit value wins -- and falls back to the group-size derivation that
-- has always been clause 3.
--
-- `room-capacity` is the rule that reads it, and it ships **off**, because the derivation
-- already gives an existing project a number and a mandatory capacity rule would start
-- refusing placements nobody asked to have refused.
ALTER TABLE class_section ADD COLUMN expected_attendance INTEGER
    CHECK (expected_attendance IS NULL OR expected_attendance >= 0);

-- =======================================================================================
-- Change tracking
-- =======================================================================================
--
-- All four new tables are entity tables and all four are added to
-- `change_log::TRACKED_TABLES`; `install_all` creates their triggers after migrations on
-- every open, and a schema-level test discovers entity tables from `sqlite_master` and fails
-- if one is absent from that list. So forgetting is a red test rather than a silent hole in
-- the change feed.
--
-- `class_section.expected_attendance` needs no entry: it is a column on a table already
-- tracked, and the triggers interpolate only the table name, `id` and `rev` -- the same
-- reason V16's `student_group.children_are_disjoint` and V18's three columns needed none.
