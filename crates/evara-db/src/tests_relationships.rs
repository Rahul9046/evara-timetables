//! M15: lines, lesson relationships, permitted rooms, resource demand and attendance.
//!
//! # What these tests are for
//!
//! `V19` adds four tables and one column, and each of them carries a rule a `CHECK` cannot
//! state. Six things therefore have to be proved rather than argued:
//!
//! 1. **The school is carried two different ways, and both refuse.** A `line` and an
//!    `activity_link` hold a `school_id` directly, because neither has a parent in the lesson
//!    chain to resolve one through; everything else resolves its school through
//!    `class_section → course → subject`. A row from another school is refused at every depth.
//! 2. **Zero permitted rooms and one permitted room are different statements.** A list of one
//!    narrows the section to one room; a list of none means *every suitable room*. So removing
//!    the last room is refused and naming the remedy, and lifting the restriction is a
//!    different call that says so.
//! 3. **An unordered relationship is one row, not two.** `(A, B)` and `(B, A)` say the same
//!    thing for four of the five kinds, so the pair is normalised before the insert and the
//!    unique index refuses the duplicate — rather than a read-then-write, which would be the
//!    check-then-act `CLAUDE.md` forbids.
//! 4. **An explicit attendance wins and `NULL` falls through.** D41's column is read as clause
//!    1 of ADR 0034 §3's derivation, and a cleared one returns the section to the derivation it
//!    had before. A stated zero is a statement and is never reinterpreted.
//! 5. **The compiled problem pairs occurrences positionally.** Three members meeting twice is
//!    two groups of three, and the surplus at a ragged end is in no group.
//! 6. **Nothing an existing project held moved.** `V19` is additive with no backfill.
//!
//! # The schema is tested as well as the repository
//!
//! Every cross-school and reachability rule here is a trigger pair *and* a repository check,
//! for `V12`'s reason: the repository can name the offending field and the remedy, and the
//! trigger is what makes the invariant true for a future repository, the CLI, an import or a
//! hand-repair. Both halves are asserted — the repository through its typed error, the trigger
//! by writing the row underneath it.

use evara_core::scheduling::{ExpectedAttendance, RelationshipKind};
use uuid::Uuid;

use crate::DbError;
use crate::fixtures::seed::{Project, School};
use crate::repo::Expected;
use crate::repo::lessons::ClassSectionInput;
use crate::repo::relationships::{
    LessonRelationshipInput, LineInput, LineMemberInput, SectionResourceInput, SectionRoomInput,
};
use crate::repo::structure::ResourceInput;

/// The SQL under test, read from the migration itself so the two cannot drift apart.
const V19_SQL: &str = include_str!("../migrations/V19__relationships_resources_and_rooms.sql");

/// A school with three sections, two rooms and a resource: the smallest shape M15 needs.
fn school_with_lessons(project: &mut Project) -> (School, Vec<Uuid>, Uuid) {
    let mut school = School::new(project, "Northgate Secondary", &["Main"], 5);
    school
        .with_term(project)
        .bells(
            project,
            "Standard Day",
            None,
            &[
                ("Period 1", "09:00", "10:00", true),
                ("Period 2", "10:00", "11:00", true),
            ],
        )
        .materialise(project);
    let general = school.room_type(project, "General Teaching");
    school.room(project, "Room 1", 0, Some(general), 30, &[]);
    school.room(project, "Room 2", 0, Some(general), 30, &[]);

    let subject = school.subject(project, "Options");
    let mut sections = Vec::new();
    for name in ["Chemistry 11", "Economics 11", "Art 11"] {
        let section = school.section(project, subject, name, None, None, Some(2), false);
        let teacher = school.teacher(project, name);
        let group = school.group(project, &format!("{name} set"), Some(20), None);
        school.teach(project, section, teacher);
        school.attend(project, section, group);
        sections.push(section);
    }

    let resource = project
        .db()
        .structure()
        .create_resource(&ResourceInput {
            school_id: school.id,
            campus_id: None,
            name: String::from("Laptop trolley"),
            code: String::from("TROLLEY-1"),
            quantity: 3,
        })
        .expect("create a resource")
        .id;

    (school, sections, resource)
}

// =======================================================================================
// 1. The school is carried two ways, and both refuse
// =======================================================================================

