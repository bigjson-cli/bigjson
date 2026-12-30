// Records as they look with their pending changes (design spec, section 10).
//
// A `Unit` is a list whose records are worked out one by one: the file itself, or a list in a
// document that is too long to be a text. A record is folded from its text in the file and
// its changes, in the order of `seq`, whenever somebody asks for it.
//
// A container inside a record has the names and positions of the file, and a value path those
// of now. So a record keeps the splices that lead from the one text to the other.
import type { ContainerPath, RecordId, ValuePath } from '../protocol/index.ts';
import * as files from '../texts/files.ts';
import {
  type Container,
  type DemoRecord,
  listRecordOf,
  memberName,
  recordOf,
  startOfList,
  wholeText,
} from './containers.ts';
import { type Act, act, applied, nameText, type Splice, takenOut, valueIn } from './edits.ts';
import { Refusal } from './handler.ts';
import { indexOfId, indexOfStep } from './handlers/view.ts';
import { drained, type Layered, layered } from './layered.ts';
import { CHANGED_PATHS } from './limits.ts';
import type { Step } from './query.ts';
import { type Child, childrenOf, nameOf, utf8Length, wellFormed } from './text.ts';

/** A record in its container: its position in the file, or the id of a new one. */
export type Key = number | RecordId;

/** A record as it looks now. */
export interface DemoRow {
  id: RecordId;
  key: Key;
  record: DemoRecord;
  /** Absent: it is as in the file. */
  state?: 'edited' | 'inserted' | 'deleted';
  /** The ways to what was changed. An empty one: all of it. */
  changed: readonly ValuePath[];
}

// ------------------------------------------------------------- a set of records

const BLOCK = 4_096;

/** Records of one container. The files of the demo are long, so only what is in it takes room. */
export class KeySet {
  readonly #blocks = new Map<number, Uint8Array>();
  readonly news = new Set<RecordId>();
  size = 0;

  add(key: Key): void {
    if (this.has(key)) return;
    this.size += 1;
    if (typeof key === 'string') {
      this.news.add(key);
      return;
    }
    const at = Math.floor(key / BLOCK);
    let block = this.#blocks.get(at);
    if (!block) {
      block = new Uint8Array(BLOCK / 8);
      this.#blocks.set(at, block);
    }
    const byte = (key % BLOCK) >> 3;
    block[byte] = (block[byte] ?? 0) | (1 << (key % 8));
  }

  has(key: Key): boolean {
    if (typeof key === 'string') return this.news.has(key);
    const byte = this.#blocks.get(Math.floor(key / BLOCK))?.[(key % BLOCK) >> 3] ?? 0;
    return (byte & (1 << (key % 8))) !== 0;
  }

