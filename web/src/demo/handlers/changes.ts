import type { BulkAction, Change } from '../../protocol/index.ts';
import { type Handlers, Refusal } from '../handler.ts';

type Check = (value: unknown) => boolean;
const isText: Check = (value) => typeof value === 'string';
const isIndex: Check = (value) => Number.isInteger(value) && (value as number) >= 0;
const isPath: Check = (value) =>
  Array.isArray(value) && value.every((step) => typeof step === 'string' || isIndex(step));
const isAbsentOr =
  (check: Check): Check =>
  (value) =>
    value === undefined || value === null || check(value);
const record = { container: isPath, id: isText };

const CHANGES: { [K in Change['kind']]: Record<string, Check> } = {
  set: { ...record, path: isPath, text: isText },
  rename: { ...record, path: isPath, to: isText, nth: isAbsentOr(isIndex) },
  replace: { ...record, text: isText },
  insert: { container: isPath, after: (value) => value === null || isText(value), text: isText },
  duplicate: record,
  delete: record,
  bulk: { view: isIndex, action: () => true },
};
const ACTIONS: { [K in BulkAction['op']]: Record<string, Check> } = {
  set: { path: isText, text: isText },
  remove: { path: isText },
  rename: { path: isText, to: isText },
  delete: {},
};

/** The program reads no message in which a field is missing or of another kind. */
function check(all: Record<string, Record<string, Check>>, name: string, given: unknown): void {
  const value = (given ?? {}) as Record<string, unknown>;
  const kind = value[name];
  const fields = typeof kind === 'string' && Object.hasOwn(all, kind) ? all[kind] : undefined;
  const wrong = fields ? Object.keys(fields).find((field) => !fields[field]?.(value[field])) : name;
  // not a text: only a page with a fault sends this
  if (wrong !== undefined) throw new Refusal('bad_request', `The message cannot be read: \`${wrong}\``);
}

function checkPath(path: unknown, name: string): void {
  // not a text: only a page with a fault sends this
  if (!isPath(path)) throw new Refusal('bad_request', `The message cannot be read: \`${name}\``);
}

export default {
  'change.add': ({ file: id, change, rev }, { server, tab, afterAnswer }) => {
    check(CHANGES, 'kind', change);
    if (change.kind === 'bulk') check(ACTIONS, 'op', change.action);
    const file = server.file(id);
    server.pending.checkSeen(file, rev);
    const view = change.kind === 'bulk' ? tab.view(change.view) : null;
    const { answer, tell } = server.pending.add(file, change, view);
    afterAnswer(tell);
    return answer;
  },

  'change.undo': ({ file }, { server, afterAnswer }) => {
    afterAnswer(server.pending.step(server.file(file), 'undo'));
    return {};
  },

  'change.redo': ({ file }, { server, afterAnswer }) => {
    afterAnswer(server.pending.step(server.file(file), 'redo'));
    return {};
  },

  'change.discard': ({ file }, { server, afterAnswer }) => {
    afterAnswer(server.pending.step(server.file(file), 'discard'));
    return {};
  },

  'change.revert': ({ file, seq, rev }, { server, afterAnswer }) => {
    server.pending.checkSeen(server.file(file), rev);
    afterAnswer(server.pending.step(server.file(file), { revert: seq }));
    return {};
  },

  'change.list': ({ file, before }, { server }) => server.pending.list(server.file(file), before),

  // As an export: nothing is written in truth.
  'changes.export': ({ file }, { server }) => {
    server.file(file);
    return { download: 'demo' };
  },

  'container.find': ({ file, container, record, path, rev }, { server }) => {
    checkPath(container, 'container');
    checkPath(path, 'path');
    server.pending.checkSeen(server.file(file), rev);
    return { container: server.pending.find(server.file(file), container, record, path) };
  },

  // A newer one ends the older ones of its tab: `DemoTab.receive`.
  'bulk.preview': ({ view, action }, { server, tab }) => {
    check(ACTIONS, 'op', action);
    return server.pending.preview(tab.view(view), action);
  },
} satisfies Handlers;
