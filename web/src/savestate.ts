// What a session remembers of the page: from the places of a tab to the message
// `session.save`, and back. No DOM, no requests.
import type { Anchor, FileTab, Place, TabPlace } from './files.ts';
import { SESSION_PLACES_MAX } from './limits.ts';
import type { SessionPlace, SessionView } from './protocol/index.ts';

/**
 * The most that the places of a view take in a message. It stays well below what the server
 * takes (`hello.limits.message`): the message says more than the places.
 */
export const SESSION_VIEW_MAX_BYTES = 32 * 1024 * 1024;

/** The stage that a session has shown here, as long as it was not joined with the filter. */
const joinsOf = (place: Place) => (place as TabPlace).joins;

/** Whether a place is another one than that of a container nobody has looked at. */
const isMoved = (place: Place) => {
  const { anchor, filter, query, fraction } = place;
  return anchor !== null || filter !== null || query !== null || fraction !== 0 || joinsOf(place) !== null;
};

const savedAnchor = (anchor: Anchor | null) => anchor && { id: anchor.id, line: anchor.line, px: anchor.px };

function saved(place: Place, file: string): SessionPlace {
  const { path, filter, query, anchor, fraction } = place;
  // The trees of stages are not named: the server has them, and the session keeps them.
  const stage = joinsOf(place);
  const at = savedAnchor(anchor);
  return {
    ...{ file, container: path },
    ...(filter?.text && { filter: filter.text }),
    ...(filter?.search && { search: filter.search }),
    ...(query !== null && { query }),
    ...(at && { anchor: at }),
    fraction,
    ...(stage !== null && { stage }),
  };
}

/** The place that the file shows comes first, then the others, the newest first. */
function placesOf({ info, place: shown, places }: FileTab): SessionPlace[] {
  const others = places.filter((place) => place !== shown && isMoved(place)).toReversed();
  // A file that was never looked at would come back just the same.
  if (others.length === 0 && shown.path.length === 0 && !isMoved(shown)) return [];
  return [shown, ...others].slice(0, SESSION_PLACES_MAX).map((place) => saved(place, info.path));
}

const encoder = new TextEncoder();

/** What a place takes in the message, with its comma. */
const bytesOf = (place: SessionPlace): number => encoder.encode(JSON.stringify(place)).length + 1;

/**
 * What `session.save` sends: from what the tab knows of its files. When that is more than a
 * message takes, the file on the screen comes first, and others are not named at all: of them the
 * session keeps what it has. Of the file on the screen the list that it shows comes first.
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
  const named = ofActive.filter((place) => take([place]));
  const places = files.flatMap((file) => {
    if (file === active) return named;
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
