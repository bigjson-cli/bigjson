// What a session remembers of the page: from the places of a tab to the message
// `session.save`, and back. No DOM, no requests.
import type { Anchor, FileTab, Place, TabPlace } from './files.ts';
import { SESSION_PLACES_MAX } from './limits.ts';
import type { SessionPlace, SessionStage, SessionView, Stage } from './protocol/index.ts';

/**
 * The most that the places of a view take in a message. The server holds the view of a session
 * to the same number: `VIEW_MAX_BYTES` in `crates/bigjson/src/saved_sessions/content.rs`.
 */
export const SESSION_VIEW_MAX_BYTES = 32 * 1024 * 1024;

/** Whether a place is another one than that of a container nobody has looked at. */
const isMoved = ({ anchor, filter, query, fraction, stages }: Place) =>
  anchor !== null || filter !== null || query !== null || fraction !== 0 || stages.length > 0;

const savedAnchor = (anchor: Anchor | null) => anchor && { id: anchor.id, line: anchor.line, px: anchor.px };

/** A stage with the place at which it was left. That of the one on the screen is `place` itself. */
function savedStage(stage: Stage, place: Place): SessionStage {
  const { left } = place as TabPlace;
  const { anchor, fraction } =
    stage.id === place.stage ? place : (left.get(stage.id) ?? { anchor: null, fraction: 0 });
  const at = savedAnchor(anchor);
  return { ...stage, ...(at && { anchor: at }), fraction };
}

function saved(place: Place, file: string): SessionPlace {
  const { path, filter, query, anchor, fraction, stages, stage } = place;
  const at = savedAnchor(anchor);
  return {
    ...{ file, container: path },
    ...(filter?.text && { filter: filter.text }),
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
  const drops = all.filter((place) => place !== shown && place.stages.length === 0).toReversed();
  const dropped = new Set(drops.slice(0, Math.max(0, all.length - SESSION_PLACES_MAX)));
  const stay = all.filter((place) => !dropped.has(place)).slice(0, SESSION_PLACES_MAX);
  return stay.map((place) => saved(place, info.path));
}

const encoder = new TextEncoder();

/**
 * What `session.save` sends: from what the tab knows of its files. When that is more than a
 * message takes, places are left out, those of the file on the screen last. The server keeps the
 * trees of lists that are not named.
 */
export function viewOf(files: readonly FileTab[], active: FileTab | null): SessionView {
  let room = SESSION_VIEW_MAX_BYTES;
  const placesWithRoom = (file: FileTab): SessionPlace[] => {
    const places = placesOf(file);
    for (const [at, place] of places.entries()) {
      // With its comma.
      const bytes = encoder.encode(JSON.stringify(place)).length + 1;
      if (bytes > room) return places.slice(0, at);
      room -= bytes;
    }
    return places;
  };
  const ofActive = active && placesWithRoom(active);
  const places = files.flatMap((file) => (file === active ? (ofActive ?? []) : placesWithRoom(file)));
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
