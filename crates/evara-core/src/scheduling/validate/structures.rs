//! Pre-solve findings about M15's structures: lines, relationships, resources and rooms.
//!
//! # Why these are the validator's and not the loader's
//!
//! [ADR 0037](../../../../docs/adr/0037-stored-row-diagnostics-belong-to-the-loader.md) draws
//! the line at whether a *compiled problem still holds the fact*. Every finding in this module
//! is derived from facts a [`Problem`] carries: a line's members and their resolved bell
//! schedules, an occurrence's duration, a section's teachers and audience masks, a resource's
//! quantity, a section's candidate rooms. Nothing here reads a row.
//!
//! The one M15 finding that **is** the loader's is `relationship-kind-not-implemented`: the
//! row is dropped during compilation, so by the time a problem exists there is nothing left to
//! report from — exactly the shape the ADR describes for an orphan availability rule.
//!
//! # A refusal is a property of the problem, every time
//!
//! The division in this module is the same one `UnplacedCause::is_impossible` draws on the
//! solver side, and `CLAUDE.md`'s rule is why: *"never report that a demand cannot be
//! scheduled"* unless the impossibility is a property of the **inputs**.
//!
//! | Refused | Warned |
//! | --- | --- |
//! | a line spanning two bell schedules — the rule compares start slots, which the two never share | a ragged pairing, where the surplus is simply unconstrained |
//! | a line of unequal durations — simultaneous starts, different ends | an attendance above every candidate room, because `room-capacity` ships **off** |
//! | a line whose members share a teacher or an audience, which `teacher-clash` and `student-clash` make unsatisfiable | |
//! | one occurrence demanding more of a resource than exists | |
//! | a permitted-room list that admits nothing | |
//!
//! A line two lessons of which merely *compete* for one room is neither: that is a scheduling
//! difficulty, and saying otherwise would be the overclaim `evara_core::lessons` exists to
//! refuse.

use super::super::diagnostics::{
    Diagnostic, DiagnosticCode, DiagnosticReport, EntityKind, EntityRef,
};
use super::super::index::{ActivityIx, SectionIx};
use super::super::problem::{Problem, SectionFact};
use super::Pass;

/// Every finding about a line, a relationship, a resource demand or a permitted-room list.
pub(super) fn findings(pass: &Pass<'_>, report: &mut DiagnosticReport) {
    lines(pass, report);
    relationships(pass, report);
    resources(pass, report);
    rooms(pass, report);
}

/// What a line is named as, for a finding.
fn line_ref(line: &super::super::relationships::LineFact) -> EntityRef {
    EntityRef::new(EntityKind::Line, line.id, line.name.clone())
}

/// What a section is named as.
fn section_ref(section: &SectionFact) -> EntityRef {
    EntityRef::new(EntityKind::ClassSection, section.id, section.name.clone())
}

/// The five line findings, in the order a reader should meet them.
fn lines(pass: &Pass<'_>, report: &mut DiagnosticReport) {
    let problem = pass.problem;
    for line in &problem.lines {
        let members: Vec<(SectionIx, &SectionFact)> = line
            .members
            .iter()
            .filter_map(|at| problem.sections.get(at.get()).map(|fact| (*at, fact)))
            .collect();

        if !line.is_binding() {
            report.push(
                Diagnostic::new(
                    DiagnosticCode::LineBindsNothing,
                    line_ref(line),
                    format!(
                        "{} has {} member(s) with lessons, so nothing is held together by it.",
                        line.name,
                        members.len()
                    ),
                )
                .with_remedy(String::from(
                    "Add the other options to the line, and give each of them its lessons.",
                )),
            );
            continue;
        }

        schedules_of(pass, line, &members, report);
        durations_of(problem, line, &members, report);
        counts_of(problem, line, &members, report);
        coexistence_of(line, &members, report);
    }
}

