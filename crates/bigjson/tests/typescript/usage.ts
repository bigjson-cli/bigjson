// Checks what the generated protocol types promise to the UI. This file is only
// compiled, never run. A line after `@ts-expect-error` must be an error: if it
// is none, the compiler complains about the comment.
import type {
  AnswerMessage,
  Answers,
  ClientRequest,
  ContainerIndexes,
  ExportAnswer,
  ExportFormat,
  FileId,
  HelloAnswer,
  Highlight,
  MissingFile,
  MissingValue,
  OpenSession,
  RequestMessage,
  ServerEvent,
  SessionCheck,
  SessionId,
  SessionStage,
  Stage,
  StageChange,
  SearchIn,
  StageFilter,
  StageId,
  StagesAnswer,
  TextRange,
  ViewCount,
  ViewWindowAnswer,
} from '../../../../web/src/protocol/index.ts';

// ---- What a client can build from the types, without a list of names.

type Op = ClientRequest['op'];
// `T extends unknown` keeps the members of a union apart, which `Omit` alone does not.
type WithoutOp<T> = T extends unknown ? Omit<T, 'op'> : never;
type Fields<O extends Op> = WithoutOp<Extract<ClientRequest, { op: O }>>;
type EventName = ServerEvent['ev'];
type EventOf<E extends EventName> = Extract<ServerEvent, { ev: E }>;
type ServerMessage = ServerEvent | AnswerMessage<Answers[Op]>;

declare function call<O extends Op>(op: O, fields: Fields<O>): Promise<Answers[O]>;
declare function on<E extends EventName>(ev: E, run: (event: EventOf<E>) => void): void;
declare function send(message: RequestMessage): void;

// Every request has an answer, and every answer a request.
type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false;
export const everyRequestHasAnAnswer: Same<Op, keyof Answers> = true;

// ---- Requests.

send({ id: 7, op: 'view.window', view: 3, from: { id: '8421376' }, dir: 1, count: 200, inclusive: true });
send({ id: 8, op: 'hello' });
send({ id: 9, op: 'prefs.set', key: 'theme', value: 'dark' });
send({ id: 10, op: 'prefs.set', key: 'historyUse', value: 'a = 1' });
send({ id: 11, op: 'prefs.set', key: 'historyStar', value: { text: 'a = 1', starred: true } });
send({ id: 12, op: 'prefs.set', key: 'historyClear', value: {} });
send({ id: 14, op: 'prefs.set', key: 'queryUse', value: '$.map(r => r.id)' });
send({ id: 15, op: 'prefs.set', key: 'queryStar', value: { text: '$.map(r => r.id)', starred: true } });
send({ id: 16, op: 'prefs.set', key: 'queryClear', value: {} });

send({ id: 13, op: 'session.open', session: null });

send({ id: 17, op: 'stages.change', file: 1, container: [], change: { kind: 'delete', stage: 1 } });
send({ id: 18, op: 'file.close', file: 1 });
send({ id: 19, op: 'file.close', file: 1, drop: 4 });
send({ id: 20, op: 'save', file: 1, force: true });

// @ts-expect-error a stage is deleted by its id
send({ id: 1, op: 'stages.change', file: 1, container: [], change: { kind: 'delete' } });
// @ts-expect-error there is no such change
send({ id: 1, op: 'stages.change', file: 1, container: [], change: { kind: 'move', stage: 1 } });
// @ts-expect-error `view` is missing
send({ id: 1, op: 'view.close' });
// @ts-expect-error `file` belongs to another request
send({ id: 1, op: 'view.close', view: 3, file: 1 });
// @ts-expect-error there is no such request
send({ id: 1, op: 'view.explode', view: 3 });
// @ts-expect-error `dir` is 1 or -1
send({ id: 1, op: 'view.window', view: 3, from: { id: '0' }, dir: 0, count: 9, inclusive: true });
// @ts-expect-error `inclusive` is missing
send({ id: 1, op: 'view.window', view: 3, from: { id: '0' }, dir: 1, count: 9 });
// @ts-expect-error a record id is text
send({ id: 1, op: 'record.get', file: 1, container: [], record: 0 });
// @ts-expect-error `spec` may be null, but not absent
send({ id: 1, op: 'view.open', file: 1, container: [] });
// @ts-expect-error the history changes in steps, not as a whole
send({ id: 1, op: 'prefs.set', key: 'history', value: [] });
// @ts-expect-error nor does that of queries
send({ id: 1, op: 'prefs.set', key: 'queries', value: [] });
// @ts-expect-error the text of a value, so that a number keeps its digits
send({ id: 1, op: 'export', view: 3, format: 'json', missing: { value: 1 } });
// @ts-expect-error a preview is written nowhere
send({ id: 1, op: 'export.preview', view: 3, format: 'json', path: '/tmp/a.json' });
// @ts-expect-error the theme is not a flag
send({ id: 1, op: 'prefs.set', key: 'theme', value: true });
// @ts-expect-error `session` may be null, but not absent
send({ id: 1, op: 'session.open' });
// @ts-expect-error there are no such files to start with
send({ id: 1, op: 'session.create', name: 'a', files: 'some' });

