// Checks what the generated protocol types promise to the UI. This file is only
// compiled, never run. A line after `@ts-expect-error` must be an error: if it
// is none, the compiler complains about the comment.
import type {
  AnswerMessage,
  Answers,
  ClientRequest,
  FileId,
  HelloAnswer,
  Highlight,
  RequestMessage,
  ServerEvent,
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
// @ts-expect-error the theme is not a flag
send({ id: 1, op: 'prefs.set', key: 'theme', value: true });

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

  void [texts, partly, estimated];
  void [size, id, fault, bytes, wrong, facts, window.records[0]?.at.toFixed()];
}

// ---- Events, and telling them from answers.

on('view.count', (event) => {
  const count: ViewCount = event;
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
  void [span?.start, span?.end];
});
// @ts-expect-error there is no such event
on('view.explode', () => {});

export function receive(message: ServerMessage): number | FileId | undefined {
  if (!('ev' in message)) return message.re;
  if (message.ev === 'error') return message.re;
  if (message.ev === 'view.records') return message.records.length;
  return message.ev === 'file.changed' ? message.file : undefined;
}
