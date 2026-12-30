// Gives the sample records places in files. The files do not exist, so their
// byte offsets are made up, but they fit together as those of a real file do.
//
// A long list is cut into blocks of 64 records. Every block has the same fixed
// number of bytes, so the block of any offset or record number is one division.
// Inside a block each record takes the bytes of its text, and the bytes that are
// left over are blanks, shared out among the records:
//
// - In a JSONL file they stand at the end of the line. JSON allows that, and
//   they are part of the record's text. A broken line gets none.
// - In an array they stand between the items, so they are part of no record.
//
// So in a JSONL file `at + bytes + 1` of a record is the `at` of the next one.

import type { RecordId, ViewKind } from '../protocol/index.ts';
import type { SampleFile, SampleList, SampleMember, SampleRecord } from './data.ts';
import { DRAW_CHECK_BYTES, LIMITS, ONE_LINE_BYTES, TESTED_BYTES } from './limits.ts';
import { childrenOf, cutToBytes, nameOf, utf8Length, withoutSpace } from './text.ts';

/** A record with its place in the file. */
export interface DemoRecord {
  id: RecordId;
  /** Offset of the record's first byte; for a member, of its name. */
  at: number;
  /** Size of the text; for a member, of its value. */
  bytes: number;
  /** The member's name, unescaped. */
  key?: string;
  /** `null` when the record is too large to be checked just to draw it. */
  valid: boolean | null;
  /** Why the record is broken. */
  reason?: string;
  /** The text as it is in the file. Of a long list in a document only its start: see `wholeText`. */
  text: string;
  /** All of the text, when `text` is its start. */
  whole?: () => string;
  /** The record's value as a container; `null` if it is no array or object. */
  inside: () => Container | null;
}

/** A list of records at known places in a file. */
export interface Container {
  kind: ViewKind;
  /** How its records stand in the file. Absent: it lies inside of a record. */
  form?: Form;
  /** Offset of the container's first byte. */
  start: number;
  /** Offset after its last byte. */
  end: number;
  count: number;
  /** The record at a position from 0 to `count` - 1. */
  record: (index: number) => DemoRecord;
  /** The position of the first record that starts at `offset` or later; `count` if there is none. */
  indexFrom: (offset: number) => number;
}

/** Lines of a file, items of a long array, or members of the object that a document is. */
export type Form = 'lines' | 'array' | 'object';

/**
 * The bytes of a container beside its records: before the first one; that follow each at least,
 * such as a line end, or `,`, a line end and four blanks; and behind the last one at least.
 */
export const FORMS: Record<Form, { first: number; gap: number; tail: number }> = {
  lines: { first: 0, gap: 1, tail: 1 },
  array: { first: 6, gap: 6, tail: 1 },
  object: { first: 4, gap: 4, tail: 2 },
};

const BLOCK_RECORDS = 64;
const KEPT_BLOCKS = 256;

// ------------------------------------------------------------------ whole files

export interface FileLayout {
  /** Size of the file. */
  size: number;
  root: Container;
}

/** The places of all records of a sample file. */
export function layOut(file: SampleFile): FileLayout {
  if (Array.isArray(file.content)) return document(file.content);
  const root = longList(file.content, 0, 'lines');
  return { size: root.end, root };
}

/** A document whose root is an object. Its members stand on lines of their own. */
function document(members: SampleMember[]): FileLayout {
  const records: DemoRecord[] = [];
  let offset = 2; // after `{` and a line end
  for (const { key, value } of members) {
    const at = offset + 2; // two blanks
    const valueAt = at + utf8Length(memberName(key));
    const record =
      typeof value === 'string'
        ? smallRecord(value, at, valueAt, key)
        : listRecordOf(longList(value, valueAt, 'array'), at, key);
    records.push(record);
    offset = valueAt + record.bytes + 2; // a comma, or nothing after the last, and a line end
  }
  // The last member has no comma, so `}` stands at `offset` - 1. A line end follows.
  return { size: offset + 1, root: { ...shortList(records, 'object', 0, offset), form: 'object' } };
}

/** What stands before the value of a member of a document. */
export const memberName = (key: string | undefined): string =>
  key === undefined ? '' : `${JSON.stringify(key)}: `;