// ---- Answers.

export async function answers(): Promise<void> {
  const hello: HelloAnswer = await call('hello', {});
  const size: number | undefined = hello.files[0]?.size;
  const window: ViewWindowAnswer = await call('view.window', {
    view: 3, from: { fraction: 0.5 }, dir: -1, count: 9, inclusive: false, whole: true,
  });
  const id: string | undefined = window.records[0]?.id;

  const fault: number | undefined = window.syntaxError?.offset;
  // @ts-expect-error the size of a record may be `null`
  const bytes: number | undefined = window.records[0]?.bytes;

  // @ts-expect-error the answer to `prefs.get` is not that to `hello`
  const wrong: HelloAnswer = await call('prefs.get', {});
  // @ts-expect-error an answer without fields has no `version`
  (await call('view.close', { view: 3 })).version;
  // @ts-expect-error `view.close` needs `view`
  await call('view.close', { file: 1 });
  await call('prefs.set', { key: 'wrap', value: true });
  // @ts-expect-error the theme is not a flag
  await call('prefs.set', { key: 'theme', value: true });

  const record = await call('record.get', { file: 1, container: [], record: '0' });
  const facts: [number, boolean | null] = [record.bytes, record.valid];
  if ('text' in record) record.text.slice(0, 1);
  else record.outline.parts.map((part) => (typeof part === 'string' ? part : part.path));

  // Absent when there is nothing to mark.
  const { view } = await call('view.open', { file: 1, container: [], spec: { mode: 'filter', text: 'a = 1' } });
  const marks: Highlight[] = view.highlights ?? [];
  const texts = marks.map((mark) => (mark.kind === 'text' ? [mark.text, mark.ignoreCase] : [mark.pattern, mark.flags]));
  // @ts-expect-error a pattern has flags, and no `ignoreCase`
  marks.push({ kind: 'pattern', pattern: 'a+', ignoreCase: true });

  const profile = await call('profile.get', { file: 1, container: [] });
  const partly: boolean = profile.partly ?? false;
  const estimated: boolean | undefined = profile.fields[0]?.numbers?.estimated;

  // Absent when an index covers every field, or none can.
  const unindexed: string[] = view.unindexed ?? [];
  // Absent when there are none.
  const indexes: number | undefined = hello.files[0]?.indexes;

  void [texts, partly, estimated, unindexed, indexes];
  void [size, id, fault, bytes, wrong, facts, window.records[0]?.at.toFixed()];
}

export async function sessions(): Promise<void> {
  const { folder, sessions } = await call('session.list', {});
  const first = sessions[0];
  const used: Date | undefined = first && new Date(first.usedAt);
  const isFree: boolean = first?.state === 'free';

  const opened: OpenSession | null = (await call('session.open', { session: 'a-12345678', force: true })).session;
  const made: OpenSession | null = (await call('session.create', { name: 'a', files: 'current' })).session;
  await call('session.rename', { session: 'a-12345678', name: 'b' });
  const copy: SessionId = (await call('session.duplicate', { session: 'a-12345678', name: 'b' })).id;
  await call('session.delete', { session: copy });
  await call('session.save', { view: { active: null, places: [] } });
  await call('session.save', {
    session: 'a-12345678',
    view: {
      active: '/data/a.jsonl',
      places: [
        { file: '/data/a.jsonl', container: [], filter: 'a = 1', anchor: { id: '0', line: 0, px: 0 }, fraction: 0 },
        { file: '/data/b.json', container: ['0', 'orders'], query: '$.map(r => r.id)', fraction: 0.5 },
      ],
    },
  });
  await call('session.mend', { files: ['/data/a.jsonl'], how: 'move', path: '/archive/a.jsonl' });

  const hello: HelloAnswer = await call('hello', {});
  const session: OpenSession | undefined = hello.session;
  const missing: MissingFile | undefined = session?.missing[0];
  const isHeld: boolean = missing?.why === 'held' || missing?.why === 'not_found';
  const changed: string | undefined = session?.changed?.[0];
  // @ts-expect-error there is no such reason
  const isLost: boolean = missing?.why === 'lost';

  void [folder, used, isFree, opened?.folder, made?.view.active, isHeld, isLost, changed];
}

export async function queries(): Promise<void> {
  const format: ExportFormat = 'csv';
  const missing: MissingValue = { value: 'null' };
  const query = '$.map(r => ({id: r.id}))';
  const plain: ExportAnswer = await call('export', { view: 3, format: 'jsonl' });
  const made = await call('export', {
    ...{ view: 3, format, query, missing, guard: false, excel: true },
    ...{ path: '/tmp/a.csv', overwrite: true },
  });
  const failed: number = plain.failed;
  const first: number | undefined = made.firstFailed;

  const preview = await call('export.preview', { view: 3, format: 'tsv', query, missing: 'omit', guard: true });
  const text: string = preview.text;
  const counts: number[] = [preview.outputs, preview.looked, preview.skipped, preview.failed];
  const isUp: boolean = preview.end === 'time';

  const editor = { file: 1, container: [], text: query, cursor: 5 };
  await call('query.analyze', editor);
  const analysis = await call('query.analyze', { ...editor, format });
  const names: number = analysis.tokens.filter((token) => token.type === 'name' || token.type === 'comment').length;
  const offers = analysis.completions.filter((offer) => offer.kind === 'method' || offer.kind === 'query');
  const message: string | undefined = analysis.error?.message;
  const columns: string[] = analysis.columns ?? [];

  const used: string | undefined = (await call('prefs.get', {})).queries[0]?.text;

  void [failed, first, text, counts, isUp, names, offers, message, columns, analysis.whole, used];
}

