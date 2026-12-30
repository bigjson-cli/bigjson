import { bytesApart } from '../../format.ts';
import type { Outline, OutlinePart, ValuePath } from '../../protocol/index.ts';
import * as files from '../../texts/files.ts';
import { type Container, type DemoRecord, openingOf } from '../containers.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { LIMITS } from '../limits.ts';
import { childrenOf, cutToBytes, utf8Length } from '../text.ts';
import { indexOfStep } from './view.ts';

// The names in the comments are those of `crates/bigjson-core/src/limits.rs`.
const STUB_ABOVE = 256 * 1024; // STUB_ABOVE_BYTES
const OUTLINE_BYTES = 1024 * 1024; // OUTLINE_MAX_BYTES
const BEGINNING = 4 * 1024; // BEGINNING_BYTES

export default {
  'record.get': (
    { file: id, container: path, record: recordId, path: steps = [], full = false },
    { server },
  ) => {
    const file = server.file(id);
    const rows = server.pending.rowsThere(file, path);
    const cursor = rows.find(recordId);
    const record = cursor && rows.rowAt(cursor)?.record;
    if (!record) throw new Refusal('bad_id', files.badId(recordId));
    const value = valueAt(record, steps);
    const { bytes } = value;
    const facts = {
      rev: file.rev,
      bytes,
      // Opening a record is what checks it.
      valid: record.valid ?? true,
      ...(record.reason !== undefined && { reason: record.reason }),
    };

    if (full) {
      if (bytes > LIMITS.copy) {
        throw new Refusal('too_large', files.tooLarge(...bytesApart(bytes, LIMITS.copy)));
      }
      return { ...facts, text: wholeText(value) };
    }
    if (bytes <= LIMITS.openWhole) return { ...facts, text: wholeText(value) };
    const inside = value.inside();
    if (!inside) return { ...facts, text: cutToBytes(value.text, BEGINNING), cut: true };
    return { ...facts, outline: outlineOf(value, inside, steps) };
  },
} satisfies Handlers;

/**
 * What Rust writes with a `\` in a text for a developer: also signs that nobody sees, that turn
 * the direction of a text, or that change the letter before them.
 */
const ESCAPED = /["\\]|(?! )[\p{C}\p{Z}\p{Grapheme_Extend}]/gu;
const SHORT: Record<string, string> = { '\0': '0', '\t': 't', '\n': 'n', '\r': 'r', '"': '"', '\\': '\\' };
const quoted = (name: string): string =>
  `"${name.replace(ESCAPED, (sign) => `\\${SHORT[sign] ?? `u{${sign.codePointAt(0)?.toString(16)}}`}`)}"`;

/** As the core names a value: `0 → "user" → 3`. */
const placeOf = ({ id }: DemoRecord, steps: ValuePath): string =>
  [id, ...steps.map((step) => (typeof step === 'string' ? quoted(step) : step))].join(' → ');

/** The value at a path in a record. */
function valueAt(record: DemoRecord, steps: ValuePath): DemoRecord {
  let value = record;
  for (const step of steps) {
    const inside = value.inside();
    const index = inside && indexOfStep(inside, step);
    if (!inside || index === null) throw new Refusal('bad_id', files.badId(placeOf(record, steps)));
    value = inside.record(index);
  }
  return value;
}

/** A child of an array or object, with the text before it: a comma, white space, a name. */
interface Piece {
  before: string;
  child: DemoRecord;
}

/** The children in order. The value is the text before each, the children, and `after`. */
function* piecesOf(value: DemoRecord, inside: Container): Generator<Piece, string> {
  let end = 0;
  if (utf8Length(value.text) === value.bytes) {
    const places = childrenOf(value.text) ?? [];
    for (const [index, place] of places.entries()) {
      yield { before: value.text.slice(end, place.valueStart), child: inside.record(index) };
      end = place.end;
    }
    return value.text.slice(end);
  }
  // A list that is too long to be held as text. Only `containers.ts` makes them,
  // and there the items stand on lines of their own.
  end = inside.start;
  for (let index = 0; index < inside.count; index++) {
    const child = inside.record(index);
    const blanks = ' '.repeat(Math.max(0, child.at - end - 6));
    yield { before: index === 0 ? openingOf(inside) : `,${blanks}\n    `, child };
    end = child.at + child.bytes;
  }
  if (inside.count === 0) return `[${' '.repeat(inside.end - end - 2)}]`; // all items were deleted
  return `${' '.repeat(inside.end - end - 1)}]`;
}

function wholeText(value: DemoRecord): string {
  const inside = value.inside();
  if (!inside || utf8Length(value.text) === value.bytes) return value.text;
  let text = '';
  const pieces = piecesOf(value, inside);
  for (let piece = pieces.next(); ; piece = pieces.next()) {
    if (piece.done) return text + piece.value;
    text += piece.value.before + piece.value.child.text;
  }
}

/** A large array or object. A child above 256 KiB is a stub, so none of them has a stub inside. */
function outlineOf(value: DemoRecord, inside: Container, steps: ValuePath): Outline {
  const parts: OutlinePart[] = [];
  let text = '';
  let bytes = 0;
  const pieces = piecesOf(value, inside);
  for (let position = 0; ; position++) {
    const piece = pieces.next();
    const [before, child] = piece.done ? [piece.value, null] : [piece.value.before, piece.value.child];
    const isStub = child !== null && child.bytes > STUB_ABOVE;
    const more = before + (child && !isStub ? child.text : '');
    bytes += utf8Length(more);
    if (bytes > OUTLINE_BYTES) return { parts: [...parts, ...(text ? [text] : [])], cut: true };
    text += more;
    if (!child) return { parts: [...parts, ...(text ? [text] : [])], cut: false };
    if (!isStub) continue;
    if (text) parts.push(text);
    text = '';
    const children = child.inside();
    parts.push({
      path: [...steps, child.key ?? position],
      kind: children ? (children.kind === 'list' ? 'array' : 'object') : 'string',
      bytes: child.bytes,
      children: children?.count ?? null,
    });
  }
}
