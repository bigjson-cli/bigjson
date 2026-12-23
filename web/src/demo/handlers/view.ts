import type { ContainerPath, ViewRecord, WindowFrom } from '../../protocol/index.ts';
import { type Container, type DemoRecord, textToSend } from '../containers.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { LIMITS, WINDOW_TEXT_BYTES } from '../limits.ts';
import { utf8Length } from '../text.ts';

export default {
  'view.open': ({ file: id, container: path, spec }, { server, tab }) => {
    const file = server.file(id);
    const container = follow(file.root, path);
    if (spec !== null)
      throw new Refusal('internal', 'The demo server has no filter and no schema check yet.');
    const view = { id: server.nextViewId(), file, container };
    tab.views.set(view.id, view);
    const { kind, count, start, end } = container;
    return { view: { id: view.id, kind, records: count, start, end } };
  },

  'view.window': ({ view: id, from, dir, count, inclusive, whole = false }, { tab }) => {
    const { file, container } = tab.view(id);
    if (dir !== 1 && dir !== -1) throw new Refusal('bad_request', '`dir` must be 1 or -1.');
    if (!Number.isInteger(count) || count < 0) {
      throw new Refusal('bad_request', '`count` must be a whole number.');
    }
    const most = Math.min(count, LIMITS.windowRecords);
    const isInside = (index: number) => index >= 0 && index < container.count;

    const records: ViewRecord[] = [];
    let textBytes = 0;
    let index = placeOf(container, from) + (inclusive ? 0 : dir);
    for (; isInside(index) && records.length < most; index += dir) {
      const record = toSend(container.record(index), index, whole);
      textBytes += utf8Length(record.text);
      if (textBytes > WINDOW_TEXT_BYTES && records.length > 0) break;
      records.push(record);
    }
    if (dir < 0) records.reverse();
    // Without a spec no record is tested.
    return { rev: file.rev, records, end: isInside(index) ? null : 'end', checked: 0 };
  },

  'view.close': ({ view }, { tab }) => {
    tab.view(view);
    tab.views.delete(view);
    return {};
  },
} satisfies Handlers;

/** The container that a path leads to. */
function follow(root: Container, path: ContainerPath): Container {
  let container = root;
  path.forEach((step, depth) => {
    const index = depth === 0 ? indexOfId(container, step) : indexOfStep(container, step);
    const inside = index === null ? null : container.record(index).inside();
    if (!inside) throw new Refusal('container_gone', 'This list or object is no longer there.');
    container = inside;
  });
  return container;
}

/** The position of the record with an id, or `null`. */
function indexOfId(container: Container, id: string | number): number | null {
  if (typeof id !== 'string' || !/^\d+$/.test(id)) return null;
  const index = container.indexFrom(Number(id));
  return index < container.count && container.record(index).id === id ? index : null;
}

/** The position of an item, or of the last member with a name, or `null`. */
function indexOfStep(container: Container, step: string | number): number | null {
  if (container.kind === 'list') {
    return typeof step === 'number' && Number.isInteger(step) && step >= 0 && step < container.count
      ? step
      : null;
  }
  for (let index = container.count - 1; index >= 0; index--) {
    if (container.record(index).key === step) return index;
  }
  return null;
}

/** The position of the record that `from` names. */
function placeOf(container: Container, from: WindowFrom): number {
  const last = Math.max(0, container.count - 1);
  if ('id' in from) {
    const index = indexOfId(container, from.id);
    if (index === null) throw new Refusal('bad_id', 'This record is no longer there.');
    return index;
  }
  if ('fraction' in from) {
    const { fraction } = from;
    if (typeof fraction !== 'number') throw new Refusal('bad_request', '`fraction` must be a number.');
    // As `Extent::at` in the core. Rounded down: a fraction worked out from the
    // `at` of a record can come out a little too low or too high, and must still
    // lead back to that record.
    const share = Math.min(1, Math.max(0, fraction));
    const offset = container.start + Math.floor(share * (container.end - container.start));
    return Math.min(last, container.indexFrom(offset));
  }
  if (!Number.isInteger(from.number)) throw new Refusal('bad_request', '`number` must be a whole number.');
  return Math.min(last, Math.max(0, from.number - 1));
}

function toSend(record: DemoRecord, index: number, whole: boolean): ViewRecord {
  const { id, at, bytes, key, valid, reason } = record;
  const { text, cut } = textToSend(record, whole);
  return {
    id,
    at,
    number: index + 1,
    ...(key !== undefined && { key }),
    bytes,
    valid,
    ...(reason !== undefined && { reason }),
    text,
    ...(cut && { cut }),
  };
}
