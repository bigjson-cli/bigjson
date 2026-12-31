// What a session remembers of the page: from the places of a tab to the message
// `session.save`, and back. No DOM, no requests.
import type { Anchor, FileTab, Place, TabFile, TabPlace } from './files.ts';
import { SESSION_PLACES_MAX } from './limits.ts';
import type { SessionPlace, SessionView, SessionWanted } from './protocol/index.ts';
import type { Scope } from './scope.ts';

/**
 * The most that the places of a view take in a message. It stays well below what the server
 * takes (`hello.limits.message`): the message says more than the places.
 */
export const SESSION_VIEW_MAX_BYTES = 32 * 1024 * 1024;

/** The stage that a session has shown here, as long as it was not joined with the filter. */
const joinsOf = (place: Place) => (place as TabPlace).joins;

/**
 * Search and filter of the open files stand in `wanted`, and no file has its own. The filter stands
 * once more in the file on the screen, for an older bigjson, which knows only that.
 */
const isWhole = ({ path }: Place) => path.length === 0;

/**
 * The filter that is written for a place. `witness`: that of the open files, when this file is on the
 * screen and has to say it once more.
 */
function filterOf(place: Place, witness: string | null): string {
  if (isWhole(place)) {
    if (witness !== null) return witness;
    // A stage that waits says which filter it is about: that of the files can change without it.
    if (joinsOf(place) === null) return '';
  }
  return place.filter?.text ?? '';
}

/** The search that is applied, with its field. Without a text a field says nothing. */
function ofScope({ filter }: Pick<Scope, 'filter'>): SessionWanted {
  const { search, searchIn } = filter ?? {};
  return { ...(search && { search, ...(searchIn && { searchIn }) }) };
}

/** The search that is written for a place. That of the open files has no witness: it is in `wanted`. */
const searchOf = (place: Place): SessionWanted => (isWhole(place) ? {} : ofScope(place));

/** Whether a place is another one than that of a container nobody has looked at. */
const isMoved = (place: Place, witness: string | null) => {
  const { anchor, query, fraction } = place;
  const { hadMore } = place as TabPlace;
  const search = searchOf(place);
  const isNarrow = filterOf(place, witness) !== '' || Object.keys(search).length > 0;
  return anchor !== null || isNarrow || query !== null || fraction !== 0 || hadMore;
};

const savedAnchor = (anchor: Anchor | null) => anchor && { id: anchor.id, line: anchor.line, px: anchor.px };

function saved(place: Place, file: string, witness: string | null): SessionPlace {
  const text = filterOf(place, witness);
  const { path, query, anchor, fraction } = place;
  // The trees of stages are not named: the server has them, and the session keeps them.
  const stage = joinsOf(place);
  const at = savedAnchor(anchor);
  return {
    ...{ file, container: path },
    ...(text && { filter: text }),
    ...searchOf(place),
    ...(query !== null && { query }),
    ...(at && { anchor: at }),
    fraction,
    ...(stage !== null && { stage }),
  };
}

/** The place that the file shows comes first, then the others, the newest first. */
function placesOf(
  { info, place: shown, places }: FileTab,
  isActive: boolean,
  witness: string | null = null,
): SessionPlace[] {
  const others = places.filter((place) => place !== shown && isMoved(place, witness)).toReversed();
  // A file that was never looked at would come back just the same.
  if (others.length === 0 && isWhole(shown) && !isMoved(shown, witness)) return [];
  // Without the filter of the file an older bigjson has changed the state, and `wanted` counts no
  // more. So that place is never one too many.
  const all = [shown, ...others];
  const whole = isActive ? all.filter(isWhole) : [];
  const stay = [...new Set([shown, ...whole, ...others])].slice(0, SESSION_PLACES_MAX);
  return all.filter((place) => stay.includes(place)).map((place) => saved(place, info.path, witness));
}

const encoder = new TextEncoder();

/** What a place takes in the message, with its comma. */
const bytesOf = (place: SessionPlace): number => encoder.encode(JSON.stringify(place)).length + 1;

/**
 * What `session.save` sends: from what the tab knows of its files, and which of them are in view. When that is more than a
 * message takes, the file on the screen comes first, and others are not named at all: of them the
 * session keeps what it has. Of the file on the screen the list that it shows comes first.
 */
export function viewOf(
  files: readonly FileTab[],
  active: FileTab | null,
  inView: readonly FileTab[] = active ? [active] : [],
): SessionView {
  const scope = (active as TabFile | null)?.view;
  const filter = scope?.filter?.text;
  const wanted: SessionWanted = { ...(scope && ofScope(scope)), ...(filter && { filter }) };
  const choice = active ? { chosen: inView.map(({ info }) => info.path), wanted } : null;
  let room = SESSION_VIEW_MAX_BYTES - encoder.encode(JSON.stringify(choice)).length;
  const take = (places: readonly SessionPlace[]): boolean => {
    const bytes = places.reduce((sum, place) => sum + bytesOf(place), 0);
    if (bytes > room) return false;
    room -= bytes;
    return true;
  };
  const ofActive = active ? placesOf(active, true, filter ?? '') : [];
  const [shown] = ofActive;
  // The filter of the file goes before the other lists in it.
  const isFirst = (place: SessionPlace) => place === shown || place.container.length === 0;
  const byWorth = [...ofActive.filter(isFirst), ...ofActive.filter((place) => !isFirst(place))];
  const fit = new Set(byWorth.filter((place) => take([place])));
  const named = ofActive.filter((place) => fit.has(place));
  const places = files.flatMap((file) => {
    // Of a file that it does not name the session keeps the places, and has found them itself.
    if (file.places.some((place) => (place as TabPlace).lost)) return [];
    if (file === active) return named;
    const all = placesOf(file, false);
    return take(all) ? all : [];
  });
  return { active: active?.info.path ?? null, places, ...choice };
}

/**
 * What narrows the open files, by a session. One of an older bigjson has a filter for each file: that
 * of the shown one counts, and `others` has the rest, which would be lost. One with `wanted` can still
 * have a search and a filter of a file that is one object: when that file is shown and `wanted` is
 * empty, they count.
 */
export function wantedOf(
  view: SessionView,
  shown: string | null,
  isObject: (file: string) => boolean = () => false,
): { wanted: SessionWanted; others: string[] } {
  const wholes = view.places.filter(
    ({ container, file }) => container.length === 0 && (!view.wanted || isObject(file)),
  );
  const { search, searchIn, filter } = wholes.find(({ file }) => file === shown) ?? {};
  const found = { ...(search && { search }), ...(searchIn && { searchIn }) };
  const isEmpty = !view.wanted?.search && !view.wanted?.filter;
  const wanted = (!isEmpty && view.wanted) || { ...found, ...(filter && { filter }) };
  const others = new Set(wholes.flatMap((place) => place.filter || []));
  others.delete(wanted.filter ?? '');
  return { wanted, others: [...others] };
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