/** The member that a long list is, in a document. */
export function listRecordOf(list: Container, at: number, key: string | undefined): DemoRecord {
  const bytes = list.end - list.start;
  return {
    ...{ id: String(at), at, bytes },
    ...(key !== undefined && { key }),
    valid: bytes > DRAW_CHECK_BYTES ? null : true,
    text: startOf(list, BLOCK_RECORDS),
    whole: () => {
      const text = startOf(list, list.count);
      return `${text}${' '.repeat(bytes - 1 - utf8Length(text))}]`;
    },
    inside: () => list,
  };
}

// ---------------------------------------------------------------- long lists

function longList(list: SampleList, start: number, form: 'lines' | 'array'): Container {
  const { count } = list;
  if (count === 0) {
    const record = (): DemoRecord => {
      throw new Error('a list without records'); // not a text: a fault of the demo
    };
    const nothing = { count, record, indexFrom: () => 0 };
    return { kind: 'list', form, start, end: form === 'lines' ? start : start + 2, ...nothing };
  }
  const blockBytes = Math.round(list.recordBytes * BLOCK_RECORDS);
  const first = start + FORMS[form].first;
  const blockStart = (block: number) => first + block * blockBytes;
  const lastBlock = Math.floor((count - 1) / BLOCK_RECORDS);
  const lastBlockRecords = count - lastBlock * BLOCK_RECORDS;
  const recordsEnd = blockStart(lastBlock) + Math.round((blockBytes * lastBlockRecords) / BLOCK_RECORDS);
  const kept = new Map<number, DemoRecord[]>();

  function makeBlock(block: number): DemoRecord[] {
    const isLast = block === lastBlock;
    const samples = Array.from({ length: isLast ? lastBlockRecords : BLOCK_RECORDS }, (_, i) =>
      list.make(block * BLOCK_RECORDS + i),
    );
    const sizes = samples.map((sample) => utf8Length(sample.text));
    const used = sizes.reduce((sum, size) => sum + size + FORMS[form].gap, 0);
    const spare = (isLast ? recordsEnd : blockStart(block + 1)) - blockStart(block) - used;
    if (spare < 0) throw new Error(`block ${block} needs ${-spare} more bytes`);
    const takers = form === 'lines' ? samples.filter((sample) => sample.valid).length : samples.length;
    let taken = 0;
    let offset = blockStart(block);
    return samples.map((sample, i) => {
      let blanks = 0;
      if (form === 'array' || sample.valid) {
        blanks = Math.floor(spare / takers) + (taken < spare % takers ? 1 : 0);
        taken += 1;
      }
      const size = sizes[i] as number;
      const record = listRecord(sample, size, offset, form === 'lines' ? blanks : 0);
      offset += size + blanks + FORMS[form].gap;
      return record;
    });
  }

  function blockAt(block: number): DemoRecord[] {
    let records = kept.get(block);
    if (!records) {
      records = makeBlock(block);
      if (kept.size >= KEPT_BLOCKS) kept.clear();
      kept.set(block, records);
    }
    return records;
  }

  return {
    kind: 'list',
    form,
    start,
    end: form === 'lines' ? recordsEnd : recordsEnd + 1, // `]`
    count,
    record: (index) => blockAt(Math.floor(index / BLOCK_RECORDS))[index % BLOCK_RECORDS] as DemoRecord,
    indexFrom: (offset) => {
      const block = Math.floor((offset - first) / blockBytes);
      if (block < 0) return 0;
      if (block > lastBlock) return count;
      const inBlock = blockAt(block).findIndex((record) => record.at >= offset);
      return inBlock < 0 ? Math.min(count, (block + 1) * BLOCK_RECORDS) : block * BLOCK_RECORDS + inBlock;
    },
  };
}

/** `size`: the bytes of its text. To measure them again would double the time of a large file. */
function listRecord(sample: SampleRecord, size: number, at: number, blanks: number): DemoRecord {
  const record = measuredRecord(sample.text + ' '.repeat(blanks), size + blanks, at, at);
  if (sample.valid) return record;
  return { ...record, valid: false, reason: sample.reason, inside: () => null };
}