  /** The positions, from the first one on. */
  *positions(): Generator<number, void> {
    for (const at of [...this.#blocks.keys()].sort((a, b) => a - b)) {
      const block = this.#blocks.get(at) as Uint8Array;
      for (let bit = 0; bit < BLOCK; bit++) {
        if (((block[bit >> 3] ?? 0) & (1 << (bit % 8))) !== 0) yield at * BLOCK + bit;
      }
    }
  }

  /** The bytes that it takes. */
  get bytes(): number {
    return this.#blocks.size * (BLOCK / 8) + this.news.size * 24;
  }
}

/** The records that a change is about. */
export type Records = Key | KeySet;

export const isAmong = (records: Records, key: Key): boolean =>
  records instanceof KeySet ? records.has(key) : records === key;

// ---------------------------------------------------------------- what is done

/**
 * Where a value of a record comes from. A value that is set anew stays the same one, and what is
 * inside of it is new.
 */
type Origin =
  /** The place in the file at which it starts. */
  | { seq: null; at: number }
  /**
   * A change has made it, so many characters behind the start of what it put there. `place` is the
   * value whose place that took, or the object that got it as a member; `null` for a new record.
   * `took` is the value whose place it took, if it took one.
   */
  | { seq: number; key: Key | null; place: Origin | null; at: number; took: Taken | null };

/** A value whose place a text took, and the changes that had put a text there before. */
interface Taken {
  origin: Origin;
  seqs: readonly number[];
}

/**
 * Whether a text can stand for the same value as before, by what it has taken the place of. With
 * another list of changes a bulk change can put it in the place of another member with the name.
 */
function isSamePlace(before: Taken | null, now: Taken | null): boolean {
  if (!before || !now || before.origin.seq !== null) return true;
  const { origin } = now;
  return origin.seq === null ? origin.at === before.origin.at : before.seqs.includes(origin.seq);
}

/** The value that a change of one record is about. */
export interface Target {
  origin: Origin;
}

/** What a change does to a record. */
export type What =
  /** Of one record it has a target, and stays with it. Of many it reads the path in each. */
  | { do: 'act'; path: readonly Step[]; act: Act; target?: Target }
  /** New text for all of it. */
  | { do: 'replace'; text: string }
  /** The new name of a member that is a record itself. */
  | { do: 'key'; to: string }
  | { do: 'delete' };

/** A change, by the positions of the file. */
export interface Effect {
  seq: number;
  /** The list in which it is made. */
  unit: Unit;
  records: Records;
  /** A container in that record, and which of its records. */
  inner?: { place: Inner; records: Records };
  what: What | Insert;
}

/** A new record. */
export interface Insert {
  do: 'insert';
  id: RecordId;
  /**
   * All new records that there ever were at this place, in their order. One that is taken back
   * leaves its place there, so what was put in behind it stays where it is.
   */
  siblings: readonly RecordId[];
  /** The record of the file that it follows, -1 at the start. */
  anchor: number;
  text: string;
}

// ------------------------------------------------------------- texts and places

/** Where a part of the old text is after the splices. `null`: one of them has taken it. */
export function rangeNow(splices: readonly Splice[], from: number, to: number) {
  let shift = 0;
  let size = to - from;
  for (const splice of splices) {
    const more = splice.text.length - (splice.to - splice.from);
    // An empty one at the border belongs to what is around.
    if (splice.to <= from) shift += more;
    else if (splice.from >= to) break;
    else if (splice.from >= from && splice.to <= to) size += more;
    else return null;
  }
  return { from: from + shift, to: from + shift + size };
}

/** Where a place of the new text was. `null`: it came with a splice. */
function placeBefore(splices: readonly Splice[], at: number): number | null {
  let shift = 0;
  for (const { from, to, text } of splices) {
    if (from + shift > at) break;
    if (at < from + shift + text.length) return null;
    shift += text.length - (to - from);
  }
  return at - shift;
}

/**
 * Splices of a text that has splices already, as splices of the first text. One that touches
 * the text of an older one takes it over; one beside it does not.
 */
export function joined(older: readonly Splice[], newer: readonly Splice[]): Splice[] {
  let shift = 0;
  const left = older.map((splice) => {
    const start = splice.from + shift;
    shift += splice.text.length - (splice.to - splice.from);
    return { ...splice, start, end: start + splice.text.length, shift };
  });
  const done: Splice[] = [];
  // What came and went again leaves nothing.
  const give = ({ from, to, text }: Splice) => {
    if (from < to || text !== '') done.push({ from, to, text });
  };
  for (const splice of newer.toReversed()) {
    let last = left.at(-1);
    for (; last && last.start >= splice.to; last = left.at(-1)) give(left.pop() as Splice);
    let to = splice.to - (last?.shift ?? 0);
    let text = splice.text;
    let isTaken = false;
    for (; last && last.end > splice.from; last = left.at(-1)) {
      if (last.end > splice.to) {
        text += last.text.slice(splice.to - last.start);
        to = last.to;
      }
      left.pop();
      if (last.start >= splice.from) continue;
      text = last.text.slice(0, splice.from - last.start) + text;
      left.push({ ...last, to, text, end: last.start + text.length });
      isTaken = true;
      break;
    }
    if (!isTaken) give({ from: splice.from - (left.at(-1)?.shift ?? 0), to, text });
  }
  for (const splice of left.toReversed()) give(splice);
  return done.reverse();
}

const stepOf = (child: Child, at: number) => (child.name === undefined ? at : nameOf(child.name));

/** A part of a text, and a member with its name. */
interface Range {
  from: number;
  to: number;
}

/**
 * The ways to what lies at some parts of a text, as the program finds them: to the smallest value
 * that holds each part, in the order in which the values end. So an item that was put in with its
 * comma leads to its list.
 */
function pathsAt(text: string, parts: readonly Range[]): ValuePath[] {
  const paths: ValuePath[] = [];
  /** An empty one at the border belongs to what is around. */
  const holds = (value: Range, { from, to }: Range) =>
    from === to
      ? (value.from === from && value.to === to) || (value.from < from && to < value.to)
      : value.from <= from && to <= value.to;
  /** `start`: where its name begins, if it has one. */
  const visit = (start: number, value: Range, path: ValuePath, inside: readonly Range[]): void => {
    if (paths.length > CHANGED_PATHS) return;
    let left = inside;
    for (const [at, child] of (childrenOf(text.slice(value.from, value.to)) ?? []).entries()) {
      if (left.length === 0) break;
      const whole = { from: value.from + child.start, to: value.from + child.end };
      const own = left.filter((part) => holds(whole, part));
      if (own.length === 0) continue;
      left = left.filter((part) => !holds(whole, part));
      visit(
        whole.from,
        { from: value.from + child.valueStart, to: whole.to },
        [...path, stepOf(child, at)],
        own,
      );
    }
    const isHere = left.some((part) => holds({ from: start, to: value.to }, part));
    const isKnown = JSON.stringify(paths.at(-1)) === JSON.stringify(path);
    if (isHere && !isKnown) paths.push(path);
  };
  if (parts.length > 0) visit(0, valueIn(text), [], parts);
  const rest = parts.length > 0 && paths.length === 0;
  return rest || paths.length > CHANGED_PATHS ? [[]] : paths;
}

/**
 * The part of a text to which a path leads, by the last member with a name. `nth`: by that one of
 * the members with the last name, from 1.
 */
export function valueAt(text: string, path: ValuePath, start = valueIn(text), nth?: number) {
  let { from, to } = start;
  for (const [depth, step] of path.entries()) {
    const value = text.slice(from, to);
    const children = childrenOf(value) ?? [];
    const isObject = value.startsWith('{');
    let child: Child | undefined;
    if (typeof step === 'number') {
      child = isObject ? undefined : children[step];
    } else if (isObject) {
      const named = children.filter(({ name }) => nameOf(name ?? '""') === wellFormed(step));
      child = nth !== undefined && depth === path.length - 1 ? named[nth - 1] : named.at(-1);
    }
    if (!child) return null;
    [from, to] = [from + child.valueStart, from + child.end];
  }
  return { from, to };
}

/** The value that starts at a place of a text, and what it is a member or an item of. `null`: none does. */
function partAt(text: string, at: number) {
  let value = valueIn(text);
  let owner: { from: number; to: number } | null = null;
  let name: { text: string; from: number; to: number } | undefined;
  while (value.from !== at) {
    owner = value;
    const { from, to } = value;
    const child = childrenOf(text.slice(from, to))?.find(
      (one) => from + one.valueStart <= at && at < from + one.end,
    );
    if (!child) return null;
    const { start, name: own } = child;
    name =
      own === undefined
        ? undefined
        : { text: nameOf(own), from: from + start, to: from + start + own.length };
    value = { from: from + child.valueStart, to: from + child.end };
  }
  return { value, owner, name };
}

/** The path to the value that starts at a place of a text. `null`: a path cannot name it. */
export function pathTo(text: string, at: number): ValuePath | null {
  let { from, to } = valueIn(text);
  const path: ValuePath = [];
  while (from !== at) {
    const start = from;
    const children = childrenOf(text.slice(from, to)) ?? [];
    const index = children.findIndex((child) => start + child.valueStart <= at && at < start + child.end);
    const child = children[index];
    if (!child) return null;
    path.push(stepOf(child, index));
    [from, to] = [start + child.valueStart, start + child.end];
  }
  // Of members with one name only the last can be named.
  return valueAt(text, path)?.from === at ? path : null;
}

/** An array or object inside a record, as it is in the file. */
export class Inner {
  readonly container: Container;
  /** The steps from the record to it. */
  readonly steps: ValuePath;
  readonly from: number;
  readonly to: number;
  /** Its places count from the start of the record. */
  readonly children: readonly Child[];
  /** The text of the record in the file. */
  readonly text: string;

  constructor(record: DemoRecord, steps: ValuePath) {
    let container = record.inside();
    for (const step of steps) {
      const index = container && indexOfStep(container, step);
      container = container && index !== null ? container.record(index).inside() : null;
    }
    const place = valueAt(record.text, steps);
    if (!container || !place) throw gone();
    this.container = container;
    this.steps = steps;
    this.text = record.text;
    ({ from: this.from, to: this.to } = place);
    const { from } = place;
    this.children = (childrenOf(record.text.slice(from, place.to)) ?? []).map((child) => ({
      ...child,
      start: child.start + from,
      valueStart: child.valueStart + from,
      end: child.end + from,
    }));
  }

  /** The white space in a list that is empty in the file. */
  get space(): string {
    return this.children.length === 0 ? this.text.slice(this.from + 1, this.to - 1) : '';
  }

