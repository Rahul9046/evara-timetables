//! School Setup commands for M15's structures.
//!
//! Lines and their membership, lesson relationships, the rooms a school named for a lesson,
//! and what a lesson holds while it runs. Same shape as [`super::lessons`] and for the same
//! reason: lock the workspace, call one repository method, convert the error. No validation,
//! no defaulting, no ordering and no uniqueness checking happens here — all of it is in
//! `evara-db`, where the CLI and the tests reach it too.
//!
//! # `expected_attendance` is **not** here
//!
//! It is a column on `class_section` and its one writer is `setup_class_section_update`, which
//! is [`super::lessons`]'. A command of its own would be a second entry point for one column
//! and one of the two would eventually forget the revision precondition — see
//! `ClassSectionInput::expected_attendance`.
//!
//! # Every mutation names the school it acts for
//!
//! A `line` and an `activity_link` carry a `school_id` of their own; the three section-owned
//! tables resolve one through `class_section → course → subject`. Either way `schoolId` is an
//! explicit parameter rather than something lifted off the input, which is what lets the
//! backend refuse a stale screen rather than trusting the interface to have scoped itself.
//!
//! # Which mutations take a revision, and which deliberately do not
//!
//! `expectedRev` is on the three mutations of a row the user is looking at: renaming a line,
//! deleting a line, deleting a relationship and changing a required quantity. The removals of
//! a *membership* row take none, and that is ADR 0027's second documented case rather than an
//! omission: the user picked a section or a room from a list and never saw that row's
//! revision, so a revision is not the contract. `clear_permitted_rooms` likewise — it is a
//! statement about a set, not an edit of a row.

// Tauri's command macro dictates these signatures: `State` is a guard type taken by value,
// and every other parameter is deserialised from the IPC payload rather than borrowed. See
// `project.rs` for the same note.
#![allow(clippy::needless_pass_by_value)]

use evara_db::{
    Expected, LessonRelationship, LessonRelationshipInput, Line, LineDependents, LineInput,
    LineMemberInput, LineMemberView, SectionResource, SectionResourceInput, SectionResourceView,
    SectionRoom, SectionRoomInput, SectionRoomView,
};
use tauri::State;
use uuid::Uuid;

use super::error::SetupResult;
use super::project::AppState;
use super::workspace;

// ------------------------------------------------------------------------------- lines

/// Creates a line: a named set of lessons that must run at the same time.
#[tauri::command]
pub fn setup_line_create(state: State<'_, AppState>, input: LineInput) -> SetupResult<Line> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.create_line(&input)?)
}

/// Every line of one school, by name.
#[tauri::command]
pub fn setup_line_list(state: State<'_, AppState>, school_id: Uuid) -> SetupResult<Vec<Line>> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.lines(school_id)?)
}

/// Renames a line, or changes its code.
#[tauri::command]
pub fn setup_line_update(
    state: State<'_, AppState>,
    school_id: Uuid,
    id: Uuid,
    input: LineInput,
    expected_rev: i64,
) -> SetupResult<Line> {
    let mut ws = workspace(&state)?;
    let expected = Expected::Rev(expected_rev);
    Ok(ws
        .relationships()?
        .update_line(school_id, id, &input, expected)?)
}

/// How many member lessons a line holds, so a confirmation can say before it asks.
#[tauri::command]
pub fn setup_line_dependents(state: State<'_, AppState>, id: Uuid) -> SetupResult<LineDependents> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.line_dependents(id)?)
}

/// Deletes a line and the membership rows that say which lessons were in it.
///
/// **Not refused by its own members**, unlike a course: a line with three options is exactly
/// the line somebody means to delete, and removing it removes the statement rather than the
/// lessons. The lessons themselves are untouched.
#[tauri::command]
pub fn setup_line_delete(
    state: State<'_, AppState>,
    school_id: Uuid,
    id: Uuid,
    expected_rev: i64,
) -> SetupResult<()> {
    let mut ws = workspace(&state)?;
    let expected = Expected::Rev(expected_rev);
    Ok(ws.relationships()?.delete_line(school_id, id, expected)?)
}

/// Which lessons are in one line, with the names a listing needs.
#[tauri::command]
pub fn setup_line_members(
    state: State<'_, AppState>,
    line_id: Uuid,
) -> SetupResult<Vec<LineMemberView>> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.line_members(line_id)?)
}

/// Adds a lesson to a line.
#[tauri::command]
pub fn setup_line_member_add(
    state: State<'_, AppState>,
    school_id: Uuid,
    input: LineMemberInput,
) -> SetupResult<evara_db::LineMember> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.add_line_member(school_id, &input)?)
}

/// Removes a lesson from a line.
///
/// No `expectedRev`: the user picked a lesson from the line's own list and never saw the
/// membership row's revision, so a revision is not this mutation's contract.
#[tauri::command]
pub fn setup_line_member_remove(
    state: State<'_, AppState>,
    school_id: Uuid,
    line_id: Uuid,
    class_section_id: Uuid,
) -> SetupResult<()> {
    let mut ws = workspace(&state)?;
    Ok(ws
        .relationships()?
        .remove_line_member(school_id, line_id, class_section_id)?)
}

// ----------------------------------------------------------------------- relationships