/** The whole texts that were made. They are large, so they go when their record does. */
const wholeTexts = new WeakMap<DemoRecord, string>();

/** The text of a record as filters and queries read it. `null`: it is too large for them. */
export function wholeText(record: DemoRecord): string | null {
  if (record.bytes > TESTED_BYTES) return null;
  if (!record.whole) return record.text;
  let text = wholeTexts.get(record);
  if (text === undefined) {
    text = record.whole();
    wholeTexts.set(record, text);
  }
  return text;
}

/** The start of a long array. Without a line end when nothing of the file is left in it. */
export function openingOf(list: Container): string {
  return list.count > 0 && list.record(0).at > list.start + 1 ? '[\n    ' : '[';
}

/** The first records of a long array, as they are in the file. */
function startOf(list: Container, most: number): string {
  let text = openingOf(list);
  let end = list.start + 6;
  for (let i = 0; i < Math.min(list.count, most); i++) {
    const record = list.record(i);
    if (i > 0) text += `,${' '.repeat(record.at - end - 6)}\n    `;
    text += record.text;
    end = record.at + record.bytes;
  }
  return text;
}

/** The same of a list whose places nobody has worked out. */
export function startOfList(texts: Iterable<string>): string {
  let text = '[';
  let count = 0;
  for (const one of texts) {
    if (count === BLOCK_RECORDS) break;
    text += `${count > 0 ? ',' : ''}\n    ${one}`;
    count += 1;
  }
  return text;
}

// --------------------------------------------------- values that fit in memory

/** A record of the file whose text is another one now. */
export function recordOf(one: { text: string; at: number; key?: string | undefined }): DemoRecord {
  const { text, at, key } = one;
  return smallRecord(text, at, at + utf8Length(memberName(key)), key);
}

const smallRecord = (text: string, at: number, valueAt: number, key?: string): DemoRecord =>
  measuredRecord(text, utf8Length(text), at, valueAt, key);

function measuredRecord(text: string, bytes: number, at: number, valueAt: number, key?: string): DemoRecord {
  return {
    id: String(at),
    at,
    bytes,
    ...(key !== undefined && { key }),
    valid: true,
    text,
    inside: () => valueContainer(text, valueAt),
  };
}

/** The items or members of a value whose text starts at `valueAt` in the file. */
function valueContainer(text: string, valueAt: number): Container | null {
  const children = childrenOf(text);
  if (!children) return null;
  let index = 0;
  let offset = valueAt;
  const offsetOf = (to: number) => {
    offset += utf8Length(text.slice(index, to));
    index = to;
    return offset;
  };
  const records = children.map((child) => {
    const at = offsetOf(child.start);
    const childAt = offsetOf(child.valueStart);
    const key = child.name === undefined ? undefined : nameOf(child.name);
    return smallRecord(text.slice(child.valueStart, child.end), at, childAt, key);
  });
  const value = text.trimEnd();
  return shortList(records, value.endsWith('}') ? 'object' : 'list', valueAt, valueAt + utf8Length(value));
}

function shortList(records: DemoRecord[], kind: ViewKind, start: number, end: number): Container {
  return {
    kind,
    start,
    end,
    count: records.length,
    record: (index) => records[index] as DemoRecord,
    indexFrom: (offset) => {
      const index = records.findIndex((record) => record.at >= offset);
      return index < 0 ? records.length : index;
    },
  };
}

// ----------------------------------------------------------------- what is sent

/** The text of a record in a window, and whether it was cut. */
export function textToSend(record: DemoRecord, whole: boolean): { text: string; cut: boolean } {
  const isLarge = record.bytes > LIMITS.openWhole;
  // Of a long list the text is only the start.
  const all = isLarge ? record.text : (wholeText(record) ?? record.text);
  if (whole && !isLarge) return { text: all, cut: false };
  // In a broken line nobody can say what is outside the strings: it stays as it is.
  const line = record.valid === false ? all : withoutSpace(all);
  const text = cutToBytes(line, ONE_LINE_BYTES);
  return { text, cut: isLarge || text.length < line.length };
}