  /** What stands beside the brackets in the file. It comes back with the first record of a list that has lost all. */
  get beside(): { lead: string; tail: string } {
    const [first, last] = [this.children[0], this.children.at(-1)];
    if (!first || !last) return { lead: this.space, tail: '' };
    return {
      lead: this.text.slice(this.from + 1, first.start),
      tail: this.text.slice(last.end, this.to - 1),
    };
  }

  /**
   * What stands between a new record and the one beside it: in the file, behind the record that it
   * follows, or else before that one. `anchor` -1: at the start.
   */
  separatorAt(anchor: number): string {
    const at = Math.max(0, anchor);
    const between = (one: number) => {
      const [left, right] = [this.children[one], this.children[one + 1]];
      return left && right ? this.text.slice(left.end, right.start) : null;
    };
    const [first] = this.children;
    return between(at) ?? between(at - 1) ?? `,${first ? this.text.slice(this.from + 1, first.start) : ''}`;
  }
}

export const gone = () => new Refusal('container_gone', files.listGone);

// ------------------------------------------------------------- one record, folded

/** A new record in a container inside a record. */
interface InnerNew {
  id: RecordId;
  /** Where its container starts in the file. */
  place: number;
  anchor: number;
  /** Where it stands in the text of now. */
  from: number;
  to: number;
}

/** What one change did to the text of a record. */
interface Edit {
  seq: number;
  key: Key | null;
  /** The value that it put there. `null`: it made none. */
  value: string | null;
  splices: readonly Splice[];
}

const madeBy = (what: Act): string | null => (what.do === 'set' ? what.text : null);
const shifted = (splices: readonly Splice[], by: number): Splice[] =>
  splices.map(({ from, to, text, owner }) => ({
    ...{ from: from + by, to: to + by, text },
    ...(owner !== undefined && { owner: owner + by }),
  }));
/** Whether the value took the place of another. */
const isInPlace = ({ from, to }: Splice, value: string | null) => value !== null && from < to;

/** Where the value starts in the text of a splice. One that takes the place of another has nothing before it. */
function startIn({ from, to, text }: Splice, value: string): number {
  return from < to ? 0 : Math.max(0, text.lastIndexOf(value));
}

/** A record after some of its changes. */
export class RecordNow {
  text: string;
  key: string | undefined;
  /** The text in the file. */
  readonly #before: string;
  /** From that text to that of now. */
  splices: Splice[] = [];
  isDeleted = false;
  /** Also when it has the name of the file again. */
  isRenamed = false;
  /** A long list whose items are records of their own. It has no text here. */
  isList: boolean;
  isBroken: boolean;
  /** What was marked deleted in the containers inside, with its last text. */
  readonly #taken = new Map<string, { text: string; key: string | undefined }>();
  #news: InnerNew[] = [];
  /** Oldest first. */
  readonly #edits: Edit[] = [];
  /** See `#valueAt`. Edits only come, and an earlier text stays as it was. */
  readonly #values = new Map<string, Taken>();

  constructor(record: DemoRecord) {
    this.isList = record.whole !== undefined;
    this.text = this.isList ? '' : record.text;
    this.#before = this.text;
    this.key = record.key;
    this.isBroken = record.valid === false;
  }

  get isTouched(): boolean {
    return this.isDeleted || this.splices.length > 0;
  }

  /** Does one change more. One whose target is not there does nothing. */
  take({ seq, what, inner }: Effect): void {
    if (this.isDeleted) return;
    if (what.do === 'act' && what.target) {
      this.#actAt(what.target, what.act, seq);
    } else if (inner) {
      if (what.do === 'insert') this.#insert(inner.place, what, seq);
      else if (!(inner.records instanceof KeySet)) {
        this.#takeInside(inner.place, inner.records, what, seq);
      } else {
        for (const key of [...inner.records.positions(), ...inner.records.news]) {
          this.#takeInside(inner.place, key, what, seq);
        }
      }
    } else if (what.do === 'delete') {
      this.isDeleted = true;
    } else if (what.do === 'key') {
      this.key = what.to;
      this.isRenamed = true;
    } else if (what.do === 'replace') {
      const { from, to } = this.isBroken ? { from: 0, to: this.text.length } : valueIn(this.text);
      this.#edit([{ from, to, text: what.text }], { seq, key: null, value: what.text });
      this.isBroken = false;
      this.isList = false;
    } else if (what.do === 'act' && !this.isList) {
      this.#edit(act(this.text, what.path, what.act), { seq, key: null, value: madeBy(what.act) });
    }
  }

  /** The value to which a path leads now, in the record or in one of a container inside. */
  originOf(path: ValuePath, inner: Inner | null, key: Key, nth?: number): Origin | null {
    const around = inner ? this.inside(inner, key) : { from: 0, to: this.text.length };
    const value = around && valueAt(this.text.slice(around.from, around.to), path, undefined, nth);
    return value && this.#originAt(around.from + value.from, this.#edits.length);
  }

  /** Of the value whose place a splice of an edit took. */
  #takenBy(splice: Splice, value: string | null, index: number): Taken | null {
    return isInPlace(splice, value) ? this.#valueAt(splice.from, index) : null;
  }