#[test]
fn a_line_holds_its_school_directly_and_refuses_another_schools_section() {
    let mut project = Project::new();
    let (school, sections, _) = school_with_lessons(&mut project);

    // A second school, with a section of its own.
    let mut other = School::new(&mut project, "Southmoor College", &["South"], 5);
    other.with_term(&mut project);
    let other_subject = other.subject(&mut project, "Mathematics");
    let other_section = other.section(
        &mut project,
        other_subject,
        "Mathematics 9",
        None,
        None,
        Some(1),
        false,
    );

    let line = project
        .db()
        .relationships()
        .create_line(&LineInput {
            school_id: school.id,
            name: String::from("Year 11 Line A"),
            code: None,
        })
        .expect("create a line");

    // The repository refuses, and names the kind it refused.
    let error = project
        .db()
        .relationships()
        .add_line_member(
            school.id,
            &LineMemberInput {
                line_id: line.id,
                class_section_id: other_section,
            },
        )
        .expect_err("another school's section is not a member of this school's line");
    assert!(
        matches!(error, DbError::WrongSchool { entity } if entity == "classSection"),
        "{error:?}"
    );

    // And the trigger refuses underneath it, which is what makes the invariant true for a
    // future repository, the CLI or a hand-repair.
    let underneath = project.db().write(|tx| {
        tx.execute(
            "INSERT INTO line_member (id, line_id, class_section_id, created_at, updated_at, rev)
             VALUES (?1, ?2, ?3, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z', 1)",
            rusqlite::params![
                Uuid::now_v7().to_string(),
                line.id.to_string(),
                other_section.to_string()
            ],
        )?;
        Ok(())
    });
    assert!(
        underneath.is_err(),
        "the trigger must refuse what the repository refused"
    );

    // The school's own section is accepted.
    project
        .db()
        .relationships()
        .add_line_member(
            school.id,
            &LineMemberInput {
                line_id: line.id,
                class_section_id: sections[0],
            },
        )
        .expect("a section of the line's own school is a member");
}

#[test]
fn deleting_a_line_takes_its_membership_and_not_its_sections() {
    let mut project = Project::new();
    let (school, sections, _) = school_with_lessons(&mut project);

    let line = project
        .db()
        .relationships()
        .create_line(&LineInput {
            school_id: school.id,
            name: String::from("Year 11 Line A"),
            code: Some(String::from("L11A")),
        })
        .expect("create a line");
    for section in &sections {
        project
            .db()
            .relationships()
            .add_line_member(
                school.id,
                &LineMemberInput {
                    line_id: line.id,
                    class_section_id: *section,
                },
            )
            .expect("add a member");
    }

    // The confirmation can say how many, before the button is pressed.
    let dependents = project
        .db()
        .relationships()
        .line_dependents(line.id)
        .expect("count dependents");
    assert_eq!(dependents.members, 3);

    project
        .db()
        .relationships()
        .delete_line(school.id, line.id, Expected::Rev(line.rev))
        .expect("a line is deleted outright: it is a statement, and this removes it");

    assert!(
        project
            .db()
            .relationships()
            .line(line.id)
            .expect("read")
            .is_none()
    );
    // The membership went with it -- cleared by the repository inside the transaction, so each
    // removal produced its own change-log row rather than vanishing under a CASCADE.
    let orphans: i64 = project
        .db()
        .read(|conn| Ok(conn.query_row("SELECT COUNT(*) FROM line_member", [], |row| row.get(0))?))
        .expect("count");
    assert_eq!(orphans, 0);
    // And the sections are untouched: a line is a statement about lessons, not an owner of them.
    for section in &sections {
        assert!(
            project
                .db()
                .lessons()
                .class_section(*section)
                .expect("read")
                .is_some()
        );
    }
}

// =======================================================================================
// 2. Zero rooms and one room are different statements
// =======================================================================================

#[test]
fn the_last_permitted_room_cannot_be_removed_and_the_refusal_names_the_remedy() {
    let mut project = Project::new();
    let (school, sections, _) = school_with_lessons(&mut project);
    let rooms = school.rooms.clone();

    for room in &rooms {
        project
            .db()
            .relationships()
            .add_permitted_room(
                school.id,
                &SectionRoomInput {
                    class_section_id: sections[0],
                    room_id: *room,
                },
            )
            .expect("name a room");
    }

    project
        .db()
        .relationships()
        .remove_permitted_room(school.id, sections[0], rooms[0])
        .expect("one of two may go");

    let error = project
        .db()
        .relationships()
        .remove_permitted_room(school.id, sections[0], rooms[1])
        .expect_err("the last one may not");
    let DbError::Invalid { message } = error else {
        panic!("expected a named refusal, got {error:?}");
    };
    assert!(
        message.contains("any suitable room"),
        "the refusal has to name the remedy: {message}"
    );

    // Which is a different call, and it says what it does.
    project
        .db()
        .relationships()
        .clear_permitted_rooms(school.id, sections[0])
        .expect("lifting the restriction is explicit");
    assert_eq!(
        project
            .db()
            .relationships()
            .permitted_rooms(sections[0])
            .expect("read")
            .len(),
        0,
        "no rows is the absence of a narrowing, not a narrowing to nothing"
    );
}

#[test]
fn a_room_no_campus_of_the_school_reaches_is_refused_by_the_trigger_and_the_repository() {
    let mut project = Project::new();
    let (school, sections, _) = school_with_lessons(&mut project);

    // A second school's room, reachable from none of this school's campuses.
    let mut other = School::new(&mut project, "Southmoor College", &["South"], 5);
    let other_type = other.room_type(&mut project, "General Teaching");
    other.room(&mut project, "South 1", 0, Some(other_type), 30, &[]);
    let unreachable = other.rooms[0];

    let error = project
        .db()
        .relationships()
        .add_permitted_room(
            school.id,
            &SectionRoomInput {
                class_section_id: sections[0],
                room_id: unreachable,
            },
        )
        .expect_err("a room this school cannot reach is not a room its lesson may use");
    let DbError::Invalid { message } = error else {
        panic!("expected the trigger's sentence, got {error:?}");
    };
    assert!(
        message.to_lowercase().contains("reachable"),
        "the trigger's own wording has to reach the user: {message}"
    );
}

// =======================================================================================
// 3. An unordered relationship is one row
// =======================================================================================

#[test]
fn an_unordered_relationship_is_normalised_so_the_mirror_collides() {
    let mut project = Project::new();
    let (school, sections, _) = school_with_lessons(&mut project);

    let made = project
        .db()
        .relationships()
        .create_relationship(&LessonRelationshipInput {
            school_id: school.id,
            kind: String::from("SAME_PERIOD"),
            first_class_section_id: sections[0],
            second_class_section_id: sections[1],
            reason: None,
        })
        .expect("relate two lessons");

    // The mirror says the same thing, so it is the same row rather than a second one.
    let mirrored = project
        .db()
        .relationships()
        .create_relationship(&LessonRelationshipInput {
            school_id: school.id,
            kind: String::from("SAME_PERIOD"),
            first_class_section_id: sections[1],
            second_class_section_id: sections[0],
            reason: None,
        })
        .expect_err("the mirror of an unordered relationship is the same relationship");
    assert!(
        matches!(mirrored, DbError::DuplicateValue { .. }),
        "{mirrored:?}"
    );

    // `CONSECUTIVE` is the one ordered kind, so both directions are real and distinct
    // statements: A then B is not B then A.
    for (first, second) in [(sections[0], sections[1]), (sections[1], sections[0])] {
        project
            .db()
            .relationships()
            .create_relationship(&LessonRelationshipInput {
                school_id: school.id,
                kind: String::from("CONSECUTIVE"),
                first_class_section_id: first,
                second_class_section_id: second,
                reason: None,
            })
            .expect("both directions of an ordered relationship are real");
    }

    assert_eq!(
        project
            .db()
            .relationships()
            .relationships(school.id)
            .expect("list")
            .len(),
        3,
        "one same-period and two consecutive"
    );
    assert!(
        project
            .db()
            .relationships()
            .relationship(made.id)
            .expect("read")
            .is_some()
    );
}

#[test]
fn a_relationship_to_itself_and_an_unimplemented_kind_are_both_refused_by_name() {
    let mut project = Project::new();
    let (school, sections, _) = school_with_lessons(&mut project);

    let same = project
        .db()
        .relationships()
        .create_relationship(&LessonRelationshipInput {
            school_id: school.id,
            kind: String::from("SAME_DAY"),
            first_class_section_id: sections[0],
            second_class_section_id: sections[0],
            reason: None,
        })
        .expect_err("a lesson cannot be related to itself");
    let DbError::Invalid { message } = same else {
        panic!("expected a named refusal, got {same:?}");
    };
    assert!(message.contains("itself"), "{message}");

    // A kind a newer Evara might write. Refused on the way in rather than stored and dropped
    // on the way out, which is the half of the contract a *writer* owns.
    let unknown = project
        .db()
        .relationships()
        .create_relationship(&LessonRelationshipInput {
            school_id: school.id,
            kind: String::from("MIN_DAYS_BETWEEN"),
            first_class_section_id: sections[0],
            second_class_section_id: sections[1],
            reason: None,
        })
        .expect_err("min-days-between is post-MVP");
    let DbError::Invalid { message } = unknown else {
        panic!("expected a named refusal, got {unknown:?}");
    };
    for named in RelationshipKind::all() {
        assert!(
            message.contains(named.key()),
            "the refusal must say what it does implement: {message}"
        );
    }
}

// =======================================================================================
// 4. Resource demand
// =======================================================================================

#[test]
fn a_resource_of_another_school_is_refused_and_a_quantity_below_one_is_not_a_demand() {
    let mut project = Project::new();
    let (school, sections, resource) = school_with_lessons(&mut project);

    let too_few = project
        .db()
        .relationships()
        .require_resource(
            school.id,
            &SectionResourceInput {
                class_section_id: sections[0],
                resource_id: resource,
                quantity: 0,
            },
        )
        .expect_err("a demand of none is the absence of the row");
    assert!(matches!(too_few, DbError::Invalid { .. }), "{too_few:?}");

    let made = project
        .db()
        .relationships()
        .require_resource(
            school.id,
            &SectionResourceInput {
                class_section_id: sections[0],
                resource_id: resource,
                quantity: 2,
            },
        )
        .expect("two of three is an ordinary demand");
    assert_eq!(made.quantity, 2);

    // A second school's resource, refused by the trigger pair.
    let mut other = School::new(&mut project, "Southmoor College", &["South"], 5);
    other.with_term(&mut project);
    let theirs = project
        .db()
        .structure()
        .create_resource(&ResourceInput {
            school_id: other.id,
            campus_id: None,
            name: String::from("Their trolley"),
            code: String::from("TROLLEY-S"),
            quantity: 1,
        })
        .expect("create a resource")
        .id;
    let wrong_school = project
        .db()
        .relationships()
        .require_resource(
            school.id,
            &SectionResourceInput {
                class_section_id: sections[0],
                resource_id: theirs,
                quantity: 1,
            },
        )
        .expect_err("a lesson may only require its own school's resources");
    assert!(
        matches!(wrong_school, DbError::Invalid { .. }),
        "{wrong_school:?}"
    );

    // The quantity is editable at the revision the caller holds, and a stale one conflicts.
    project
        .db()
        .relationships()
        .update_required_quantity(school.id, made.id, 3, Expected::Rev(made.rev))
        .expect("raise the demand");
    let stale = project
        .db()
        .relationships()
        .update_required_quantity(school.id, made.id, 1, Expected::Rev(made.rev))
        .expect_err("the revision is the predicate");
    assert!(matches!(stale, DbError::Conflict { .. }), "{stale:?}");

    project
        .db()
        .relationships()
        .remove_required_resource(school.id, sections[0], resource)
        .expect("zero resources is the ordinary state of almost every lesson");
    assert_eq!(
        project
            .db()
            .relationships()
            .section_resources(sections[0])
            .expect("read")
            .len(),
        0
    );
}

// =======================================================================================
// 5. Expected attendance: the explicit value wins and clearing it falls through
// =======================================================================================

#[test]
fn an_explicit_attendance_wins_and_clearing_it_returns_to_the_derivation() {
    let mut project = Project::new();
    let (school, sections, _) = school_with_lessons(&mut project);
    let selection = school.selection();

    // The derivation first: one sized group, pairwise disjoint vacuously, so `Known(20)`.
    project.reopen();
    let derived = project.load(&selection).expect("compile");
    assert_eq!(
        compiled(&derived.problem, sections[0]).expected_attendance,
        ExpectedAttendance::Known { people: 20 },
        "ADR 0034 §3 clause 3, which is what an unstated figure falls through to"
    );

    let current = project
        .db()
        .lessons()
        .class_section(sections[0])
        .expect("read")
        .expect("it is there");
    project
        .db()
        .lessons()
        .update_class_section(
            school.id,
            sections[0],
            Expected::Rev(current.rev),
            &ClassSectionInput {
                expected_attendance: Some(26),
                ..input_of(&current)
            },
        )
        .expect("state a figure");

    project.reopen();
    let stated = project.load(&selection).expect("compile");
    assert_eq!(
        compiled(&stated.problem, sections[0]).expected_attendance,
        ExpectedAttendance::Known { people: 26 },
        "clause 1: the explicit value wins over the derivation"
    );

    // A stated zero is a statement, and is never reinterpreted as "not entered".
    let current = project
        .db()
        .lessons()
        .class_section(sections[0])
        .expect("read")
        .expect("it is there");
    project
        .db()
        .lessons()
        .update_class_section(
            school.id,
            sections[0],
            Expected::Rev(current.rev),
            &ClassSectionInput {
                expected_attendance: Some(0),
                ..input_of(&current)
            },
        )
        .expect("zero is a figure");
    project.reopen();
    let zero = project.load(&selection).expect("compile");
    assert_eq!(
        compiled(&zero.problem, sections[0]).expected_attendance,
        ExpectedAttendance::Known { people: 0 },
        "a stored number is used as written -- ADR 0034 §5"
    );

    // And clearing it returns the section to the derivation rather than to zero.
    let current = project
        .db()
        .lessons()
        .class_section(sections[0])
        .expect("read")
        .expect("it is there");
    project
        .db()
        .lessons()
        .update_class_section(
            school.id,
            sections[0],
            Expected::Rev(current.rev),
            &ClassSectionInput {
                expected_attendance: None,
                ..input_of(&current)
            },
        )
        .expect("clear it");
    project.reopen();
    let cleared = project.load(&selection).expect("compile");
    assert_eq!(
        compiled(&cleared.problem, sections[0]).expected_attendance,
        ExpectedAttendance::Known { people: 20 },
        "cleared is not zero: it is the derivation again"
    );
}

/// One compiled section, by stored identity.
///
/// **Never `problem.sections[0]`.** The loader interns in `SECTION_ORDER` -- subject, then
/// course, then section name -- so a fixture that created Chemistry first finds Art at index 0
/// as soon as the three share a subject. Addressing by identity is what makes these assertions
/// about the section they name rather than about the fixture's creation order.
fn compiled(
    problem: &evara_core::scheduling::Problem,
    id: Uuid,
) -> &evara_core::scheduling::SectionFact {
    problem
        .sections
        .iter()
        .find(|section| section.id == id)
        .expect("the section is in the compiled problem")
}

/// The input that reproduces a stored section, so a test can change one field.
fn input_of(section: &crate::ClassSection) -> ClassSectionInput {
    ClassSectionInput {
        course_id: section.course_id,
        name: section.name.clone(),
        code: section.code.clone(),
        campus_id: section.campus_id,
        expected_attendance: section.expected_attendance,
    }
}

// =======================================================================================
// 6. The compiled problem
// =======================================================================================

#[test]
fn a_line_compiles_into_positional_groups_and_the_ragged_end_is_unconstrained() {
    let mut project = Project::new();
    let (mut school, sections, resource) = school_with_lessons(&mut project);
    let selection = school.selection();

    // Two occurrences each for the first two, three for the third: a ragged line.
    school_occurrences(&mut project, &mut school, sections[0], 2);
    school_occurrences(&mut project, &mut school, sections[1], 2);
    school_occurrences(&mut project, &mut school, sections[2], 3);

    let line = project
        .db()
        .relationships()
        .create_line(&LineInput {
            school_id: school.id,
            name: String::from("Year 11 Line A"),
            code: None,
        })
        .expect("create a line");
    for section in &sections {
        project
            .db()
            .relationships()
            .add_line_member(
                school.id,
                &LineMemberInput {
                    line_id: line.id,
                    class_section_id: *section,
                },
            )
            .expect("add a member");
    }
    project
        .db()
        .relationships()
        .create_relationship(&LessonRelationshipInput {
            school_id: school.id,
            kind: String::from("DIFFERENT_DAY"),
            first_class_section_id: sections[0],
            second_class_section_id: sections[1],
            reason: None,
        })
        .expect("relate two lessons");
    project
        .db()
        .relationships()
        .require_resource(
            school.id,
            &SectionResourceInput {
                class_section_id: sections[0],
                resource_id: resource,
                quantity: 2,
            },
        )
        .expect("require a resource");
    project
        .db()
        .relationships()
        .add_permitted_room(
            school.id,
            &SectionRoomInput {
                class_section_id: sections[0],
                room_id: school.rooms[1],
            },
        )
        .expect("name a room");

    project.reopen();
    let assembly = project.load(&selection).expect("compile");
    let problem = &assembly.problem;
    assert!(problem.integrity().is_empty(), "{:?}", problem.integrity());

    // Three members meeting two, two and three times: **two** groups of three, and the third
    // occurrence of the long member is in no group at all.
    let held = &problem.lines[0];
    assert_eq!(held.members.len(), 3);
    assert_eq!(held.groups.len(), 2, "{:?}", held.groups);
    for group in &held.groups {
        assert_eq!(group.len(), 3, "one occurrence from each member");
    }
    assert!(held.is_binding());

    // The relationship pairs to the shorter side, which here is the same length.
    assert_eq!(problem.relationships.len(), 1);
    assert_eq!(problem.relationships[0].pairs.len(), 2);
    assert_eq!(
        problem.relationships[0].kind,
        RelationshipKind::DifferentDay
    );

    facilities_are_compiled(problem, &sections);
}

/// The resource demand and the named room list, as the loader compiled them.
///
/// Split out of the test above so neither is over this workspace's line budget. The seam is
/// the one the fixture already draws: that one is about **pairing** and this one about the
/// two facility narrowings, and they fail for different reasons.
fn facilities_are_compiled(problem: &evara_core::scheduling::Problem, sections: &[Uuid]) {
    // The resource is interned whether or not anything demands it, and the demand is per
    // occurrence.
    assert_eq!(problem.resources.len(), 1);
    assert_eq!(problem.resources[0].quantity, 3);
    assert_eq!(compiled(problem, sections[0]).resources.len(), 1);
    assert_eq!(compiled(problem, sections[0]).resources[0].quantity, 2);

    // The named room narrows the candidate list, and the one implementation says so.
    let narrowed = compiled(problem, sections[0]);
    let permitted = narrowed
        .permitted_rooms
        .as_ref()
        .expect("the school named a room");
    assert_eq!(permitted.len(), 1);
    assert_eq!(
        narrowed.room_candidates, *permitted,
        "a named list narrows the candidates to exactly itself"
    );
    let untouched = compiled(problem, sections[1]);
    assert!(untouched.permitted_rooms.is_none());
    assert_eq!(
        untouched.room_candidates.len(),
        2,
        "a section nobody narrowed keeps every suitable room"
    );
    assert!(narrowed.requires_a_room());
    assert!(!untouched.requires_a_room());
}

/// Adds `count` single-period occurrences to one section.
fn school_occurrences(project: &mut Project, school: &mut School, section: Uuid, count: i64) {
    school.occurrences(project, section, 1, count);
}

// =======================================================================================
// The migration itself
// =======================================================================================

#[test]
fn every_new_table_is_in_the_change_feed() {
    // `CLAUDE.md`: a migration that adds an entity table must call `change_log::install` for
    // it, or that table is silently absent from the change feed. The schema-level discovery
    // test is the general guard; this one names the four, so a reader can see which.
    let mut project = Project::new();
    let triggers: Vec<String> = project
        .db()
        .read(|conn| {
            let mut stmt = conn
                .prepare("SELECT name FROM sqlite_master WHERE type = 'trigger' ORDER BY name")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .expect("list triggers");

    for table in [
        "line",
        "line_member",
        "activity_link",
        "class_section_room",
        "class_section_resource",
    ] {
        for operation in ["insert", "update", "delete"] {
            let expected = format!("trg_{table}_changelog_{operation}");
            assert!(
                triggers.contains(&expected),
                "{expected} is missing, so {table} is absent from the change feed"
            );
        }
        assert!(
            crate::change_log::TRACKED_TABLES.contains(&table),
            "{table} is not in TRACKED_TABLES"
        );
    }
}

#[test]
fn the_migration_is_additive_and_says_what_it_leaves_out() {
    // Read from the migration text, because what is being asserted is a property of the file:
    // it rebuilds nothing, which is what lets an existing project open with one `ALTER`.
    assert!(
        !V19_SQL.contains("CREATE TABLE class_section_rebuild"),
        "V19 must not rebuild a table"
    );
    assert!(
        V19_SQL.contains("ALTER TABLE class_section ADD COLUMN expected_attendance"),
        "D41's column is one ALTER"
    );
    for deferred in ["activity.school_id", "campus_travel"] {
        assert!(
            V19_SQL.contains(deferred),
            "the migration has to say what it deliberately leaves out: {deferred}"
        );
    }
    assert!(
        V19_SQL.contains("ON DELETE RESTRICT") && !V19_SQL.contains("ON DELETE CASCADE"),
        "every ownership edge is RESTRICT and nothing cascades"
    );
}