/// Creates a relationship between two lessons.
///
/// The five kinds are `CONSECUTIVE`, `SAME_PERIOD`, `DIFFERENT_PERIOD`, `SAME_DAY` and
/// `DIFFERENT_DAY`. Anything else is refused by name rather than stored and ignored.
#[tauri::command]
pub fn setup_relationship_create(
    state: State<'_, AppState>,
    input: LessonRelationshipInput,
) -> SetupResult<LessonRelationship> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.create_relationship(&input)?)
}

/// Every relationship of one school, by kind then by the lessons it names.
#[tauri::command]
pub fn setup_relationship_list(
    state: State<'_, AppState>,
    school_id: Uuid,
) -> SetupResult<Vec<LessonRelationship>> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.relationships(school_id)?)
}

/// Deletes a relationship.
#[tauri::command]
pub fn setup_relationship_delete(
    state: State<'_, AppState>,
    school_id: Uuid,
    id: Uuid,
    expected_rev: i64,
) -> SetupResult<()> {
    let mut ws = workspace(&state)?;
    let expected = Expected::Rev(expected_rev);
    Ok(ws
        .relationships()?
        .delete_relationship(school_id, id, expected)?)
}

// --------------------------------------------------------------------- permitted rooms

/// The rooms one lesson may be placed in, where its school has named any.
///
/// **An empty list means every suitable room**, not none. The two are different statements
/// and the screen must not render the first as the second.
#[tauri::command]
pub fn setup_permitted_room_list(
    state: State<'_, AppState>,
    class_section_id: Uuid,
) -> SetupResult<Vec<SectionRoomView>> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.permitted_rooms(class_section_id)?)
}

/// Names a room this lesson may use.
#[tauri::command]
pub fn setup_permitted_room_add(
    state: State<'_, AppState>,
    school_id: Uuid,
    input: SectionRoomInput,
) -> SetupResult<SectionRoom> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.add_permitted_room(school_id, &input)?)
}

/// Removes one room from the list, unless it is the last.
///
/// The refusal names `setup_permitted_room_clear` as the remedy, because removing the last
/// room would change the statement from *"only these"* to *"nowhere"* rather than shrink it.
#[tauri::command]
pub fn setup_permitted_room_remove(
    state: State<'_, AppState>,
    school_id: Uuid,
    class_section_id: Uuid,
    room_id: Uuid,
) -> SetupResult<()> {
    let mut ws = workspace(&state)?;
    Ok(ws
        .relationships()?
        .remove_permitted_room(school_id, class_section_id, room_id)?)
}

/// Lifts the restriction, so every suitable room is offered again.
#[tauri::command]
pub fn setup_permitted_room_clear(
    state: State<'_, AppState>,
    school_id: Uuid,
    class_section_id: Uuid,
) -> SetupResult<()> {
    let mut ws = workspace(&state)?;
    Ok(ws
        .relationships()?
        .clear_permitted_rooms(school_id, class_section_id)?)
}

// ---------------------------------------------------------------------- resource demand

/// What one lesson of this section holds while it runs.
#[tauri::command]
pub fn setup_section_resource_list(
    state: State<'_, AppState>,
    class_section_id: Uuid,
) -> SetupResult<Vec<SectionResourceView>> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.section_resources(class_section_id)?)
}

/// Says that one lesson of this section needs some of a resource.
///
/// The quantity is **per lesson**, never per section: a class meeting four times holds the
/// trolleys four times, once each.
#[tauri::command]
pub fn setup_section_resource_add(
    state: State<'_, AppState>,
    school_id: Uuid,
    input: SectionResourceInput,
) -> SetupResult<SectionResource> {
    let mut ws = workspace(&state)?;
    Ok(ws.relationships()?.require_resource(school_id, &input)?)
}

/// Changes how many of a resource one lesson holds.
#[tauri::command]
pub fn setup_section_resource_update(
    state: State<'_, AppState>,
    school_id: Uuid,
    id: Uuid,
    quantity: i64,
    expected_rev: i64,
) -> SetupResult<SectionResource> {
    let mut ws = workspace(&state)?;
    let expected = Expected::Rev(expected_rev);
    Ok(ws
        .relationships()?
        .update_required_quantity(school_id, id, quantity, expected)?)
}

/// Removes a resource requirement.
#[tauri::command]
pub fn setup_section_resource_remove(
    state: State<'_, AppState>,
    school_id: Uuid,
    class_section_id: Uuid,
    resource_id: Uuid,
) -> SetupResult<()> {
    let mut ws = workspace(&state)?;
    Ok(ws
        .relationships()?
        .remove_required_resource(school_id, class_section_id, resource_id)?)
}

/// The five relationship kinds this build implements, with what to call each on screen.
///
/// **Read from `evara_core`, never restated in TypeScript.** The same rule M13 established
/// for `ConstraintTypeView`: one authority per fact about a rule, and a screen that invented
/// its own wording would drift from the finding the engine produces.
#[tauri::command]
pub fn setup_relationship_kinds() -> Vec<RelationshipKindView> {
    evara_core::scheduling::RelationshipKind::all()
        .iter()
        .map(|kind| RelationshipKindView {
            key: kind.key().to_owned(),
            name: kind.display_name().to_owned(),
            description: kind.description().to_owned(),
            ordered: kind.is_ordered(),
        })
        .collect()
}

/// One relationship kind, as the configuration screen renders it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RelationshipKindView {
    /// The stored key, which is what `LessonRelationshipInput::kind` takes.
    pub key: String,
    /// What to call it on screen.
    pub name: String,
    /// One sentence on what it asks for.
    pub description: String,
    /// Whether the two sides mean different things, so the form must say which is first.
    pub ordered: bool,
}