  #originAt(place: number, count: number): Origin {
    return this.#valueAt(place, count).origin;
  }

  /**
   * The value that starts at a place of the text after so many edits. It is worked out once: each text
   * inside of another one is asked for both as the object around and as what was there before.
   */
  #valueAt(place: number, count: number): Taken {
    const key = `${place},${count}`;
    const known = this.#values.get(key);
    if (known) return known;
    const seqs: number[] = [];
    const found = { origin: this.#findOrigin(place, count, seqs), seqs };
    this.#values.set(key, found);
    return found;
  }

  /** `seqs` gets the numbers of the changes whose texts have taken its place. */
  #findOrigin(place: number, count: number, seqs: number[]): Origin {
    let at = place;
    for (let index = count - 1; index >= 0; index--) {
      const { seq, key, value, splices } = this.#edits[index] as Edit;
      let shift = 0;
      for (const splice of splices) {
        const start = splice.from + shift;
        if (start > at) break;
        if (at < start + splice.text.length) {
          const inValue = at - start - (value === null ? 0 : startIn(splice, value));
          if (inValue !== 0 || !isInPlace(splice, value)) {
            const of = splice.owner ?? (isInPlace(splice, value) ? splice.from : null);
            const place = of === null ? null : this.#originAt(of, index);
            return { seq, key, place, at: inValue, took: this.#takenBy(splice, value, index) };
          }
          // It took the place of the value that was there.
          seqs.push(seq);
          at = start;
          break;
        }
        shift += splice.text.length - (splice.to - splice.from);
      }
      at -= shift;
    }
    return { seq: null, at };
  }

  /** Where a value starts after so many edits. `null`: it has gone, or never came. */
  #placeOf(origin: Origin, count: number): number | null {
    let { at } = origin;
    let next = 0;
    if (origin.seq !== null) {
      const { seq, key, place } = origin;
      const made = this.#edits.findIndex((edit) => edit.seq === seq && edit.key === key);
      const { value = null, splices = [] } = this.#edits[made] ?? {};
      const of = place && this.#placeOf(place, made);
      const nth = place === null ? 0 : splices.findIndex((one) => (one.owner ?? one.from) === of);
      const splice = splices[nth];
      if (!splice || value === null) return null;
      if (!isSamePlace(origin.took, this.#takenBy(splice, value, made))) return null;
      for (const { from, to, text } of splices.slice(0, nth)) at += text.length - (to - from);
      at += splice.from + startIn(splice, value);
      next = made + 1;
    }
    for (const { value, splices } of this.#edits.slice(next, count)) {
      let shift = 0;
      for (const splice of splices) {
        const { from, to, text } = splice;
        if (from > at) break;
        if (from === at && isInPlace(splice, value)) {
          break;
        }
        if (to > at) return null;
        shift += text.length - (to - from);
      }
      at += shift;
    }
    return at;
  }

  /** The value of a change, if it is there. */
  #found({ origin }: Target) {
    const at = this.#placeOf(origin, this.#edits.length);
    return at === null ? null : partAt(this.text, at);
  }

  /** A change of one record. It rests while its value is not there. */
  #actAt(target: Target, what: Act, seq: number): void {
    const found = this.#found(target);
    if (!found) return;
    if (what.do === 'rename') {
      // It rests, too, while another member has the name. Only a bulk change takes that one away.
      const { owner } = found;
      if (!owner || !found.name || valueAt(this.text.slice(owner.from, owner.to), [what.to])) return;
      if (what.isOne) {
        const { from, to } = found.name;
        this.#edit([{ from, to, text: nameText(what.to) }], { seq, key: null, value: null });
        return;
      }
    }
    const [around, path] =
      what.do === 'set' || !found.owner ? [found.value, []] : [found.owner, [found.name?.text ?? '']];
    const splices = act(this.text.slice(around.from, around.to), path, what);
    this.#edit(shifted(splices, around.from), { seq, key: null, value: madeBy(what) });
  }

  #edit(splices: readonly Splice[], by: Omit<Edit, 'splices'>): void {
    if (splices.length === 0) return;
    this.#edits.push({ ...by, splices });
    this.text = applied(this.text, splices);
    this.splices = joined(this.splices, splices);
    this.#news = this.#news.flatMap((one) => {
      const range = rangeNow(splices, one.from, one.to);
      return range ? [{ ...one, ...range }] : [];
    });
  }

  #takeInside(place: Inner, key: Key, what: What, seq: number): void {
    const found = this.inside(place, key);
    if (!found) return;
    const { from, to, name } = found;
    const text = this.text.slice(from, to);
    if (what.do === 'act') {
      const splices = act(text, what.path, what.act);
      this.#edit(shifted(splices, from), { seq, key, value: madeBy(what.act) });
    } else if (what.do === 'replace') {
      this.#edit([{ from, to, text: what.text }], { seq, key, value: what.text });
    } else if (what.do === 'key') {
      // It rests while another member has the name.
      const around = rangeNow(this.splices, place.from, place.to);
      if (!around || valueAt(this.text.slice(around.from, around.to), [what.to])) return;
      if (name) this.#edit([{ ...name, text: JSON.stringify(what.to) }], { seq, key, value: null });
    } else {
      const around = rangeNow(this.splices, place.from, place.to);
      if (!around) return;
      this.#taken.set(`${place.from}:${key}`, {
        text,
        key: name && nameOf(this.text.slice(name.from, name.to)),
      });
      const list = this.text.slice(around.from, around.to);
      const start = (name?.from ?? from) - around.from;
      const children = childrenOf(list) ?? [];
      const isAlone = children.length === 1;
      const at = children.findIndex((child) => child.start === start);
      const [before, own] = [children[at - 1], children[at]];
      // What still follows was brought by a bulk change, and has a comma of its own.
      const isLastOfFile =
        at < children.length - 1 &&
        place.container.kind === 'object' &&
        place.children.every((_, index) => index <= Number(key) || !this.inside(place, index));
      const splices = isAlone
        ? [{ from: 1, to: list.length - 1 - place.space.length, text: '' }]
        : isLastOfFile && before && own
          ? [{ from: before.end, to: own.end, text: '' }]
          : takenOut(list, children, (child) => child.start === start);
      // Alone in its list it takes all between the brackets, and an empty place would be left of it.
      this.#news = this.#news.filter(({ id }) => id !== key);
      this.#edit(shifted(splices, around.from), { seq, key, value: null });
      // A new one can take the comma behind it along, and leave its own: that is the one of the file.
      const isAsBefore = ({ from, to, text }: Splice) =>
        /^[\s,]*$/.test(text) && this.#before.slice(from, to) === text;
      this.splices = this.splices.filter((splice) => !isAsBefore(splice));
    }
  }

  /** Where a record of a container inside is now. `null`: it is not there. */
  inside(place: Inner, key: Key): { from: number; to: number; name?: { from: number; to: number } } | null {
    if (typeof key === 'string') return this.#news.find(({ id }) => id === key) ?? null;
    const child = place.children[key];
    const range = child && rangeNow(this.splices, child.valueStart, child.end);
    if (!range || this.#taken.has(`${place.from}:${key}`)) return null;
    if (child.name === undefined) return range;
    const name = rangeNow(this.splices, child.start, child.start + child.name.length);
    return name && { ...range, name };
  }

  /** The last text of a record of a container inside that was marked deleted, or went in another way. */
  taken(place: Inner, key: number): { text: string; key: string | undefined } | null {
    const taken = this.#taken.get(`${place.from}:${key}`);
    const child = place.children[key];
    if (taken || !child) return taken ?? null;
    let last = null;
    let text = this.#before;
    let all: Splice[] = [];
    for (const { splices } of [{ splices: [] }, ...this.#edits]) {
      text = applied(text, splices);
      all = joined(all, splices);
      const range = rangeNow(all, child.valueStart, child.end);
      if (!range) return last;
      const name = child.name && rangeNow(all, child.start, child.start + child.name.length);
      last = {
        text: text.slice(range.from, range.to),
        key: name ? nameOf(text.slice(name.from, name.to)) : undefined,
      };
    }
    return last;
  }

  /** The new records of a container inside that follow a record of the file. */
  newInside(place: Inner, anchor: number): RecordId[] {
    return this.#news.filter((one) => one.place === place.from && one.anchor === anchor).map(({ id }) => id);
  }

  /** Whether a container inside is still that of the file, or the value of a change is there. */
  has(place: Inner | Target): boolean {
    if ('origin' in place) return !this.isDeleted && this.#found(place) !== null;
    const isTaken = this.splices.some(({ from, to }) => from < to && from <= place.from && place.to <= to);
    return !this.isDeleted && !isTaken && rangeNow(this.splices, place.from, place.to) !== null;
  }

  #insert(place: Inner, insert: Insert, seq: number): void {
    const { id, anchor, text } = insert;
    const around = this.has(place) ? rangeNow(this.splices, place.from, place.to) : null;
    if (!around) return;
    const own = this.#news.filter((one) => one.place === place.from);
    const at = placeAmong(
      own.filter((one) => one.anchor === anchor).map(({ id }) => id),
      insert,
    );
    // What stands before it, from the nearest on.
    const before = [
      ...this.newInside(place, anchor).slice(0, at).reverse(),
      ...Array.from({ length: anchor + 1 }, (_, back) => {
        const index = anchor - back;
        return [index, ...(index > 0 ? this.newInside(place, index - 1).reverse() : [])];
      }).flat(),
      ...(anchor >= 0 ? this.newInside(place, -1).reverse() : []),
    ];
    const list = this.text.slice(around.from, around.to);
    const children = childrenOf(list) ?? [];
    let previous = -1;
    for (const key of before) {
      const found = this.inside(place, key);
      if (!found) continue;
      previous = children.findIndex(({ valueStart }) => valueStart === found.from - around.from);
      break;
    }
    const [first] = children;
    const separator = place.separatorAt(anchor);
    const left = children[previous];
    const start = around.from + (left?.end ?? first?.start ?? 1);
    const { lead, tail } = place.beside;
    const put = left ? separator + text : first ? text + separator : lead + text + tail;
    this.#edit([{ from: start, to: start, text: put }], { seq, key: id, value: text });
    const from = start + (left ? separator.length : first ? 0 : lead.length);
    const news = this.newInside(place, anchor);
    const follower = news[at];
    const index =
      follower === undefined ? this.#news.length : this.#news.findIndex((one) => one.id === follower);
    this.#news.splice(index, 0, { id, place: place.from, anchor, from, to: from + text.length });
  }

  /** The ways to what was changed: in the record, or in a value that was at `within` in the file. */
  changed(within?: { from: number; to: number }): ValuePath[] {
    const value = within ? rangeNow(this.splices, within.from, within.to) : { from: 0, to: this.text.length };
    if (!value) return [];
    let shift = 0;
    const ranges = this.splices.flatMap(({ from, to, text }) => {
      const start = from + shift - value.from;
      shift += text.length - (to - from);
      // An empty one at the border belongs to what is around.
      const isIn =
        !within ||
        (from === to ? within.from < from && to < within.to : within.from <= from && to <= within.to);
      return isIn ? [{ from: start, to: start + text.length }] : [];
    });
    return pathsAt(this.text.slice(value.from, value.to), ranges);
  }

  /** The path in the file of a value that starts at a place of the text of now. */
  pathInFile(record: DemoRecord, at: number): ValuePath | null {
    const before = placeBefore(this.splices, at);
    return before === null ? null : pathTo(record.text, before);
  }
}

