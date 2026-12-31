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
 * Search and filter of the files in view stand in `wanted`, and no file has its own. The filter
 * stands once more in the file on the screen, for an older bigjson, which knows only that.
 */
const isWhole = ({ path }: Place) => path.length === 0;

/**
 * The filter that is written for a place. `witness`: that of the files in view, when this file is on
 * the screen and has to say it once more. A file that is one object has a filter of its own.
 */
function filterOf(place: Place, witness: string | null): string {
  if (isWhole(place)) {
    if (witness !== null) return witness;
    // A stage that waits says which filter it is about: that of the files can change without it.
    if (place.file.info.holds === 'list' && joinsOf(place) === null) return '';
  }
  return place.filter?.text ?? '';
}

/** The search that is applied. Without one, the field that waits for a text: the page shows it. */
function ofScope({ filter, searchIn }: Pick<Scope, 'filter' | 'searchIn'>): SessionWanted {
  if (!filter?.search) return searchIn ? { searchIn } : {};
  return { search: filter.search, ...(filter.searchIn && { searchIn: filter.searchIn }) };
}

/** The search that is written for a place. That of the files in view has no witness: it is in `wanted`. */
function searchOf(place: Place, witness: string | null): SessionWanted {
  if (isWhole(place) && (witness !== null || place.file.info.holds === 'list')) return {};
  return ofScope(place);
}

/** Whether a place is another one than that of a container nobody has looked at. */
const isMoved = (place: Place, witness: string | null) => {
  const { anchor, query, fraction } = place;
  const { hadStage } = place as TabPlace;
  const search = searchOf(place, witness);
  const isNarrow = filterOf(place, witness) !== '' || Object.keys(search).length > 0;
  return anchor !== null || isNarrow || query !== null || fraction !== 0 || hadStage;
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
    ...searchOf(place, witness),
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
  // The state has room for one filter of the file on the screen. An object is in view alone: while
  // the lists have nothing, nothing is lost without the choice, and its own search and filter stay.
  const own = active?.info.holds === 'list' ? null : active?.places.find(isWhole);
  const isOwn = Boolean(own?.filter || own?.searchIn) && Object.keys(wanted).length === 0;
  const choice = active && !isOwn ? { chosen: inView.map(({ info }) => info.path), wanted } : null;
  let room = SESSION_VIEW_MAX_BYTES - encoder.encode(JSON.stringify(choice)).length;
  const take = (places: readonly SessionPlace[]): boolean => {
    const bytes = places.reduce((sum, place) => sum + bytesOf(place), 0);
    if (bytes > room) return false;
    room -= bytes;
    return true;
  };
  const ofActive = active ? placesOf(active, true, isOwn ? null : (filter ?? '')) : [];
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
 * What narrows the files in view, by a session. One of an older bigjson has a filter for each file:
 * that of the shown one counts, and `others` has the rest, which would be lost. That of a file that
 * is one object is for no other, and stays with it.
 */
export function wantedOf(
  view: SessionView,
  shown: string | null,
  isObject: (file: string) => boolean = () => false,
): { wanted: SessionWanted; others: string[] } {
  if (view.wanted) return { wanted: view.wanted, others: [] };
  const wholes = view.places.filter(({ container, file }) => container.length === 0 && !isObject(file));
  const { search, searchIn, filter } = wholes.find(({ file }) => file === shown) ?? {};
  const others = new Set(wholes.flatMap((place) => place.filter || []));
  others.delete(filter ?? '');
  const found = { ...(search && { search }), ...(searchIn && { searchIn }) };
  return { wanted: { ...found, ...(filter && { filter }) }, others: [...others] };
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
