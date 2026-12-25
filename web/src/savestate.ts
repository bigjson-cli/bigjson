// What a session remembers of the page: from the places of a tab to the message
// `session.save`, and back. No DOM, no requests.
import type { FileTab, Place } from './files.ts';
import { SESSION_PLACES_MAX } from './limits.ts';
import type { SessionPlace, SessionView } from './protocol/index.ts';

/** Whether a place is another one than that of a container nobody has looked at. */
const isMoved = ({ anchor, filter, query, fraction }: Place) =>
  anchor !== null || filter !== null || query !== null || fraction !== 0;

function saved({ path, filter, query, anchor, fraction }: Place, file: string): SessionPlace {
  return {
    ...{ file, container: path },
    ...(filter && { filter: filter.text }),
    ...(query !== null && { query }),
    ...(anchor && { anchor: { id: anchor.id, line: anchor.line, px: anchor.px } }),
    fraction,
  };
}

/** The place that the file shows comes first, then the others, the newest first. */
function placesOf({ info, place: shown, places }: FileTab): SessionPlace[] {
  const others = places.filter((place) => place !== shown && isMoved(place)).toReversed();
  // A file that was never looked at would come back just the same.
  if (others.length === 0 && shown.path.length === 0 && !isMoved(shown)) return [];
  return [shown, ...others].slice(0, SESSION_PLACES_MAX).map((place) => saved(place, info.path));
}

/** What `session.save` sends: from what the tab knows of its files. */
export function viewOf(files: readonly FileTab[], active: FileTab | null): SessionView {
  return { active: active?.info.path ?? null, places: files.flatMap(placesOf) };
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
