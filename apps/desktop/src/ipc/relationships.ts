/**
 * M15's structures, across the IPC boundary.
 *
 * Lines and their membership, lesson relationships, the rooms a school named for a lesson,
 * and what a lesson holds while it runs. Every command is wrapped exactly once, here, for
 * the reason `./setup.ts` gives: the command *name* is the one part of the boundary generated
 * types cannot check, so it is written in one place and `./registration.test.ts` compares both
 * sides as text.
 *
 * ## `expectedAttendance` is not here
 *
 * It is a field of `ClassSectionInput` and travels with `updateClassSection`, which is
 * `./setup.ts`'. A wrapper of its own would imply a command of its own, and that would be a
 * second writer for one column — see the Rust side's note on the field.
 *
 * ## Which calls take a revision
 *
 * Renaming or deleting a line, deleting a relationship, and changing a required quantity:
 * those are edits of a row the user is looking at. Removing a line member or a permitted room
 * takes none, because the user picked a lesson or a room from a list and never saw that row's
 * revision — ADR 0027's second documented case rather than an omission.
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  LessonRelationship,
  LessonRelationshipInput,
  Line,
  LineDependents,
  LineInput,
  LineMember,
  LineMemberInput,
  LineMemberView,
  RelationshipKindView,
  SectionResource,
  SectionResourceInput,
  SectionResourceView,
  SectionRoom,
  SectionRoomInput,
  SectionRoomView,
} from "@evara/domain";

// ------------------------------------------------------------------------------- lines

/** Creates a line: a named set of lessons that must run at the same time. */
export function createLine(input: LineInput): Promise<Line> {
  return invoke<Line>("setup_line_create", { input });
}

/** Every line of one school, by name. */
export function listLines(schoolId: string): Promise<Line[]> {
  return invoke<Line[]>("setup_line_list", { schoolId });
}

/** Renames a line, or changes its code. */
export function updateLine(
  schoolId: string,
  id: string,
  input: LineInput,
  expectedRev: number,
): Promise<Line> {
  return invoke<Line>("setup_line_update", { schoolId, id, input, expectedRev });
}

/** How many member lessons a line holds, so a confirmation can say before it asks. */
export function lineDependents(id: string): Promise<LineDependents> {
  return invoke<LineDependents>("setup_line_dependents", { id });
}

/**
 * Deletes a line and the rows that say which lessons were in it.
 *
 * The lessons themselves are untouched: a line is a statement about lessons, not an owner of
 * them.
 */
export function deleteLine(
  schoolId: string,
  id: string,
  expectedRev: number,
): Promise<void> {
  return invoke<void>("setup_line_delete", { schoolId, id, expectedRev });
}

/** Which lessons are in one line, with the names a listing needs. */
export function listLineMembers(lineId: string): Promise<LineMemberView[]> {
  return invoke<LineMemberView[]>("setup_line_members", { lineId });
}

/** Adds a lesson to a line. */
export function addLineMember(
  schoolId: string,
  input: LineMemberInput,
): Promise<LineMember> {
  return invoke<LineMember>("setup_line_member_add", { schoolId, input });
}

/** Removes a lesson from a line. */
export function removeLineMember(
  schoolId: string,
  lineId: string,
  classSectionId: string,
): Promise<void> {
  return invoke<void>("setup_line_member_remove", { schoolId, lineId, classSectionId });
}

// ----------------------------------------------------------------------- relationships

/** The five relationship kinds this build implements, as the registry describes them. */
export function relationshipKinds(): Promise<RelationshipKindView[]> {
  return invoke<RelationshipKindView[]>("setup_relationship_kinds");
}

/** Creates a relationship between two lessons. */
export function createRelationship(
  input: LessonRelationshipInput,
): Promise<LessonRelationship> {
  return invoke<LessonRelationship>("setup_relationship_create", { input });
}

/** Every relationship of one school, by kind then by the lessons it names. */
export function listRelationships(schoolId: string): Promise<LessonRelationship[]> {
  return invoke<LessonRelationship[]>("setup_relationship_list", { schoolId });
}

/** Deletes a relationship. */
export function deleteRelationship(
  schoolId: string,
  id: string,
  expectedRev: number,
): Promise<void> {
  return invoke<void>("setup_relationship_delete", { schoolId, id, expectedRev });
}

// --------------------------------------------------------------------- permitted rooms

/**
 * The rooms one lesson may be placed in, where its school has named any.
 *
 * **An empty array means every suitable room**, not none. A screen that rendered the first as
 * the second would be telling a school its lesson has nowhere to go.
 */
export function listPermittedRooms(classSectionId: string): Promise<SectionRoomView[]> {
  return invoke<SectionRoomView[]>("setup_permitted_room_list", { classSectionId });
}

/** Names a room this lesson may use. */
export function addPermittedRoom(
  schoolId: string,
  input: SectionRoomInput,
): Promise<SectionRoom> {
  return invoke<SectionRoom>("setup_permitted_room_add", { schoolId, input });
}

/** Removes one room from the list. Refused when it is the last, with the remedy named. */
export function removePermittedRoom(
  schoolId: string,
  classSectionId: string,
  roomId: string,
): Promise<void> {
  return invoke<void>("setup_permitted_room_remove", { schoolId, classSectionId, roomId });
}

/** Lifts the restriction, so every suitable room is offered again. */
export function clearPermittedRooms(
  schoolId: string,
  classSectionId: string,
): Promise<void> {
  return invoke<void>("setup_permitted_room_clear", { schoolId, classSectionId });
}

// ---------------------------------------------------------------------- resource demand

/** What one lesson of this section holds while it runs. */
export function listSectionResources(
  classSectionId: string,
): Promise<SectionResourceView[]> {
  return invoke<SectionResourceView[]>("setup_section_resource_list", { classSectionId });
}

/**
 * Says that one lesson of this section needs some of a resource.
 *
 * The quantity is **per lesson**, never per section.
 */
export function requireResource(
  schoolId: string,
  input: SectionResourceInput,
): Promise<SectionResource> {
  return invoke<SectionResource>("setup_section_resource_add", { schoolId, input });
}

/** Changes how many of a resource one lesson holds. */
export function updateRequiredQuantity(
  schoolId: string,
  id: string,
  quantity: number,
  expectedRev: number,
): Promise<SectionResource> {
  return invoke<SectionResource>("setup_section_resource_update", {
    schoolId,
    id,
    quantity,
    expectedRev,
  });
}

/** Removes a resource requirement. */
export function removeRequiredResource(
  schoolId: string,
  classSectionId: string,
  resourceId: string,
): Promise<void> {
  return invoke<void>("setup_section_resource_remove", {
    schoolId,
    classSectionId,
    resourceId,
  });
}
