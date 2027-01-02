/**
 * Two panels on a class section: the rooms it may use, and what it holds while it runs.
 *
 * ## Why they are here and not on a screen of their own
 *
 * Both are statements about **one lesson**, and the screen a user is on when they want to
 * make one is the section's own detail. A separate screen would mean choosing the section
 * twice.
 *
 * ## "Only these rooms" and "any suitable room" are different statements
 *
 * The distinction this file is built around, and the one a screen is most likely to lose.
 * An **empty** list is *every suitable room* — bookable, reachable from the section's campus,
 * of the kind its course needs. A list of one is *only that room*. They are not the same
 * statement at size zero, so:
 *
 * - the empty state says *"every suitable room"* rather than *"no rooms"*;
 * - removing the last room is refused by the backend, with the remedy named, and this panel
 *   offers that remedy as its own button rather than making a user discover it;
 * - the heading changes with the state, so a reader can see which statement is in force
 *   without counting rows.
 *
 * ## Capacity is shown and not enforced here
 *
 * A room smaller than the lesson's expected attendance is marked, because a timetabler
 * choosing rooms wants to know. It is **not** refused: `room-capacity` is optional and ships
 * off, so a school that has not switched it on will get a timetable in that room and is
 * entitled to be told rather than stopped. The Constraints area is where it is switched on.
 */
import { useCallback, useMemo, useState } from "react";

import type {
  Campus,
  ClassSection,
  Resource,
  RoomWithCampuses,
  School,
  SectionResourceView,
  SectionRoomView,
} from "@evara/domain";
import {
  addPermittedRoom,
  clearPermittedRooms,
  listPermittedRooms,
  listSectionResources,
  removePermittedRoom,
  removeRequiredResource,
  requireResource,
} from "../../ipc/relationships";
import {
  describeSetupError,
  isConflict,
  listCampuses,
  listResources,
  listRooms,
} from "../../ipc/setup";
import { Banner, ConfirmDialog, EmptyState, Loading } from "../ui/Shell";
import { useList } from "./useList";

/** Runs one mutation, keeping a conflict distinguishable from everything else. */
function useMutation(refresh: () => void) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [stale, setStale] = useState<string | null>(null);

  const run = useCallback(
    (work: () => Promise<unknown>, after?: () => void) => {
      setBusy(true);
      setError(null);
      void work()
        .then(() => {
          setStale(null);
          after?.();
          refresh();
        })
        .catch((cause: unknown) => {
          if (isConflict(cause)) setStale(describeSetupError(cause));
          else setError(describeSetupError(cause));
        })
        .finally(() => setBusy(false));
    },
    [refresh],
  );

  const banners = (
    <>
      {error !== null && <Banner tone="error">{error}</Banner>}
      {stale !== null && (
        <Banner tone="warning">
          <span>{stale}</span>{" "}
          <button
            type="button"
            className="linkish"
            onClick={() => {
              setStale(null);
              refresh();
            }}
          >
            Reload
          </button>
        </Banner>
      )}
    </>
  );

  return { busy, run, banners };
}

/**
 * Every room reachable from any campus of one school, deduplicated.
 *
 * Rooms are listed per campus because a shared room serves several, so the union is taken
 * here rather than asking the backend for a per-school list that would have to decide what
 * "this school's rooms" means for a shared hall. One physical room appears **once**: its
 * identity is unaffected by sharing (ADR 0014), and offering it twice would invite a school
 * to think it had two.
 */
