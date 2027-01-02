/**
 * Instants, as a person reads them.
 *
 * ## Why this is not in `dates.ts`
 *
 * `dates.ts` opens by saying that everything in it is a **date** and not an instant, and
 * that no function in it ever converts between a `Date` and a date string — because
 * `academic_year.starts_on` is "the first day of term", not "midnight somewhere", and every
 * usual way of mixing the two silently moves the day by one.
 *
 * A `created_at`, a `generated_at` or a `started_at` is the other thing: an **instant**,
 * stored as ISO-8601 UTC with millisecond precision (`CLAUDE.md` §3), and the right thing to
 * do with one is exactly what `dates.ts` forbids — resolve it into the reader's own time zone
 * and write it the way their locale writes it. Putting that in `dates.ts` would undermine the
 * rule that file exists to state, so it lives here instead.
 *
 * ## What a school sees
 *
 * The MVP acceptance walkthrough found `2027-01-01T09:14:22.418Z` printed beside a saved
 * timetable and again on the cover sheet of an exported workbook. That is a correct value and
 * an unreadable one: a head of timetabling comparing two versions has to parse a `T`, a `Z`
 * and three decimal places to find out which was made first, and the `Z` means the time they
 * are reading is not the time on the clock they were looking at.
 *
 * So the display form resolves into the host's own zone and locale, and says nothing it does
 * not know:
 *
 * - an unparseable or absent value comes back as the literal text it was given, never as
 *   "Invalid Date" and never as a silently substituted now;
 * - the zone is the host's, which on a local-first desktop application is the school's;
 * - the precise instant is still available to anyone who needs it, as the `title` attribute
 *   the callers attach, so nothing is *lost* by formatting — only moved off the first line.
 */

/**
 * Parses a stored instant, or `null` when the text is not one.
 *
 * Deliberately strict about the shape before handing anything to `Date`: `new Date` accepts a
 * great deal that is not an ISO-8601 instant and interprets some of it by local rules, which
 * is how a timestamp ends up a day out.
 */
function parseInstant(value: string | null | undefined): Date | null {
  const text = (value ?? "").trim();
  if (text === "") return null;
  // `YYYY-MM-DDTHH:MM:SS` with optional fractional seconds and an optional zone. A bare
  // value with no zone is read as UTC, which is what this application stores.
  if (!/^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(:\d{2})?(\.\d+)?(Z|[+-]\d{2}:?\d{2})?$/.test(text)) {
    return null;
  }
  const normalised = /Z|[+-]\d{2}:?\d{2}$/.test(text)
    ? text.replace(" ", "T")
    : `${text.replace(" ", "T")}Z`;
  const when = new Date(normalised);
  return Number.isNaN(when.getTime()) ? null : when;
}

/**
 * A stored instant as the reader's own clock shows it: `1 January 2027 at 09:14`.
 *
 * Returns the input unchanged when it is not an instant, so a value this function does not
 * understand is still visible rather than replaced by an error word.
 */
export function formatInstant(value: string | null | undefined): string {
  const when = parseInstant(value);
  if (when === null) return (value ?? "").trim();
  const date = new Intl.DateTimeFormat(undefined, {
    day: "numeric",
    month: "long",
    year: "numeric",
  }).format(when);
  const time = new Intl.DateTimeFormat(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  }).format(when);
  return `${date} at ${time}`;
}

/**
 * The same instant, short enough for a table cell: `1 Jan 2027, 09:14`.
 */
export function formatInstantShort(value: string | null | undefined): string {
  const when = parseInstant(value);
  if (when === null) return (value ?? "").trim();
  return new Intl.DateTimeFormat(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(when);
}

/**
 * The exact stored value, for a `title` attribute.
 *
 * Formatting moves precision off the first line; this is what keeps it one hover away. An
 * unparseable value has nothing extra to say, so it returns `undefined` and the caller
 * attaches no tooltip at all rather than one repeating what is already on screen.
 */
export function exactInstant(value: string | null | undefined): string | undefined {
  const text = (value ?? "").trim();
  return parseInstant(text) === null ? undefined : text;
}

/**
 * How long something took, from two stored instants: `6 ms`, `1.4 s`, `2 min 5 s`.
 *
 * Returns `null` when either end is unreadable or the pair runs backwards — a negative
 * duration is a clock that moved, and reporting it as a number would invite somebody to
 * believe it.
 */
export function formatElapsed(
  from: string | null | undefined,
  to: string | null | undefined,
): string | null {
  const start = parseInstant(from);
  const end = parseInstant(to);
  if (start === null || end === null) return null;
  const ms = end.getTime() - start.getTime();
  if (ms < 0) return null;
  if (ms < 1000) return `${ms} ms`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(1)} s`;
  const minutes = Math.floor(ms / 60_000);
  const seconds = Math.round((ms % 60_000) / 1000);
  return `${minutes} min ${seconds} s`;
}
