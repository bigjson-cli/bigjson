// What a session remembers of the page: from the places of a tab to the message
// `session.save`, and back. No DOM, no requests.
import type { Anchor, FileTab, Place, TabPlace } from './files.ts';
import { SESSION_PLACES_MAX } from './limits.ts';
import type { SessionPlace, SessionStage, SessionView, SessionWanted, Stage } from './protocol/index.ts';

/**
 * The most that the places of a view take in a message. It stays well below what the server
 * takes (`hello.limits.message`): the message says more than the places.
 */
export const SESSION_VIEW_MAX_BYTES = 32 * 1024 * 1024;

/**
 * Search and filter of the files in view stand in `wanted`, and no file has its own. The filter
 * stands once more in the file on the screen, for an older bigjson, which knows only that.
 */
const isWhole = ({ path }: Place) => path.length === 0;

/** Whether a place is another one than that of a container nobody has looked at. */
const isMoved = (place: Place, isActive: boolean) => {
  const { anchor, query, fraction } = place;
  const isNarrow = isWhole(place) ? isActive && Boolean(place.filter?.text) : place.filter !== null;
  return anchor !== null || isNarrow || query !== null || fraction !== 0 || hasStages(place);
};

/** Also when their filters were not told yet. */
const hasStages = (place: Place) => place.stages.length > 0 || (place as TabPlace).outline !== null;

const savedAnchor = (anchor: Anchor | null) => anchor && { id: anchor.id, line: anchor.line, px: anchor.px };

/** A stage with the place at which it was left. That of the one on the screen is `place` itself. */
function savedStage(stage: Stage | SessionStage, place: Place): SessionStage {
  const { left } = place as TabPlace;
  const { anchor, fraction } =
    stage.id === place.stage ? place : (left.get(stage.id) ?? { anchor: null, fraction: 0 });
  const at = savedAnchor(anchor);
  return { ...stage, ...(at && { anchor: at }), fraction };
}

function saved(place: Place, file: string, isActive: boolean): SessionPlace {
  const { path, filter, query, anchor, fraction } = place;
  // As long as it was not joined with the filter, it is still what the session shows.
  const stage = place.stage ?? (place as TabPlace).joins;
  // Without their filters: the server has them, and takes only from here where each was left.
  const stages = (place as TabPlace).outline ?? place.stages;
  const at = savedAnchor(anchor);
  return {
    ...{ file, container: path },
    ...(filter?.text && (isActive || !isWhole(place)) && { filter: filter.text }),
    ...(filter?.search && !isWhole(place) && { search: filter.search }),
    ...(query !== null && { query }),
    ...(at && { anchor: at }),
    fraction,
    ...(stages.length > 0 && { stages: stages.map((one) => savedStage(one, place)) }),
    ...(stage !== null && { stage }),
  };
}

/** The place that the file shows comes first, then the others, the newest first. */
function placesOf({ info, place: shown, places }: FileTab, isActive: boolean): SessionPlace[] {
  const others = places.filter((place) => place !== shown && isMoved(place, isActive)).toReversed();
  // A file that was never looked at would come back just the same.
  if (others.length === 0 && isWhole(shown) && !isMoved(shown, isActive)) return [];
  // With too many, those go first that have no tree: a tree is work of the user. And without the
  // filter of the file an older bigjson has changed it, and `wanted` counts no more.
  const all = [shown, ...others];
  const isNeeded = (place: Place) => place === shown || hasStages(place) || (isActive && isWhole(place));
  const drops = all.filter((place) => !isNeeded(place)).toReversed();
  const dropped = new Set(drops.slice(0, Math.max(0, all.length - SESSION_PLACES_MAX)));
  const stay = all.filter((place) => !dropped.has(place));
  const first = stay.filter((place) => place === shown || (isActive && isWhole(place)));
  const rest = stay.filter((place) => !first.includes(place));
  const named = new Set([...first, ...rest].slice(0, SESSION_PLACES_MAX));
  return stay.filter((place) => named.has(place)).map((place) => saved(place, info.path, isActive));
}

const encoder = new TextEncoder();

/** What a place takes in the message, with its comma. */
const bytesOf = (place: SessionPlace): number => encoder.encode(JSON.stringify(place)).length + 1;

/**
 * What `session.save` sends: from what the tab knows of its files, and of which of them are in view. When that is more than a
 * message takes, the file on the screen comes first, and others are not named at all: of them the
 * session keeps what it has. Of the file on the screen the list that it shows comes first, then
 * those without stages, because the session keeps the trees of lists that are not named.
 */
export function viewOf(
  files: readonly FileTab[],
  active: FileTab | null,
  inView: readonly FileTab[] = active ? [active] : [],
): SessionView {
  const whole = active?.places.find(isWhole)?.filter;
  const { text: filter, search } = whole ?? {};
  const wanted: SessionWanted = { ...(search && { search }), ...(filter && { filter }) };
  const choice = active && { chosen: inView.map(({ info }) => info.path), wanted };
  let room = SESSION_VIEW_MAX_BYTES - encoder.encode(JSON.stringify(choice)).length;
  const take = (places: readonly SessionPlace[]): boolean => {
    const bytes = places.reduce((sum, place) => sum + bytesOf(place), 0);
    if (bytes > room) return false;
    room -= bytes;
    return true;
  };
  const ofActive = active ? placesOf(active, true) : [];
  const [shown] = ofActive;
  const byWorth = ofActive.toSorted((one, other) => {
    const worth = (place: SessionPlace) => {
      if (place === shown || place.container.length === 0) return 0;
      return place.stages ? 2 : 1;
    };
    return worth(one) - worth(other);
  });
  const named = new Set(byWorth.filter((place) => take([place])));
  const places = files.flatMap((file) => {
    if (file === active) return ofActive.filter((place) => named.has(place));
    const all = placesOf(file, false);
    return take(all) ? all : [];
  });
  return { active: active?.info.path ?? null, places, ...choice };
}

/**
 * What narrows the files in view, by a session. One of an older bigjson has a filter for each file:
 * that of the shown one counts, and `others` has the rest, which would be lost.
 */
export function wantedOf(
  view: SessionView,
  shown: string | null,
): { wanted: SessionWanted; others: string[] } {
  if (view.wanted) return { wanted: view.wanted, others: [] };
  const wholes = view.places.filter(({ container }) => container.length === 0);
  const { search, filter } = wholes.find(({ file }) => file === shown) ?? {};
  const others = new Set(wholes.flatMap((place) => place.filter || []));
  others.delete(filter ?? '');
  return { wanted: { ...(search && { search }), ...(filter && { filter }) }, others: [...others] };
}

/** The places of each view by their file. A session can have thousands of files. */
const byFile = new WeakMap<SessionView, Map<string, SessionPlace[]>>();

/** The places of one file, for a tab that opens it. */
export function placesFor(view: SessionView, path: string): SessionPlace[] {
  let places = byFile.get(view);
  if (!places) {
    places = new Map();
    for (const place of view.places) {
      const others = places.get(place.file);
      if (others) others.push(place);
      else places.set(place.file, [place]);
    }
    byFile.set(view, places);
  }
  return places.get(path) ?? [];
}