export async function indexes(): Promise<void> {
  const list: ContainerIndexes = await call('index.list', { file: 1, container: [] });
  await call('index.create', { file: 1, container: [], fields: ['level', 'items[].price'] });
  await call('index.rebuild', { file: 1 });
  await call('index.stop', { file: 1, container: [] });
  await call('index.delete', { file: 1, container: [], fields: ['level'] });
  // The path stands beside the state.
  const field = list.fields[0];
  const line: string | undefined = field && `${field.path} ${field.state} ${field.share} ${field.message ?? ''}`;
  const why: 'session' | 'small' | 'inside' | undefined = list.refused;

  const storage = await call('storage.get', {});
  const most: number = storage.fieldIndexesMax;
  const { freed } = await call('storage.clear', { what: 'unused' });

  void [line, why, list.records.builtAt, most, storage.sessions[0]?.recordIndexes, freed];
}

export async function stages(): Promise<void> {
  const within: StageFilter[] = [{ text: 'a = 1' }, { text: 'b = 1', rest: true }];
  await call('view.open', { file: 1, container: [], spec: { mode: 'filter', text: '', within } });

  const places: SearchIn[] = [{ path: 'stock.berlin' }, { key: 'meta' }];
  const searches: StageFilter[] = places.map((place) => ({ text: 'x', search: true, in: place }));
  await call('view.open', { file: 1, container: [], spec: { mode: 'filter', text: '', within: searches } });

  const tree: Stage[] = (await call('stages.get', { file: 1, container: [] })).stages;
  // Absent where there is nothing to say.
  const facts: [StageId | undefined, string | undefined, boolean] = [tree[0]?.parent, tree[0]?.name, tree[0]?.rest ?? false];
  const changes: StageChange[] = [
    { kind: 'add', text: 'a = 1' },
    { kind: 'add', parent: 1, text: 'a = 1', rest: true },
    { kind: 'edit', stage: 1, text: 'b = 1' },
    { kind: 'rename', stage: 1, name: 'errors' },
    { kind: 'rename', stage: 1 },
  ];
  const answers: StagesAnswer[] = [];
  for (const change of changes) answers.push(await call('stages.change', { file: 1, container: [], change }));
  const added: StageId | undefined = answers[0]?.stage;
  const text: string = (await call('stages.text', { within })).text;

  const kept: SessionStage[] = [{ id: 1, text: 'a = 1', anchor: { id: '0', line: 0, px: 0 }, fraction: 0 }];
  const place = { file: '/data/a.jsonl', container: [], fraction: 0, stages: kept, stage: 1 };
  await call('session.save', { view: { active: null, places: [place] } });

  void [facts, added, text];
}

export async function checks(): Promise<void> {
  const { schema, partly = false } = await call('schema.infer', { file: 1, container: [] });
  const within: StageFilter[] = [{ text: 'a = 1' }];
  await call('view.open', { file: 1, container: [], spec: { mode: 'schema', schema, show: 'violations', within } });

  const least: SessionCheck = { show: 'matches' };
  const own: SessionCheck = { on: true, schema: '{}', show: 'violations', kind: 'a · type' };
  const place = { file: '/data/a.jsonl', container: [], fraction: 0 };
  const places = [least, own].map((check) => ({ ...place, check }));
  await call('session.save', { view: { active: null, places } });

  void [partly];
}

// ---- Events, and telling them from answers.

on('session.updated', (event) => event.session?.name);
on('index.updated', (event) => event.fields.map((field) => field.state));
on('stages.updated', (event) => event.stages.map((stage) => stage.id));
on('view.count', (event) => {
  const count: ViewCount = event;
  const fromIndex: number = event.fromIndex ?? 0;
  void fromIndex;
  // @ts-expect-error `share` is a field of `view.count`, `file` is not
  void [count.share, event.file];
});
on('files.updated', (event) => event.files.map((file) => file.name));
on('index.progress', (event) => {
  const size: number | undefined = event.size;
  // @ts-expect-error the size may be absent
  void [size, event.size.toFixed()];
});
on('error', (event) => {
  const span: TextRange | undefined = event.span;
  const link: number | undefined = event.link;
  void [span?.start, span?.end, link, event.code === 'query', event.code === 'stage_refused'];
});
// @ts-expect-error there is no such event
on('view.explode', () => {});

export function receive(message: ServerMessage): number | FileId | undefined {
  if (!('ev' in message)) return message.re;
  if (message.ev === 'error') return message.re;
  if (message.ev === 'view.records') return message.records.length;
  return message.ev === 'file.changed' ? message.file : undefined;
}
