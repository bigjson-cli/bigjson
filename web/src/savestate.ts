// What a session remembers of the page: from the places of a tab to the message
// `session.save`, and back. No DOM, no requests.
import type { Anchor, FileTab, Place, TabPlace } from './files.ts';
import { SESSION_PLACES_MAX } from './limits.ts';
import type { SessionPlace, SessionStage, SessionView, Stage } from './protocol/index.ts';

/**
 * The most that the places of a view take in a message. It stays well below what the server
 * takes (`hello.limits.message`): the message says more than the places.
 */
export const SESSION_VIEW_MAX_BYTES = 32 * 1024 * 1024;

/** Whether a place is another one than that of a container nobody has looked at. */
const isMoved = (place: Place) => {
  const { anchor, filter, query, fraction } = place;
  return anchor !== null || filter !== null || query !== null || fraction !== 0 || hasStages(place);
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

function saved(place: Place, file: string): SessionPlace {
  const { path, filter, query, anchor, fraction } = place;
  // As long as it was not joined with the filter, it is still what the session shows.
  const stage = place.stage ?? (place as TabPlace).joins;
  // Without their filters: the server has them, and takes only from here where each was left.
  const stages = (place as TabPlace).outline ?? place.stages;
  const at = savedAnchor(anchor);
  return {
    ...{ file, container: path },
    ...(filter?.text && { filter: filter.text }),
    ...(filter?.search && { search: filter.search }),
    ...(query !== null && { query }),
    ...(at && { anchor: at }),
    fraction,
    ...(stages.length > 0 && { stages: stages.map((one) => savedStage(one, place)) }),
    ...(stage !== null && { stage }),
  };
}

/** The place that the file shows comes first, then the others, the newest first. */
function placesOf({ info, place: shown, places }: FileTab): SessionPlace[] {
  const others = places.filter((place) => place !== shown && isMoved(place)).toReversed();
  // A file that was never looked at would come back just the same.
  if (others.length === 0 && shown.path.length === 0 && !isMoved(shown)) return [];
  // With too many, those go first that have no tree: a tree is work of the user.
  const all = [shown, ...others];
  const drops = all.filter((place) => place !== shown && !hasStages(place)).toReversed();
  const dropped = new Set(drops.slice(0, Math.max(0, all.length - SESSION_PLACES_MAX)));
  const stay = all.filter((place) => !dropped.has(place)).slice(0, SESSION_PLACES_MAX);
  return stay.map((place) => saved(place, info.path));
}

const encoder = new TextEncoder();

/** What a place takes in the message, with its comma. */
const bytesOf = (place: SessionPlace): number => encoder.encode(JSON.stringify(place)).length + 1;

/**
 * What `session.save` sends: from what the tab knows of its files. When that is more than a
 * message takes, the file on the screen comes first, and others are not named at all: of them the
 * session keeps what it has. Of the file on the screen the list that it shows comes first, then
 * those without stages, because the session keeps the trees of lists that are not named.
 */
export function viewOf(files: readonly FileTab[], active: FileTab | null): SessionView {
  let room = SESSION_VIEW_MAX_BYTES;
  const take = (places: readonly SessionPlace[]): boolean => {
    const bytes = places.reduce((sum, place) => sum + bytesOf(place), 0);
    if (bytes > room) return false;
    room -= bytes;
    return true;
  };
  const ofActive = active ? placesOf(active) : [];
  const [shown] = ofActive;
  const byWorth = ofActive.toSorted((one, other) => {
    const worth = (place: SessionPlace) => (place === shown ? 0 : place.stages ? 2 : 1);
    return worth(one) - worth(other);
  });
  const named = new Set(byWorth.filter((place) => take([place])));
  const places = files.flatMap((file) => {
    if (file === active) return ofActive.filter((place) => named.has(place));
    const all = placesOf(file);
    return take(all) ? all : [];
  });
  return { active: active?.info.path ?? null, places };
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