/// A line whose members do not all draw from one bell schedule.
fn schedules_of(
    pass: &Pass<'_>,
    line: &super::super::relationships::LineFact,
    members: &[(SectionIx, &SectionFact)],
    report: &mut DiagnosticReport,
) {
    // **Computed, never read from the section**, for the reason `Pass::resolved` records: a
    // wrong declaration must not be able to produce a wrong finding.
    let mut seen: Vec<super::super::index::BellScheduleIx> = members
        .iter()
        .filter_map(|(at, _)| pass.schedule_of(*at))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    if seen.len() < 2 {
        return;
    }
    let named = seen
        .iter()
        .filter_map(|at| pass.problem.context.bell_schedules.get(at.get()))
        .map(|fact| fact.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    report.push(
        Diagnostic::new(
            DiagnosticCode::LineSpansBellSchedules,
            line_ref(line),
            format!(
                "{} has members under {} bell schedules ({named}). Lessons run together only \
             when they start in the same period, and two schedules hold no period in common.",
                line.name,
                seen.len()
            ),
        )
        .with_related_all(members.iter().map(|(_, fact)| section_ref(fact)).collect())
        .with_remedy(String::from(
            "Give every member of the line the same campus, or split it into one line per \
             bell schedule.",
        )),
    );
}

/// A line whose paired lessons do not all last the same number of periods.
fn durations_of(
    problem: &Problem,
    line: &super::super::relationships::LineFact,
    members: &[(SectionIx, &SectionFact)],
    report: &mut DiagnosticReport,
) {
    for group in &line.groups {
        let mut lengths: Vec<usize> = group
            .iter()
            .filter_map(|at| problem.activities.get(at.get()))
            .map(|fact| fact.duration.as_usize())
            .collect();
        lengths.sort_unstable();
        lengths.dedup();
        if lengths.len() < 2 {
            continue;
        }
        report.push(
            Diagnostic::new(
                DiagnosticCode::LineMembersDifferInDuration,
                line_ref(line),
                format!(
                    "{} pairs lessons of {} different lengths. They would start together and \
                 finish at different times, so a student taking the shorter one is free while \
                 a student taking the longer one is not.",
                    line.name,
                    lengths.len()
                ),
            )
            .with_related_all(members.iter().map(|(_, fact)| section_ref(fact)).collect())
            .with_remedy(String::from(
                "Make every member's lessons the same length, or split the line.",
            )),
        );
        // One finding per line, not per group: the remedy is the same for all of them.
        return;
    }
}

/// A line whose members do not all have the same number of lessons.
fn counts_of(
    problem: &Problem,
    line: &super::super::relationships::LineFact,
    members: &[(SectionIx, &SectionFact)],
    report: &mut DiagnosticReport,
) {
    let counts: Vec<usize> = members
        .iter()
        .map(|(at, _)| occurrences_of(problem, *at).len())
        .collect();
    let (Some(fewest), Some(most)) = (counts.iter().min(), counts.iter().max()) else {
        return;
    };
    if fewest == most {
        return;
    }
    report.push(
        Diagnostic::new(
            DiagnosticCode::LineMembersDifferInCount,
            line_ref(line),
            format!(
                "{} has members with between {fewest} and {most} lessons. The first lesson of \
             each member runs with the first of the others and so on, so the {} extra \
             lesson(s) at the long end are not held to the line.",
                line.name,
                most - fewest
            ),
        )
        .with_related_all(members.iter().map(|(_, fact)| section_ref(fact)).collect())
        .with_remedy(String::from(
            "Give every member the same number of lessons, if they are all meant to run \
             together.",
        )),
    );
}

/// A line whose members share a teacher or an audience.
fn coexistence_of(
    line: &super::super::relationships::LineFact,
    members: &[(SectionIx, &SectionFact)],
    report: &mut DiagnosticReport,
) {
    for (at, (_, mine)) in members.iter().enumerate() {
        for (_, theirs) in &members[at + 1..] {
            let teacher = mine
                .teachers
                .iter()
                .find(|teacher| theirs.teachers.contains(teacher));
            let audience = mine.clash_mask.intersects(&theirs.audience_mask)
                || theirs.clash_mask.intersects(&mine.audience_mask);
            if teacher.is_none() && !audience {
                continue;
            }
            let what = if teacher.is_some() {
                "a teacher"
            } else {
                "students"
            };
            report.push(
                Diagnostic::new(
                    DiagnosticCode::LineMembersCannotCoexist,
                    line_ref(line),
                    format!(
                        "{} and {} are both in {} and share {what}. They must run at the same \
                     time and cannot.",
                        mine.name, theirs.name, line.name
                    ),
                )
                .with_related_all(vec![section_ref(mine), section_ref(theirs)])
                .with_remedy(String::from(
                    "Give the two options different teachers and different student groups, or \
                     put one of them in another line.",
                )),
            );
            // One finding per pair is enough; a line of five all sharing one teacher produces
            // ten, which is the honest count of what has to be fixed.
        }
    }
}

/// A relationship whose two sides do not have the same number of lessons.
fn relationships(pass: &Pass<'_>, report: &mut DiagnosticReport) {
    let problem = pass.problem;
    for link in &problem.relationships {
        let (Some(first), Some(second)) = (
            problem.sections.get(link.first.get()),
            problem.sections.get(link.second.get()),
        ) else {
            continue;
        };
        let (here, there) = (
            occurrences_of(problem, link.first).len(),
            occurrences_of(problem, link.second).len(),
        );
        if here == there {
            continue;
        }
        report.push(
            Diagnostic::new(
                DiagnosticCode::RelatedSectionsDifferInCount,
                EntityRef::new(EntityKind::LessonLink, link.id, link.kind.display_name()),
                format!(
                    "{} has {here} lesson(s) and {} has {there}, and they are related as \"{}\". \
                 Lessons are paired in order, so the {} unpaired lesson(s) are not held to the \
                 relationship.",
                    first.name,
                    second.name,
                    link.kind.display_name(),
                    here.abs_diff(there)
                ),
            )
            .with_related_all(vec![section_ref(first), section_ref(second)])
            .with_remedy(String::from(
                "Give both lessons the same number of occurrences, if every one of them is \
                 meant to be related.",
            )),
        );
    }
}

/// A lesson demanding more of a resource than the school holds.
fn resources(pass: &Pass<'_>, report: &mut DiagnosticReport) {
    let problem = pass.problem;
    for (_, section) in pass.sections() {
        for demand in &section.resources {
            let Some(fact) = problem.resources.get(demand.resource.get()) else {
                continue;
            };
            if demand.quantity <= fact.quantity {
                continue;
            }
            report.push(
                Diagnostic::new(
                    DiagnosticCode::ResourceDemandExceedsQuantity,
                    section_ref(section),
                    format!(
                        "{} needs {} of {} and the school holds {}.",
                        section.name, demand.quantity, fact.name, fact.quantity
                    ),
                )
                .with_related_all(vec![EntityRef::new(
                    EntityKind::Resource,
                    fact.id,
                    fact.name.clone(),
                )])
                .with_remedy(format!(
                    "Lower the amount {} needs, or record how many of {} the school really \
                     has.",
                    section.name, fact.name
                )),
            );
        }
    }
}

/// The two room findings: a list that admits nothing, and a class too big for every room.
fn rooms(pass: &Pass<'_>, report: &mut DiagnosticReport) {
    let problem = pass.problem;
    for (_, section) in pass.sections() {
        let Some(permitted) = section.permitted_rooms.as_ref() else {
            // Without an explicit list, an empty candidate set is `no-room-of-required-type`'s
            // finding and not this one. Two rules reporting one cause would make a single
            // misconfiguration look like two.
            continue;
        };
        if section.room_candidates.is_empty() {
            report.push(
                Diagnostic::new(
                    DiagnosticCode::PermittedRoomsAdmitNothing,
                    section_ref(section),
                    format!(
                        "{} may only use {} named room(s), and none of them is bookable, \
                     reachable from its campus and of the kind it needs.",
                        section.name,
                        permitted.len()
                    ),
                )
                .with_related_all(
                    permitted
                        .iter()
                        .filter_map(|at| problem.rooms.get(at.get()))
                        .map(|fact| EntityRef::new(EntityKind::Room, fact.id, fact.name.clone()))
                        .collect(),
                )
                .with_remedy(String::from(
                    "Add a room the lesson can actually use, or remove its room list so every \
                     suitable room is offered.",
                )),
            );
        }
    }

    for (_, section) in pass.sections() {
        let Some(people) = section.expected_attendance.people() else {
            // Unknown attendance is never zero and is never compared.
            // `expected-attendance-unknown` is the finding that says capacity checking is not
            // running for this lesson.
            continue;
        };
        if section.room_candidates.is_empty() {
            continue;
        }
        let largest = section
            .room_candidates
            .iter()
            .filter_map(|at| problem.rooms.get(at.get()))
            .map(|fact| fact.capacity)
            .max()
            .unwrap_or(0);
        if people <= largest {
            continue;
        }
        report.push(
            Diagnostic::new(
                DiagnosticCode::AttendanceExceedsEveryCandidateRoom,
                section_ref(section),
                format!(
                    "{} is expected to hold {people} and the largest room it may use seats \
                 {largest}.",
                    section.name
                ),
            )
            .with_remedy(String::from(
                "Record the right attendance or capacity, or make a bigger room available to \
                 the lesson. Room sizes are only enforced when the room capacity rule is \
                 switched on.",
            )),
        );
    }
}

/// One section's occurrences, in index order.
///
/// Recomputed per call rather than cached on [`Pass`]: these checks run once per solve over
/// the handful of sections a line or a relationship names, and a fifth cached table on `Pass`
/// would be paid by every validation including those with no structures at all.
fn occurrences_of(problem: &Problem, section: SectionIx) -> Vec<ActivityIx> {
    problem
        .activities
        .iter()
        .enumerate()
        .filter(|(_, fact)| fact.section == section)
        .map(|(at, _)| ActivityIx::new(u32::try_from(at).unwrap_or(u32::MAX)))
        .collect()
}