function useSchoolRooms(schoolId: string) {
  const loadCampuses = useCallback(() => listCampuses(schoolId), [schoolId]);
  const campuses = useList<Campus>(loadCampuses);

  const [rooms, setRooms] = useState<readonly RoomWithCampuses[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const ids = useMemo(
    () => (campuses.items ?? []).map((campus) => campus.id).join(","),
    [campuses.items],
  );

  const reload = useCallback(() => {
    if (campuses.items === null) return;
    const wanted = campuses.items.map((campus) => campus.id);
    Promise.all(wanted.map((id) => listRooms(id)))
      .then((batches) => {
        const seen = new Map<string, RoomWithCampuses>();
        for (const batch of batches) {
          for (const entry of batch) seen.set(entry.room.id, entry);
        }
        setRooms([...seen.values()].sort((a, b) => a.room.name.localeCompare(b.room.name)));
        setError(null);
      })
      .catch((cause: unknown) => setError(describeSetupError(cause)));
    // `ids` is the dependency that matters: the identifiers, not the array object, which is
    // new on every list read.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ids, campuses.items]);

  useMemo(() => reload(), [reload]);

  return { rooms, error, loading: campuses.items === null };
}

// ===================================================================== permitted rooms

/** The rooms one lesson may be placed in, or every suitable room. */
export function SectionRooms(props: {
  school: School;
  section: ClassSection;
  openSection?: (id: string) => void;
  onChanged?: () => void;
}) {
  const { school, section, openSection, onChanged } = props;
  const sectionId = section.id;

  const loadNamed = useCallback(() => listPermittedRooms(sectionId), [sectionId]);
  const named = useList<SectionRoomView>(loadNamed);
  const available = useSchoolRooms(school.id);

  const refresh = useCallback(() => {
    named.reload();
    onChanged?.();
  }, [named, onChanged]);

  const { busy, run, banners } = useMutation(refresh);
  const [picked, setPicked] = useState("");
  const [pendingLift, setPendingLift] = useState(false);

  const addable = useMemo(() => {
    const present = new Set((named.items ?? []).map((entry) => entry.permitted.roomId));
    return (available.rooms ?? []).filter((entry) => !present.has(entry.room.id));
  }, [named.items, available.rooms]);

  const restricted = (named.items ?? []).length > 0;
  // Captured once: the backend refuses the **last** removal and names the remedy, and the
  // button says so before it is pressed rather than after.
  const onlyOne = (named.items ?? []).length === 1;
  const attendance = section.expectedAttendance;

  return (
    <div className="crudPanel">
      <div className="panelHead">
        <h3>{restricted ? "Only these rooms" : "Rooms"}</h3>
      </div>

      <p className="muted">
        {restricted ? (
          <>
            This lesson may <strong>only</strong> be placed in the rooms below. Evara will
            not put it anywhere else, and will leave it unplaced rather than choose a room
            this school did not name.
          </>
        ) : (
          <>
            This lesson may be placed in <strong>any suitable room</strong> — bookable,
            reachable from its campus, and of the kind its course asks for. Name one or more
            rooms below to narrow it to those.
          </>
        )}
      </p>

      {banners}
      {named.error !== null && <Banner tone="error">{named.error}</Banner>}
      {available.error !== null && (
        <Banner tone="warning">This school&rsquo;s rooms could not be loaded: {available.error}</Banner>
      )}

      {named.items === null ? (
        <Loading what="the rooms named for this lesson" />
      ) : named.items.length === 0 ? (
        <EmptyState title="Any suitable room">
          <p>
            Nothing is narrowed. That is the right answer for most lessons: Evara already
            keeps a lesson out of a room that is not bookable, not reachable from its campus,
            or the wrong kind.
          </p>
        </EmptyState>
      ) : (
        <>
          <div className="tableScroll">
            <table className="dataTable">
              <caption className="srOnly">Rooms this lesson may be placed in</caption>
              <thead>
                <tr>
                  <th scope="col">Room</th>
                  <th scope="col" className="num">
                    Seats
                  </th>
                  <th scope="col">
                    <span className="srOnly">Actions</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {named.items.map((entry) => (
                  <tr key={entry.permitted.id}>
                    <td>{entry.roomName}</td>
                    <td className="num">
                      {entry.roomCapacity}
                      {attendance !== null && attendance > entry.roomCapacity && (
                        <>
                          {" "}
                          <span className="absent" title="Smaller than this lesson's expected attendance">
                            too small
                          </span>
                        </>
                      )}
                    </td>
                    <td className="rowActions">
                      <button
                        type="button"
                        className="linkish danger"
                        disabled={busy || onlyOne}
                        title={
                          onlyOne
                            ? "This is the only room named. Use “Use any suitable room” to lift the restriction instead."
                            : undefined
                        }
                        onClick={() =>
                          run(() =>
                            removePermittedRoom(school.id, sectionId, entry.permitted.roomId),
                          )
                        }
                      >
                        Remove
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {attendance !== null && (
            <p className="panelNote" role="note">
              This lesson is expected to hold <strong>{attendance}</strong>. A room marked
              &ldquo;too small&rdquo; is still offered: room sizes are only enforced when the{" "}
              <strong>A room big enough for the class</strong> rule is switched on, under
              Constraints.
            </p>
          )}
        </>
      )}

      <div className="actions">
        <label className="field">
          <span className="fieldLabel">Name a room this lesson may use</span>
          <select
            value={picked}
            onChange={(event) => setPicked(event.target.value)}
            disabled={busy || addable.length === 0}
            aria-label="Room to name"
          >
            <option value="">
              {available.loading
                ? "Loading rooms…"
                : addable.length === 0
                  ? "Every room of this school is already named"
                  : "Choose a room…"}
            </option>
            {addable.map((entry) => (
              <option key={entry.room.id} value={entry.room.id}>
                {entry.room.name} ({entry.room.capacity} seats)
                {entry.room.isBookable ? "" : " — not bookable"}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          disabled={busy || picked.length === 0}
          onClick={() =>
            run(
              () =>
                addPermittedRoom(school.id, {
                  classSectionId: sectionId,
                  roomId: picked,
                }),
              () => setPicked(""),
            )
          }
        >
          Name it
        </button>
        {restricted && (
          <button type="button" className="linkish" disabled={busy} onClick={() => setPendingLift(true)}>
            Use any suitable room
          </button>
        )}
      </div>

      {(available.rooms ?? []).length === 0 && !available.loading && (
        <EmptyState title="This school has no rooms yet">
          <p className="muted">
            Add them under <strong>Rooms and room types</strong>.
            {openSection !== undefined && (
              <>
                {" "}
                <button type="button" className="linkish" onClick={() => openSection("rooms")}>
                  Open Rooms and room types
                </button>
              </>
            )}
          </p>
        </EmptyState>
      )}

      <ConfirmDialog
        open={pendingLift}
        title="Let this lesson use any suitable room?"
        confirmLabel="Use any suitable room"
        busy={busy}
        onConfirm={() =>
          run(() => clearPermittedRooms(school.id, sectionId), () => setPendingLift(false))
        }
        onCancel={() => setPendingLift(false)}
      >
        <p>
          The {named.items?.length ?? 0} named room(s) will be forgotten, and this lesson will
          be offered every room that is bookable, reachable from its campus and of the kind its
          course asks for.
        </p>
        <p className="muted">
          Nothing else changes: the rooms themselves, and any timetable already generated, are
          untouched.
        </p>
      </ConfirmDialog>
    </div>
  );
}

// ===================================================================== resource demand

/** What one lesson of this section holds while it runs. */
export function SectionResources(props: {
  school: School;
  section: ClassSection;
  openSection?: (id: string) => void;
  onChanged?: () => void;
}) {
  const { school, section, openSection, onChanged } = props;
  const sectionId = section.id;

  const loadRequired = useCallback(() => listSectionResources(sectionId), [sectionId]);
  const required = useList<SectionResourceView>(loadRequired);

  const loadResources = useCallback(() => listResources(school.id), [school.id]);
  const resources = useList<Resource>(loadResources);

  const refresh = useCallback(() => {
    required.reload();
    onChanged?.();
  }, [required, onChanged]);

  const { busy, run, banners } = useMutation(refresh);
  const [picked, setPicked] = useState("");
  const [quantity, setQuantity] = useState("1");

  const addable = useMemo(() => {
    const present = new Set((required.items ?? []).map((entry) => entry.demand.resourceId));
    return (resources.items ?? []).filter((resource) => !present.has(resource.id));
  }, [required.items, resources.items]);

  const wanted = Number(quantity);
  const wantedIsValid = Number.isInteger(wanted) && wanted >= 1;

  return (
    <div className="crudPanel">
      <div className="panelHead">
        <h3>Shared resources</h3>
      </div>

      <p className="muted">
        What <strong>one lesson</strong> of this section holds while it runs. Per lesson and
        never per section: a class that meets four times holds the trolleys four times, once
        each. Evara will not let more of a resource be in use at one moment than the school
        owns.
      </p>

      {banners}
      {required.error !== null && <Banner tone="error">{required.error}</Banner>}
      {resources.error !== null && (
        <Banner tone="warning">
          This school&rsquo;s resources could not be loaded: {resources.error}
        </Banner>
      )}

      {required.items === null ? (
        <Loading what="the resources this lesson needs" />
      ) : required.items.length === 0 ? (
        <EmptyState title="This lesson needs no shared resource">
          <p>
            Which is the ordinary answer. Add one only where a lesson genuinely competes for
            something the school has a limited number of — a laptop trolley, a set of
            microscopes, a minibus.
          </p>
        </EmptyState>
      ) : (
        <div className="tableScroll">
          <table className="dataTable">
            <caption className="srOnly">Resources one lesson of this section holds</caption>
            <thead>
              <tr>
                <th scope="col">Resource</th>
                <th scope="col" className="num">
                  Needed per lesson
                </th>
                <th scope="col" className="num">
                  The school holds
                </th>
                <th scope="col">
                  <span className="srOnly">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {required.items.map((entry) => (
                <tr key={entry.demand.id}>
                  <td>{entry.resourceName}</td>
                  <td className="num">
                    {entry.demand.quantity}
                    {entry.demand.quantity > entry.resourceQuantity && (
                      <>
                        {" "}
                        <span className="absent" title="More than the school holds, so this lesson can never be placed">
                          more than exists
                        </span>
                      </>
                    )}
                  </td>
                  <td className="num">{entry.resourceQuantity}</td>
                  <td className="rowActions">
                    <button
                      type="button"
                      className="linkish danger"
                      disabled={busy}
                      onClick={() =>
                        run(() =>
                          removeRequiredResource(school.id, sectionId, entry.demand.resourceId),
                        )
                      }
                    >
                      Remove
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {(resources.items ?? []).length === 0 ? (
        <EmptyState title="This school has no resources yet">
          <p className="muted">
            Add them under <strong>Resources</strong>, with how many of each the school owns.
            {openSection !== undefined && (
              <>
                {" "}
                <button
                  type="button"
                  className="linkish"
                  onClick={() => openSection("resources")}
                >
                  Open Resources
                </button>
              </>
            )}
          </p>
        </EmptyState>
      ) : (
        <div className="actions">
          <label className="field">
            <span className="fieldLabel">Resource</span>
            <select
              value={picked}
              onChange={(event) => setPicked(event.target.value)}
              disabled={busy || addable.length === 0}
              aria-label="Resource this lesson needs"
            >
              <option value="">
                {addable.length === 0
                  ? "Every resource of this school is already required"
                  : "Choose a resource…"}
              </option>
              {addable.map((resource) => (
                <option key={resource.id} value={resource.id}>
                  {resource.name} ({resource.quantity} held)
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span className="fieldLabel">Needed per lesson</span>
            <input
              type="text"
              inputMode="numeric"
              value={quantity}
              onChange={(event) => setQuantity(event.target.value)}
              disabled={busy}
              aria-label="How many are needed per lesson"
              size={4}
            />
          </label>
          <button
            type="button"
            disabled={busy || picked.length === 0 || !wantedIsValid}
            title={wantedIsValid ? undefined : "A lesson needs at least one. To say it needs none, do not add it."}
            onClick={() =>
              run(
                () =>
                  requireResource(school.id, {
                    classSectionId: sectionId,
                    resourceId: picked,
                    quantity: wanted,
                  }),
                () => {
                  setPicked("");
                  setQuantity("1");
                },
              )
            }
          >
            Require it
          </button>
        </div>
      )}
    </div>
  );
}
