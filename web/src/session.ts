// The state of the page and everything that can be done to it. The panels and the
// data view call these actions and listen for topics; they never talk to each other.
import { type Client, RequestError } from './client.ts';
import { type FileTab, type LineRef, type Place, TabFile, type TabPlace } from './files.ts';
import { formatCount } from './format.ts';
import { pathInside } from './paths.ts';
import type {
  ContainerPath,
  FileChanged,
  FileId,
  FileKind,
  IndexProgress,
  OpenFile,
  PrefsSet,
  ProfileReady,
  RecordId,
  Theme,
  ValuePath,
  ViewRecord,
} from './protocol/index.ts';
import { Windows } from './windows.ts';

export type Topic =
  | 'files'
  | 'index'
  | 'place'
  | 'profile'
  | 'look'
  | 'frame'
  | 'current'
  | 'disk'
  | 'going'
  | 'notice'
  | 'connection';

export type GoTarget = { number: number } | { fraction: number } | 'first' | 'last';

/** What the data view does for the others. */
export interface DataView {
  /**
   * Shows a place at its anchor, with its current line. Called when another place
   * is shown, also while its view is still being opened (`windows` is `null`), and
   * again when the view is open or has failed.
   */
  show(place: Place): void;
  /** Runs a change of folds or look and keeps the top line, or `pin`, where it is on screen. */
  update(change: () => void, pin?: LineRef): void;
  goTo(target: GoTarget): void;
  /** Gives the focus to the rows. */
  focus(): void;
  /** The record at the top, and the scrollbar's place from 0 to 1. */
  readonly top: { record: ViewRecord; fraction: number } | null;
  /** The rows are out of date, because a search takes long. */
  readonly waiting: boolean;
  /** Why no rows are shown: the container is empty, or it cannot be opened. */
  readonly nothing: 'empty' | 'failed' | null;
  /** The line that a row element, or an element in it, shows. */
  lineAt(element: Element): LineRef | null;
  /** `null` when the line is not on screen. */
  elementOf(line: LineRef): HTMLElement | null;
}

/** So many containers keep their view on the server and their records here. */
const OPEN_VIEWS = 4;
/** The page becoming visible and getting the focus are one event within this many milliseconds. */
const FOCUS_PAUSE = 1_000;

const COPY_REFUSED = 'The browser did not allow copying';
const PART_GONE = 'This part of the file is gone.';

const nothing = () => {};
const asError = (error: unknown): RequestError =>
  error instanceof RequestError ? error : new RequestError('internal', String(error));

/** Before a data view is attached. */
const NO_VIEW: DataView = {
  show: nothing,
  update: (change) => change(),
  goTo: nothing,
  focus: nothing,
  top: null,
  waiting: false,
  nothing: null,
  lineAt: () => null,
  elementOf: () => null,
};

export class Session {
  readonly client: Client;
  readonly look = { wrap: false, colours: true };
  #files: TabFile[] = [];
  #active: TabFile | null = null;
  #theme: Theme;
  #depth = 2;
  #view = NO_VIEW;
  #going: { number: number } | null = null;
  #notice: string | null = null;

  /** The preferences are read, so that files can be shown. */
  #isReady = false;
  /** Calls of `openFiles` that run: they choose the active file themselves. */
  #openings = 0;
  /** The connection was lost: the server has none of our views any more. */
  #hasLostViews = false;
  /** The container that was on screen is gone, and the one around it is being opened. */
  #isPartGone = false;
  /** The places with an open view, the one on screen last. */
  #recent: TabPlace[] = [];
  #focusedAt = Number.NEGATIVE_INFINITY;

  readonly #listeners = new Set<{ topics: string[]; run: () => void }>();
  /** How many actions are running, one inside the other, and what they have to tell. */
  #actions = 0;
  readonly #topics = new Set<Topic>();