/** Where a new record goes among those that are there at its place: behind the last one before it. */
function placeAmong(news: readonly RecordId[], { id, siblings }: Insert): number {
  if (news.length === 0) return 0;
  const there = new Map(news.map((one, at) => [one, at]));
  for (let at = siblings.indexOf(id) - 1; at >= 0; at--) {
    const place = there.get(siblings[at] as RecordId);
    if (place !== undefined) return place + 1;
  }
  return 0;
}

// ------------------------------------------------------------- the rows of a list

/** A place in a list: a record of the file, or a new one behind it. `index` -1: before all. */
export interface Cursor {
  index: number;
  id: RecordId | null;
}

/** The records of a container with their changes, in the order on the screen. */
export abstract class DemoRows {
  readonly container: Container;

  constructor(container: Container) {
    this.container = container;
  }

  /** The container itself was replaced or deleted. */
  abstract readonly isGone: boolean;
  /** How many new records there are. */
  abstract readonly added: number;
  /** How many records of the file are marked deleted. */
  abstract readonly deleted: number;
  /** A record of the file. */
  abstract at(index: number): DemoRow;
  /** The new records behind a record of the file, -1 at the start. */
  abstract newsAfter(index: number): readonly RecordId[];
  /** The records of the file behind which new ones stand. */
  abstract anchors(): Iterable<number>;
  abstract newRow(id: RecordId): DemoRow | null;
  /** The records of the file that can differ from it, or have new ones behind them, in order. */
  abstract touched(): Iterable<number>;

  *news(): Generator<DemoRow, void> {
    for (const anchor of this.anchors()) {
      for (const id of this.newsAfter(anchor)) {
        const row = this.newRow(id);
        if (row) yield row;
      }
    }
  }

  /** Whether a member has this name now. */
  hasMember(name: string): boolean {
    for (let index = 0; index < this.container.count; index++) {
      const { state, record } = this.at(index);
      if (state !== 'deleted' && record.key === name) return true;
    }
    return false;
  }

  row(key: Key): DemoRow | null {
    return typeof key === 'string' ? this.newRow(key) : this.at(key);
  }

  find(id: RecordId | number): Cursor | null {
    const index = indexOfId(this.container, id);
    if (index !== null) return { index, id: null };
    if (typeof id !== 'string') return null;
    for (const anchor of this.anchors())
      if (this.newsAfter(anchor).includes(id)) return { index: anchor, id };
    return null;
  }

  /** The row at a cursor. `null`: there is none. */
  rowAt({ index, id }: Cursor): DemoRow | null {
    if (id !== null) return this.newRow(id);
    return index >= 0 && index < this.container.count ? this.at(index) : null;
  }

  /** The place beside another one. From a new record that has gone it goes on behind the others. */
  beside({ index, id }: Cursor, dir: 1 | -1): Cursor {
    if (dir < 0 && id === null) {
      const last = this.newsAfter(index - 1).at(-1);
      return { index: index - 1, id: last ?? null };
    }
    const news = this.newsAfter(index);
    const at = id === null ? -1 : news.indexOf(id);
    const next = id !== null && at < 0 ? undefined : news[at + dir];
    if (next !== undefined) return { index, id: next };
    return { index: dir > 0 ? index + 1 : index, id: null };
  }

  /** The first place, or the last one. */
  end(dir: 1 | -1): Cursor {
    const [index, id] = dir > 0 ? [-1, this.newsAfter(-1)[0]] : [this.container.count - 1, null];
    if (dir > 0) return id == null ? { index: 0, id: null } : { index, id };
    return { index, id: this.newsAfter(index).at(-1) ?? null };
  }
}

/** A list whose records are worked out one by one, with what is changed in it. */
export class Unit extends DemoRows {
  readonly #overlay: Overlay;
  readonly path: ContainerPath;
  /** The list around this one, and where this one is in it. */
  readonly parent: { unit: Unit; index: number } | null;
  readonly #singles = new Map<Key, Effect[]>();
  #bulks: Effect[] = [];
  readonly #inserts = new Map<number, Effect[]>();
  /** The new records behind each record of the file, in their order. */
  readonly #news = new Map<number, RecordId[]>();
  readonly #folded = new Map<Key, { effects: Effect[]; now: RecordNow }>();
  /** For each new name of a member whether another one has it by then: each rests on those before. */
  readonly #taken = new Map<Effect, boolean>();
  /** For each member of a document that is a long list. */
  readonly #lists = new Map<number, Unit>();
  #deleted: number | null = null;
  #layers: Layered | null = null;

  constructor(
    overlay: Overlay,
    container: Container,
    path: ContainerPath,
    parent: { unit: Unit; index: number } | null = null,
  ) {
    super(container);
    this.#overlay = overlay;
    this.path = path;
    this.parent = parent;
  }

  /** The records in a list of a document. `null`: this member is none. */
  list(index: number): Unit | null {
    const record = this.container.record(index);
    const inside = record.whole ? record.inside() : null;
    if (!inside) return null;
    let unit = this.#lists.get(index);
    if (!unit) {
      unit = new Unit(this.#overlay, inside, [record.id], { unit: this, index });
      this.#lists.set(index, unit);
    }
    return unit;
  }

  /** The same, when no change has put another value there. */
  listNow(index: number): Unit | null {
    const list = this.list(index);
    return list && (this.now(index)?.isList ?? true) ? list : null;
  }

  get isEmpty(): boolean {
    const isEmpty = this.#singles.size + this.#bulks.length + this.#inserts.size === 0;
    return isEmpty && [...this.#lists.values()].every((unit) => unit.isEmpty);
  }

  copyTo(overlay: Overlay, path: ContainerPath): void {
    const copy = overlay.unit(path);
    for (const [key, effects] of this.#singles) copy.#singles.set(key, effects);
    copy.#bulks = this.#bulks;
    for (const [anchor, effects] of this.#inserts) copy.#inserts.set(anchor, effects);
    for (const [anchor, news] of this.#news) copy.#news.set(anchor, news);
    for (const unit of this.#lists.values()) unit.copyTo(overlay, unit.path);
  }

  // ------------------------------------------------------------- its changes

  change(effect: Effect, isAdded: boolean): void {
    const { records, what, inner } = effect;
    // The name of one member can stand in the way of that of another one.
    if (!inner && this.container.kind === 'object') {
      this.#folded.clear();
      this.#taken.clear();
    }
    // No list is changed in place: a copy may still have it.
    const changed = (old: readonly Effect[] = []) =>
      isAdded ? [...old, effect].sort((a, b) => a.seq - b.seq) : old.filter((one) => one !== effect);
    if (what.do === 'insert' && !inner) {
      const old = this.#inserts.get(what.anchor);
      const inserts = changed(old);
      if (inserts.length > 0) this.#inserts.set(what.anchor, inserts);
      else this.#inserts.delete(what.anchor);
      const known = this.#news.get(what.anchor) ?? [];
      const isNewest = (isAdded ? inserts : old)?.at(-1) === effect;
      let news = known.filter((id) => id !== what.id);
      if (isAdded && isNewest) {
        news.splice(placeAmong(news, what), 0, what.id);
      } else if (isAdded) {
        const there = new Set([...known, what.id]);
        news = what.siblings.filter((id) => there.has(id));
      }
      if (news.length > 0) this.#news.set(what.anchor, news);
      else this.#news.delete(what.anchor);
    } else if (typeof records === 'number' || typeof records === 'string') {
      const singles = changed(this.#singles.get(records));
      if (singles.length > 0) this.#singles.set(records, singles);
      else this.#singles.delete(records);
    } else {
      this.#bulks = changed(this.#bulks);
    }
    for (let unit: Unit | null = this; unit; unit = unit.parent?.unit ?? null) {
      unit.#deleted = null;
      unit.#layers = null;
    }
  }

  #effectsOn(key: Key): Effect[] {
    const singles = this.#singles.get(key) ?? [];
    const bulks = this.#bulks.filter(({ records }) => isAmong(records, key));
    if (bulks.length === 0) return singles;
    return [...singles, ...bulks].sort((a, b) => a.seq - b.seq);
  }

  /** A record after its changes. `null`: there are none. */
  now(key: Key): RecordNow | null {
    const effects = this.#effectsOn(key);
    if (effects.length === 0) return null;
    const known = this.#folded.get(key);
    const isSame = known?.effects.every((effect, at) => effect === effects[at]);
    let from = 0;
    let now: RecordNow;
    // Often there is just one more than at the last look.
    if (known && isSame && known.effects.length <= effects.length) {
      from = known.effects.length;
      now = known.now;
    } else {
      now = new RecordNow(this.#recordOf(key));
    }
    for (const effect of effects.slice(from)) if (!this.#isInTheWay(effect, key)) now.take(effect);
    if (this.#folded.size >= FOLDED) this.#folded.clear();
    this.#folded.set(key, { effects, now });
    return now;
  }

  /** Whether another member has the name by then that a rename would give: so it rests. */
  #isInTheWay(effect: Effect, key: Key): boolean {
    const { what, inner, seq } = effect;
    if (what.do !== 'key' || inner) return false;
    const known = this.#taken.get(effect);
    if (known !== undefined) return known;
    let isTaken = false;
    for (let index = 0; index < this.container.count && !isTaken; index++) {
      isTaken = index !== key && this.#nameAt(index, seq) === what.to;
    }
    this.#taken.set(effect, isTaken);
    return isTaken;
  }

  /** The name of a member before a change. `undefined`: it is marked deleted by then. */
  #nameAt(index: number, before: number): string | undefined {
    const own = this.#effectsOn(index).filter(({ seq, inner }) => seq < before && !inner);
    if (own.some(({ what }) => what.do === 'delete')) return undefined;
    const last = own.findLast((one) => one.what.do === 'key' && !this.#isInTheWay(one, index));
    return last?.what.do === 'key' ? last.what.to : this.container.record(index).key;
  }

  /** The value to which a path leads now. */
  originOf(path: ValuePath, key: Key, inner: Inner | null, innerKey: Key, nth?: number): Origin | null {
    const now = this.now(key) ?? new RecordNow(this.#recordOf(key));
    return now.originOf(path, inner, innerKey, nth);
  }

  /** The record before its changes. */
  #recordOf(key: Key): DemoRecord {
    if (typeof key === 'number') return this.container.record(key);
    const insert = this.#overlay.origins.get(key);
    const at = insert && insert.anchor >= 0 ? this.container.record(insert.anchor).at : 0;
    return { ...recordOf({ text: insert?.text ?? '', at }), id: key };
  }

  // ---------------------------------------------------------------- its rows

  get isGone(): boolean {
    if (!this.parent) return false;
    const now = this.parent.unit.now(this.parent.index);
    return now !== null && (now.isDeleted || !now.isList);
  }

  /** The record around it is marked deleted. */
  get isDeleted(): boolean {
    return this.parent?.unit.now(this.parent.index)?.isDeleted ?? false;
  }

  get added(): number {
    let added = 0;
    for (const _ of this.news()) added += 1;
    return added;
  }

  get deleted(): number {
    if (this.#deleted !== null) return this.#deleted;
    const isDelete = ({ what, inner }: Effect) => what.do === 'delete' && !inner;
    const deletes = this.#bulks.filter(isDelete);
    const [first, ...others] = deletes;
    let deleted = 0;
    const isSet = (records: Records) => records instanceof KeySet;
    if (first && others.length === 0 && isSet(first.records)) {
      const { records } = first;
      deleted = records.size - records.news.size;
    } else if (first) {
      const all = new KeySet();
      for (const { records } of deletes)
        if (records instanceof KeySet) for (const index of records.positions()) all.add(index);
      deleted = all.size;
    }
    for (const [key, effects] of this.#singles) {
      if (typeof key === 'string' || deletes.some(({ records }) => isAmong(records, key))) continue;
      if (effects.some(isDelete)) deleted += 1;
    }
    this.#deleted = deleted;
    return deleted;
  }

  at(index: number): DemoRow {
    const record = this.container.record(index);
    const now = this.now(index);
    const list = this.listNow(index);
    const plain: DemoRow = { id: record.id, key: index, record, changed: [] };
    if (list) return this.#listRow(plain, now, list);
    if (!now || (!now.isTouched && !now.isRenamed)) return plain;
    const { text, key, isBroken } = now;
    return {
      ...plain,
      record: isBroken ? record : { ...recordOf({ text, at: record.at, key }), id: record.id },
      state: now.isDeleted ? 'deleted' : 'edited',
      changed: record.whole ? [[]] : now.changed(),
    };
  }

  #listRow(plain: DemoRow, now: RecordNow | null, list: Unit): DemoRow {
    const key = now?.key ?? plain.record.key;
    const isRenamed = now?.isRenamed ?? false;
    if (list.isEmpty && !isRenamed && !now?.isDeleted) return plain;
    const at = plain.record.at;
    const inside = () => list.layers(at + utf8Length(memberName(key)));
    const touched = [...take(list.touched(), CHANGED_PATHS + 1)];
    const isShort = touched.length <= CHANGED_PATHS;
    // A bulk change can do nothing to all of its records.
    const isAsBefore = isShort && list.added === 0 && touched.every((index) => !list.at(index).state);
    if (isAsBefore && !isRenamed && !now?.isDeleted) return plain;
    const record: DemoRecord = list.isEmpty
      ? { ...plain.record, ...(key !== undefined && { key }) }
      : isShort
        ? listRecordOf(inside(), at, key)
        : {
            // Its size is that in the file: nobody works out so many records for one line.
            ...{ ...plain.record, ...(key !== undefined && { key }), inside },
            text: startOfList(
              (function* () {
                for (
                  let place = list.end(1);
                  place.index < list.container.count;
                  place = list.beside(place, 1)
                ) {
                  const row = list.rowAt(place);
                  if (row && row.state !== 'deleted') yield row.record.text;
                }
              })(),
            ),
            whole: () => wholeText(listRecordOf(inside(), at, key)) ?? '',
          };
    return {
      ...plain,
      record,
      state: now?.isDeleted ? 'deleted' : 'edited',
      changed: isShort ? list.#changedItems() : [[]],
    };
  }

  /** What was changed in a list, by the positions of now. */
  #changedItems(): ValuePath[] {
    const paths: ValuePath[] = [];
    const layers = this.#layers ?? this.layers(this.container.start);
    let isListChanged = this.newsAfter(-1).length > 0;
    for (const index of this.touched()) {
      const { state, changed } = this.at(index);
      const position = layers.positionOf(index);
      if (state === 'edited' && position !== null) paths.push(...changed.map((path) => [position, ...path]));
      isListChanged ||= state === 'deleted' || this.newsAfter(index).length > 0;
    }
    // What comes or goes is a part of the list, with its comma.
    if (isListChanged) paths.push([]);
    return paths.length > CHANGED_PATHS ? [[]] : paths;
  }

  /** The container as it is once the changes are in the file. It starts at `start`. */
  layers(start: number): Layered {
    if (this.#layers?.start !== start) this.#layers = drained(layered(this, start));
    return this.#layers as Layered;
  }

  newsAfter(index: number): readonly RecordId[] {
    const news = this.#news.get(index) ?? [];
    return news.some((id) => this.now(id)?.isDeleted) ? news.filter((id) => !this.now(id)?.isDeleted) : news;
  }

  anchors(): Iterable<number> {
    return this.#news.keys();
  }

  newRow(id: RecordId): DemoRow | null {
    const insert = this.#overlay.origins.get(id);
    if (!insert || !this.#news.get(insert.anchor)?.includes(id)) return null;
    const now = this.now(id);
    if (now?.isDeleted) return null;
    const record = this.#recordOf(id);
    const changed = now ? { ...recordOf({ text: now.text, at: record.at }), id } : record;
    return { id, key: id, record: changed, state: 'inserted', changed: [] };
  }

  *touched(): Generator<number, void> {
    const all = new KeySet();
    for (const key of this.#singles.keys()) if (typeof key === 'number') all.add(key);
    for (const { records } of this.#bulks) {
      if (records instanceof KeySet) for (const index of records.positions()) all.add(index);
    }
    for (const anchor of this.#news.keys()) if (anchor >= 0) all.add(anchor);
    for (const [index, unit] of this.#lists) if (!unit.isEmpty) all.add(index);
    yield* all.positions();
  }

  /** The record that stands at a position now. */
  keyAt(position: number): Key | null {
    return (this.#layers ?? this.layers(this.container.start)).keyAt(position);
  }
}

/** So many records are kept as they look now. */
const FOLDED = 10_000;

function* take<T>(all: Iterable<T>, most: number): Generator<T, void> {
  let left = most;
  for (const one of all) {
    if (left-- <= 0) return;
    yield one;
  }
}

/** The records of a container inside a record. */
class InnerRows extends DemoRows {
  readonly #unit: Unit;
  readonly #place: Inner;
  readonly #now: RecordNow | null;
  readonly #origins: ReadonlyMap<RecordId, Insert>;

  constructor(unit: Unit, index: number, place: Inner, origins: ReadonlyMap<RecordId, Insert>) {
    super(place.container);
    this.#unit = unit;
    this.#place = place;
    this.#now = unit.now(index);
    this.#origins = origins;
  }

  get isGone(): boolean {
    return this.#unit.isGone || (this.#now !== null && !this.#now.has(this.#place));
  }

  get added(): number {
    return [...this.news()].length;
  }

  get deleted(): number {
    if (!this.#now?.isTouched) return 0;
    return this.#place.children.filter((_, index) => this.#now?.inside(this.#place, index) === null).length;
  }

  at(index: number): DemoRow {
    const record = this.container.record(index);
    const plain: DemoRow = { id: record.id, key: index, record, changed: [] };
    const now = this.#now;
    if (!now?.isTouched) return plain;
    const found = now.inside(this.#place, index);
    if (!found) {
      const { text = record.text, key = record.key } = now.taken(this.#place, index) ?? {};
      const last = { ...recordOf({ text, at: record.at, key }), id: record.id };
      return { ...plain, record: last, state: 'deleted' };
    }
    const { from, to, name } = found;
    const text = now.text.slice(from, to);
    const key = name && nameOf(now.text.slice(name.from, name.to));
    const { start, valueStart, end, name: nameBefore = '' } = this.#place.children[index] as Child;
    const changed = now.changed({ from: valueStart, to: end });
    const isNamed = (one: Splice) => one.from < start + nameBefore.length && start < one.to;
    if (changed.length === 0 && !now.splices.some(isNamed)) return plain;
    const edited = { ...recordOf({ text, at: record.at, key }), id: record.id };
    return { ...plain, record: edited, state: 'edited', changed };
  }

  /** A bulk change can have brought one, too, which is no record here. */
  override hasMember(name: string): boolean {
    if (!this.#now?.isTouched) return super.hasMember(name);
    const range = rangeNow(this.#now.splices, this.#place.from, this.#place.to);
    return range !== null && valueAt(this.#now.text.slice(range.from, range.to), [name]) !== null;
  }

  newsAfter(index: number): readonly RecordId[] {
    return this.#now?.newInside(this.#place, index) ?? [];
  }

  *anchors(): Generator<number, void> {
    if (!this.#now?.isTouched) return;
    for (let index = -1; index < this.container.count; index++) {
      if (this.newsAfter(index).length > 0) yield index;
    }
  }

  newRow(id: RecordId): DemoRow | null {
    const found = this.#now?.inside(this.#place, id);
    const insert = this.#origins.get(id);
    if (!found || !insert || !this.newsAfter(insert.anchor).includes(id)) return null;
    const at = insert.anchor >= 0 ? this.container.record(insert.anchor).at : 0;
    const record = { ...recordOf({ text: this.#now?.text.slice(found.from, found.to) ?? '', at }), id };
    return { id, key: id, record, state: 'inserted', changed: [] };
  }

  *touched(): Generator<number, void> {
    for (let index = 0; index < this.container.count; index++) yield index;
  }
}

// ----------------------------------------------------------------- the whole file

/** A container of the file, found by its path. */
export interface Place {
  /** The list in which it is, or which it is. */
  unit: Unit;
  /** The record of that list in which it is. `null`: it is the list. */
  index: number | null;
  inner: Inner | null;
}

/** All that is pending in a file. */
export class Overlay {
  readonly root: Unit;
  /** Every new record that there ever was. */
  readonly origins: Map<RecordId, Insert>;
  /** For each place: see `Insert`. */
  readonly #siblings = new Map<string, RecordId[]>();

  constructor(root: Container, origins = new Map<RecordId, Insert>()) {
    this.origins = origins;
    this.root = new Unit(this, root, []);
  }

  get isEmpty(): boolean {
    return this.root.isEmpty;
  }

  /** Gives a new record its place: right behind the new one `after`, or before all others there. */
  placeNew(id: RecordId, container: ContainerPath, anchor: number, after: Key | null): readonly RecordId[] {
    const place = JSON.stringify([container, anchor]);
    const siblings = this.#siblings.get(place) ?? [];
    this.#siblings.set(place, siblings);
    // It was made once, and then there was no room for it.
    const old = siblings.indexOf(id);
    if (old >= 0) siblings.splice(old, 1);
    siblings.splice(typeof after === 'string' ? siblings.indexOf(after) + 1 : 0, 0, id);
    return siblings;
  }

  /** As it is now, for somebody who reads for a while. */
  copy(): Overlay {
    const copy = new Overlay(this.root.container, this.origins);
    this.root.copyTo(copy, []);
    return copy;
  }

  /** The records of the file, or of a long list in it. */
  unit(path: ContainerPath): Unit {
    const { unit, index } = this.place(path);
    if (index !== null) throw gone();
    return unit;
  }

  /** Throws a `Refusal` when the file has no such container. */
  place(path: ContainerPath): Place {
    const [id, ...steps] = path;
    if (id === undefined) return { unit: this.root, index: null, inner: null };
    const { container } = this.root;
    const index = indexOfId(container, id);
    if (index === null) throw gone();
    const list = this.root.list(index);
    if (!list) return { unit: this.root, index, inner: new Inner(container.record(index), steps) };
    const [step, ...inside] = steps;
    if (step === undefined) return { unit: list, index: null, inner: null };
    const item = indexOfStep(list.container, step);
    if (item === null) throw gone();
    return { unit: list, index: item, inner: new Inner(list.container.record(item), inside) };
  }

  rowsOf({ unit, index, inner }: Place): DemoRows {
    if (index === null || !inner) return unit;
    return new InnerRows(unit, index, inner, this.origins);
  }

  /** The path in the file of a value that is shown in a record. `null`: it is not in the file. */
  pathInFile({ unit, index, inner }: Place, key: Key, path: ValuePath): ContainerPath | null {
    if (typeof key === 'string') return null;
    if (index === null) {
      const list = unit.listNow(key);
      if (list) {
        const [position, ...rest] = path;
        if (list.isGone) return null;
        if (position === undefined) return list.path;
        const item = typeof position === 'number' ? list.keyAt(position) : null;
        return item === null ? null : this.pathInFile({ unit: list, index: null, inner: null }, item, rest);
      }
    }
    const at = index ?? key;
    const record = unit.container.record(at);
    const now = unit.now(at) ?? new RecordNow(record);
    const start = inner ? now.inside(inner, key) : valueIn(now.text);
    const value = start && !now.isBroken && !now.isDeleted ? valueAt(now.text, path, start) : null;
    if (!value || !'[{'.includes(now.text[value.from] ?? ' ')) return null;
    const steps = now.pathInFile(record, value.from);
    return steps && [...unit.path, unit.parent ? at : record.id, ...steps];
  }
}