  constructor(client: Client) {
    this.client = client;
    this.#theme = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
    client.on('files.updated', ({ files }) => {
      this.#takeFiles(files);
      // Another tab may have reloaded the file: then the view is gone.
      this.#hint();
    });
    client.on('index.progress', (event) => this.#indexed(event));
    client.on('file.changed', (event) => this.#changedOnDisk(event));
    client.on('profile.ready', (event) => this.#profileReady(event));
    client.on('error', (error) => this.#tellError(error));
    client.onState(() => this.#connectionChanged());
    window.addEventListener('focus', () => this.#focused());
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') this.#focused();
    });
  }

  get files(): readonly FileTab[] {
    return this.#files;
  }
  get active(): FileTab | null {
    return this.#active;
  }
  /** Of the active file. */
  get place(): Place | null {
    return this.#place;
  }
  get theme(): Theme {
    return this.#theme;
  }
  /** The folder of the command line in which the Open dialog starts. */
  get openDialog(): string | null {
    return this.client.hello?.openDialog ?? null;
  }
  /** A "Go to" that waits for the index. */
  get going(): { number: number } | null {
    return this.#going;
  }
  /** The newest message for the user. */
  get notice(): string | null {
    return this.#notice;
  }
  /** The attached view. */
  get view(): DataView {
    return this.#view;
  }
  get #place(): TabPlace | null {
    return this.#active?.place ?? null;
  }

  attach(view: DataView): void {
    this.#view = view;
    if (this.#place) view.show(this.#place);
  }

  /** Waits for `hello` and the preferences, takes the open files over and shows the first. */
  async start(): Promise<void> {
    const { client } = this;
    if (!client.hello) {
      await new Promise<void>((resolve) => {
        const stop = client.onState((state) => {
          if (state !== 'open' && state !== 'stopped') return;
          stop();
          resolve();
        });
      });
    }
    this.#act(() => this.#takeFiles(client.hello?.files ?? []));
    // Without the preferences the page goes on with the defaults.
    const prefs = await client.request('prefs.get', {}).catch(() => null);
    this.#act(() => {
      this.#isReady = true;
      if (prefs) {
        this.look.wrap = prefs.wrap;
        this.look.colours = prefs.colours;
        this.#depth = prefs.depth ?? Number.POSITIVE_INFINITY;
        for (const file of this.#files) for (const { folds } of file.places) folds.depth = this.#depth;
        if (prefs.theme) this.#theme = prefs.theme;
      }
      document.documentElement.dataset.theme = this.#theme;
      this.emit('look');
      this.#showAny();
    });
  }

  // ------------------------------------------------------------------- topics

  /** `topics` are names with spaces between them. Returns a function that stops the calls. */
  on(topics: string, run: () => void): () => void {
    const listener = { topics: topics.split(' '), run };
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Tells a topic: at the end of the action that runs, or at once when none does. */
  emit(topic: Topic): void {
    this.#act(() => this.#topics.add(topic));
  }

  /** Runs an action. Each listener is called once, after it. */
  #act(action: () => void): void {
    this.#actions += 1;
    try {
      action();
    } finally {
      this.#actions -= 1;
      if (this.#actions === 0) this.#tellTopics();
    }
  }

  #tellTopics(): void {
    const told = new Set<string>(this.#topics);
    this.#topics.clear();
    if (told.size === 0) return;
    for (const { topics, run } of [...this.#listeners]) {
      if (topics.some((topic) => told.has(topic))) run();
    }
  }

  /** Shows a message: the topic `notice`. */
  tell(message: string): void {
    this.#notice = message;
    this.emit('notice');
  }

  /** Tells why a request failed. `bad_request` is a fault of the page: the client has logged it. */
  #tellError({ code, message }: Pick<RequestError, 'code' | 'message'>): void {
    if (code !== 'bad_request') this.tell(message);
  }

  // -------------------------------------------------------------------- files

  /** Opens files one after the other; the last one that opens becomes active. Returns the errors by path. */
  async openFiles(paths: readonly string[], as?: FileKind): Promise<{ path: string; error: RequestError }[]> {
    const errors: { path: string; error: RequestError }[] = [];
    let last: FileId | null = null;
    this.#openings += 1;
    for (const path of paths) {
      try {
        const { file } = await this.client.request('file.open', { path, ...(as && { as }) });
        last = file.id;
        const others = this.#files.map(({ info }) => info).filter(({ id }) => id !== file.id);
        if (others.length === this.#files.length) this.#takeFiles([...others, file]);
      } catch (error) {
        errors.push({ path, error: asError(error) });
      }
    }
    this.#openings -= 1;
    const file = this.#fileOf(last);
    if (file) this.activate(file);
    else this.#act(() => this.#showAny());
    return errors;
  }

  activate(file: FileTab): void {
    const next = this.#fileOf(file.info.id);
    if (!next || next === this.#active) return;
    this.#act(() => {
      this.stopGoing();
      this.#active = next;
      this.emit('files');
      this.#show();
    });
  }

  async close(file: FileTab): Promise<void> {
    const { id } = file.info;
    try {
      await this.client.request('file.close', { file: id });
    } catch (error) {
      const refused = asError(error);
      if (refused.code !== 'not_open') {
        this.#tellError(refused);
        return;
      }
    }
    this.#takeFiles(this.#files.map(({ info }) => info).filter((info) => info.id !== id));
  }

  async reload(file: FileTab, as?: FileKind): Promise<void> {
    try {
      const { file: info } = await this.client.request('file.reload', {
        file: file.info.id,
        ...(as && { as }),
      });
      const tab = this.#fileOf(info.id);
      if (tab) this.#act(() => this.#reloaded(tab, info));
    } catch (error) {
      this.#tellError(asError(error));
    }
  }

  /** The views of a file are gone. Its places stay, unless it is of another kind now. */
  #reloaded(file: TabFile, info: OpenFile): void {
    for (const place of file.places) this.#drop(place);
    file.take(info, this.#depth);
    file.disk = null;
    this.emit('files');
    this.emit('disk');
    if (file === this.#active) this.#show();
  }

  #fileOf(id: FileId | null): TabFile | null {
    return this.#files.find(({ info }) => info.id === id) ?? null;
  }

  /** Takes over the list of the server. */
  #takeFiles(list: readonly OpenFile[]): void {
    this.#act(() => {
      const before = this.#files;
      let isNew = list.length !== before.length;
      this.#files = list.map((info, index) => {
        const known = before.find((file) => file.info.id === info.id);
        if (known !== before[index]) isNew = true;
        if (!known) {
          isNew = true;
          return new TabFile(info, this.#depth);
        }
        const { kind } = known.info;
        if (known.take(info, this.#depth)) {
          isNew = true;
          this.emit('index');
          if (info.kind !== kind && known === this.#active) this.#show();
        }
        return known;
      });
      for (const file of before) {
        if (!this.#files.includes(file)) for (const place of file.places) this.#drop(place);
      }
      if (isNew) this.emit('files');
      const active = this.#active;
      if (active && !this.#files.includes(active)) {
        this.stopGoing();
        this.#active = null;
        this.emit('place');
        this.#showAny(before.indexOf(active));
      } else {
        this.#showAny();
      }
    });
  }

  /** Shows the file at a position, or the last one, when none is active. */
  #showAny(position = 0): void {
    const file = this.#files[Math.min(position, this.#files.length - 1)];
    if (file && !this.#active && this.#isReady && this.#openings === 0) this.activate(file);
  }

  #changedOnDisk(event: FileChanged): void {
    const file = this.#fileOf(event.file);
    if (!file) return;
    file.disk = event;
    this.emit('disk');
  }

  #indexed({ file: id, container, bytes, records, done }: IndexProgress): void {
    const file = this.#fileOf(id);
    if (!file) return;
    if (container.length > 0) {
      const place = file.knownPlace(container);
      if (!place) return;
      place.found = records;
      place.reached = bytes;
      if (place === this.#place) this.emit('index');
      return;
    }
    file.progress(bytes, records, done);
    this.emit('index');
  }

  // ------------------------------------------------------------------- places

  /** Shows a container. `label` names it in the breadcrumb, if it is new. */
  zoomTo(path: ContainerPath, label?: string): void {
    const file = this.#active;
    if (!file) return;
    const place = file.placeAt(path, this.#depth);
    if (label !== undefined) file.setLabel(path, label);
    if (place === file.place) return;
    this.#act(() => {
      this.stopGoing();
      file.place = place;
      this.#show();
    });
  }

  /** Zooms into the value of a line. Tells the user when it cannot. */
  zoomIn(line: LineRef): void {
    const { place } = this;
    const file = this.#active;
    const record = place?.windows?.record(line.id);
    if (!file || !place?.windows || !record) return;
    const isContainer =
      line.path.length > 0
        ? ['open', 'close', 'folded', 'lazy', 'stub', 'compact'].includes(line.kind)
        : record.valid !== false && /^\s*[[{]/.test(record.text);
    if (!isContainer) {
      this.tell('Only an array or an object can be opened on its own.');
      return;
    }
    const { kind } = place.windows.view;
    const path = pathInside(place.path, kind, record, line.path);
    const ofRecord = pathInside(place.path, kind, record, []);
    if (!path || !ofRecord) {
      this.tell('This can be opened as soon as the number of the record is known.');
      return;
    }
    file.setLabel(ofRecord, labelOf(record));
    this.zoomTo(path);
  }

  /** One level up. Nothing at the file itself. */
  up(): void {
    const { place } = this;
    if (place && place.path.length > 0) this.zoomTo(place.path.slice(0, -1));
  }

  /** Brings the place of the active file on screen. */
  #show(): void {
    const place = this.#place;
    if (!place) return;
    this.#recent = [...this.#recent.filter((other) => other !== place), place];
    if (this.#recent.length > OPEN_VIEWS) this.#drop(this.#recent[0] as TabPlace);
    this.#view.show(place);
    this.emit('place');
    if (place.windows) this.#tellPartGone();
    else if (!place.opening) this.#open(place);
    this.#loadProfile(place);
  }

  #drop(place: TabPlace): void {
    place.dropView();
    this.#recent = this.#recent.filter((other) => other !== place);
  }

  async #open(place: TabPlace): Promise<void> {
    const { client } = this;
    const { limits } = client.hello ?? {};
    if (client.state !== 'open' || !limits) return; // done when the connection is back
    const request = Symbol('view.open');
    place.opening = request;
    place.failed = null;
    const { info } = place.file;
    try {
      const { view } = await client.request('view.open', {
        file: info.id,
        container: place.path,
        spec: null,
      });
      if (place.opening !== request) {
        client.request('view.close', { view: view.id }).catch(nothing);
        return;
      }
      place.opening = null;
      const last = { fraction: place.fraction, size: place.file.info.size };
      const windows = new Windows(client, info.id, place.path, view, limits, last);
      windows.setWhole(place.folds.expanded);
      place.windows = windows;
      if (view.records !== null) place.found = view.records;
      let { records, end } = windows.view;
      windows.onFailure((error) => this.#windowFailed(place, windows, error));
      windows.onChange(() => {
        if (place !== this.#place) return;
        if (records !== windows.view.records || end !== windows.view.end) {
          ({ records, end } = windows.view);
          this.emit('index');
        }
        if (this.#going && !windows.seeking) this.#setGoing(null);
      });
    } catch (error) {
      if (place.opening !== request) return;
      place.opening = null;
      const { code } = asError(error);
      if (code === 'container_gone' && place.path.length > 0) {
        this.#gone(place);
        return;
      }
      // `not_open`: the file was closed, and `files.updated` tells it.
      if (code === 'disconnected' || code === 'not_open') return;
      place.failed = asError(error);
    }
    if (place !== this.#place) return;
    this.#act(() => {
      this.#view.show(place);
      this.emit('place');
      this.#tellPartGone();
    });
  }

  /** A window or a search of a place has failed. */
  #windowFailed(place: TabPlace, windows: Windows, error: RequestError): void {
    if (place.windows !== windows) return;
    const { code } = error;
    if (code === 'not_open') this.#viewGone(place);
    else if (code === 'container_gone' && place.path.length > 0) this.#gone(place);
    else if (code !== 'disconnected' && place === this.#place) this.#tellError(error);
  }

  /** The server has closed a view, because the file was reloaded. */
  #viewGone(place: TabPlace): void {
    this.#act(() => {
      const { file } = place;
      this.#drop(place);
      if (file.disk) {
        file.disk = null;
        this.emit('disk');
      }
      if (place === this.#place) this.#show();
    });
  }

  /** A container is not there any more: the one around it takes its place. */
  #gone(place: TabPlace): void {
    this.#act(() => {
      const { file, path } = place;
      this.#drop(place);
      file.forget(place);
      if (file.place !== place) return;
      const isOnScreen = place === this.#place;
      if (isOnScreen) this.stopGoing();
      file.place = file.placeAt(path.slice(0, -1), this.#depth);
      if (!isOnScreen) return;
      this.#isPartGone = true;
      this.#show();
    });
  }

  #tellPartGone(): void {
    if (!this.#isPartGone) return;
    this.#isPartGone = false;
    this.tell(PART_GONE);
  }

  // ----------------------------------------------------------------- profiles

  async #loadProfile(place: TabPlace): Promise<void> {
    if (this.client.state !== 'open') return;
    const request = Symbol('profile.get');
    place.profileRequest = request;
    try {
      const fields = { file: place.file.info.id, container: place.path };
      const profile = await this.client.request('profile.get', fields);
      if (place.profileRequest !== request) return;
      place.profile = profile;
      if (place === this.#place) this.emit('profile');
    } catch {
      // The page goes on without a profile. What is wrong with the container, the view tells.
    }
  }

  #profileReady({ file, container }: ProfileReady): void {
    const place = this.#place;
    if (place && place === this.#fileOf(file)?.knownPlace(container)) this.#loadProfile(place);
  }

  // --------------------------------------------------------- the connection

  #connectionChanged(): void {
    const { client } = this;
    this.#act(() => {
      this.emit('connection');
      if (client.state !== 'open') {
        this.#hasLostViews = true;
        this.#setGoing(null);
        return;
      }
      if (!this.#hasLostViews || !this.#isReady) return;
      this.#hasLostViews = false;
      for (const file of this.#files) for (const place of file.places) this.#drop(place);
      const active = this.#active;
      this.#takeFiles(client.hello?.files ?? []);
      if (active && active === this.#active) this.#show();
    });
  }

  /** The user is back at the page: the server looks whether the file has changed. */
  #focused(): void {
    const now = performance.now();
    if (now - this.#focusedAt < FOCUS_PAUSE) return;
    if (this.#hint(true)) this.#focusedAt = now;
  }

  /** Sends `view.hint` for the view on screen. Says whether there is one. */
  #hint(focus = false): boolean {
    const place = this.#place;
    const windows = place?.windows;
    if (!place || !windows || this.client.state !== 'open') return false;
    const fields = { view: windows.view.id, anchor: place.anchor?.id ?? null, ...(focus && { focus }) };
    this.client.request('view.hint', fields).catch((error: RequestError) => {
      if (error.code === 'not_open') this.#windowFailed(place, windows, error);
    });
    return true;
  }

  // -------------------------------------------------------- folding and look

  toggleFold(line: LineRef, fully = false): void {
    const { place } = this;
    if (!place) return;
    if (line.kind === 'lazy') {
      this.zoomIn(line);
      return;
    }
    this.#view.update(() => {
      if (fully && line.path.length === 0) place.folds.openFully(line.id);
      else place.folds.setOpen(line.id, line.path, line.kind !== 'open');
    }, line);
  }

  foldAll(expanded: boolean, depth?: number): void {
    const { place } = this;
    if (!place) return;
    this.#view.update(() => {
      place.folds.setAll(expanded, depth);
      place.windows?.setWhole(expanded);
    });
    this.emit('look');
    if (depth === undefined) return;
    this.#depth = depth;
    this.#store({ key: 'depth', value: Number.isFinite(depth) ? depth : null });
  }

  showInFull(line: LineRef): void {
    this.#view.update(() => this.place?.folds.showInFull(line.id, line.path), line);
  }

  toggleLook(name: 'wrap' | 'colours'): void {
    // Told inside the change: a listener may change how high the rows are.
    this.#view.update(() => {
      this.look[name] = !this.look[name];
      this.emit('look');
    });
    this.#store({ key: name, value: this.look[name] });
  }

  setTheme(theme: Theme): void {
    this.#theme = theme;
    document.documentElement.dataset.theme = theme;
    this.emit('look');
    this.#store({ key: 'theme', value: theme });
  }

  /** The setting counts for this tab, also when it cannot be stored. */
  #store(change: PrefsSet): void {
    this.client.request('prefs.set', change).catch(nothing);
  }

  // ---------------------------------------------------------------- positions

  goTo(target: GoTarget): void {
    const place = this.#place;
    if (!place) return;
    const waits =
      typeof target === 'object' &&
      'number' in target &&
      place.windows?.view.records === null &&
      target.number > place.found;
    this.#setGoing(waits ? { number: target.number } : null);
    this.#view.goTo(target);
  }

  stopGoing(): void {
    if (!this.#going) return;
    this.#setGoing(null);
    this.#place?.windows?.stopSeek();
  }

  #setGoing(going: { number: number } | null): void {
    if (going === this.#going) return;
    this.#going = going;
    this.emit('going');
  }

  // ------------------------------------------------------------ the clipboard

  /** This and `copyValue` are the only code that writes to the clipboard. Never rejects. */
  async copyText(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      this.tell('Copied');
    } catch {
      this.tell(COPY_REFUSED);
    }
  }

  /**
   * Copies a record, or the value at `path` in it, up to 16 MiB, with `record.get` and `full`.
   * Call it inside the user's click: the write to the clipboard starts before the answer is there.
   * `value`: a string as its decoded text without quotes, everything else as it is in the file.
   * `json`: always as it is in the file. A broken record is copied as its text.
   * Tells the server's message when it refuses. Never rejects.
   */
  async copyValue(id: RecordId, path: ValuePath, as: 'value' | 'json'): Promise<void> {
    const { place } = this;
    if (!place) return;
    const fields = {
      file: place.file.info.id,
      container: place.path,
      record: id,
      ...(path.length > 0 && { path }),
      full: true,
    };
    let refused: RequestError | null = null;
    const text = this.client.request('record.get', fields).then(
      (answer) => {
        const inFile = 'text' in answer ? answer.text : ''; // `full` never gives an outline
        return as === 'value' && answer.valid !== false ? decoded(inFile) : inFile;
      },
      (error) => {
        refused = asError(error);
        throw refused;
      },
    );
    try {
      await write(text);
      await text; // a clipboard may say yes although there is no text
      this.tell('Copied');
    } catch {
      if (refused) this.#tellError(refused);
      else this.tell(COPY_REFUSED);
    }
  }
}

/** A string without its quotes and escapes; any other value as it is. */
function decoded(json: string): string {
  if (!json.trimStart().startsWith('"')) return json;
  try {
    return JSON.parse(json) as string;
  } catch {
    return json;
  }
}

/**
 * Writes a text that is still to come. Safari allows a write only inside the click,
 * so it starts at once, with a promise.
 */
async function write(text: Promise<string>): Promise<void> {
  try {
    const blob = text.then((ready) => new Blob([ready], { type: 'text/plain' }));
    blob.catch(nothing); // told through `text`
    await navigator.clipboard.write([new ClipboardItem({ 'text/plain': blob })]);
  } catch {
    // This browser takes no promise there, or it refuses, and then it does so again.
    await navigator.clipboard.writeText(await text);
  }
}

/** The name of a record in the breadcrumb. */
function labelOf({ key, number, estimate }: ViewRecord): string {
  if (key !== undefined) return key;
  if (number !== null) return `record ${formatCount(number)}`;
  return estimate === undefined ? 'record' : `record ≈${formatCount(estimate)}`;
}
