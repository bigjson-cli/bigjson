// The query language of the demo server, part 5: the columns of a table, and how an output
// becomes text (Queries reference, sections 12 and 13).
import { QUERY_COLUMN_NAMES_BYTES, QUERY_COLUMNS } from '../limits.ts';
import { utf8Length } from '../text.ts';
import { QueryError } from './lexer.ts';
import type { Node, Step } from './parser.ts';
import { type Budget, type JsonWriter, Members, plain, Stop, type Value, WrittenText } from './values.ts';

// ----------------------------------------------------------------- columns

/** A column of a table: the names that lead to its value in an output. */
export interface Column {
  path: readonly string[];
  /** The name in the first line. */
  name: string;
}

/** The names of an object that the text tells. `null`: one column. */
type Shape = Map<string, Shape | null>;

/** `{…}` with names that the text tells, and at least one. */
function fixedObject(node: Node): Shape | null {
  if (node.type !== 'object' || node.members.length === 0) return null;
  const shape: Shape = new Map();
  for (const { name, value } of node.members) {
    const inner = fixedObject(value);
    if (name !== undefined) {
      shape.set(name, inner);
    } else if (inner) {
      for (const [innerName, of] of inner) shape.set(innerName, of);
    } else {
      return null;
    }
  }
  return shape;
}

/** A list of such objects. */
function fixedList(node: Node): Shape | null {
  if (node.type === 'list') {
    const shapes = node.items.map(({ isSpread, value }) => (isSpread ? null : fixedObject(value)));
    const [first = null, ...others] = shapes;
    return others.every((shape) => first && shape && isSame(first, shape)) ? first : null;
  }
  if (node.type !== 'chain') return null;
  // `filter` and `slice` hand on what they get.
  const last = node.links.findLast(
    (link) =>
      !(link.type === 'each' && link.name === 'filter') && !(link.type === 'method' && link.name === 'slice'),
  );
  if (!last) return fixedList(node.of);
  if (last.type !== 'each') return null;
  if (last.name === 'map') return fixedObject(last.function.body);
  return last.name === 'flatMap' ? fixedObjects(last.function.body) : null;
}

const fixedObjects = (node: Node): Shape | null => fixedObject(node) ?? fixedList(node);

/** Whether two objects give the same columns in the same order. */
function isSame(one: Shape, other: Shape): boolean {
  if (one.size !== other.size) return false;
  const others = other.entries();
  for (const [name, inner] of one) {
    const [otherName, otherInner] = others.next().value ?? ['', null];
    if (name !== otherName || !inner !== !otherInner) return false;
    if (inner && otherInner && !isSame(inner, otherInner)) return false;
  }
  return true;
}

/** The ways to the columns, one after the other: there can be too many to make them all. */
function* pathsOf(shape: Shape, around: readonly string[] = []): Generator<string[]> {
  for (const [name, inner] of shape) {
    const path = [...around, name];
    if (inner) yield* pathsOf(inner, path);
    else yield path;
  }
}

/** The columns that the text of a query tells. Throws a `QueryError` when it tells none. */
export function columnsOf(steps: readonly Step[]): Column[] {
  const last = steps.findLast(({ name }) => name !== 'filter');
  const { start, end } = last ?? (steps.at(-1) as Step);
  const body = last?.function.body;
  const shape = body && (last.name === 'map' ? fixedObject(body) : fixedObjects(body));
  if (!shape) {
    throw new QueryError('A table needs a query that ends in {…} with fixed names.', { start, end });
  }
  const names = new Set<string>();
  const columns: Column[] = [];
  let bytes = 0;
  for (const path of pathsOf(shape)) {
    if (columns.length === QUERY_COLUMNS) {
      throw new QueryError('A table can have at most 10,000 columns', { start, end });
    }
    const name = path.join('.');
    bytes += utf8Length(name);
    if (bytes > QUERY_COLUMN_NAMES_BYTES) {
      throw new QueryError('The names of these columns are too long', { start, end });
    }
    if (names.has(name)) throw new QueryError(`Two columns have the name "${name}"`, { start, end });
    names.add(name);
    columns.push({ path, name });
  }
  return columns;
}

// ------------------------------------------------------------------- lines

export type TableFormat = 'csv' | 'tsv';

/** How the rows of a table are written. */
export interface TableForm {
  format: TableFormat;
  columns: readonly Column[];
  /** Whether a `'` goes before a text that a spreadsheet would run. */
  isGuarded: boolean;
  /** The cell of a value that is not there. */
  missing: string;
}

export const LINE_ENDS: Record<TableFormat, string> = { csv: '\r\n', tsv: '\n' };

const guarded = (text: string, { isGuarded }: TableForm): string =>
  isGuarded && /^[=+\-@]/.test(text) ? `'${text}` : text;

/** The cell of a value, before anything is quoted. */
export function cellOf(value: Value, form: TableForm, json: JsonWriter, budget: Budget): string {
  if (value === undefined) return form.missing;
  if (value === null) return '';
  const read = value instanceof WrittenText ? plain(value, budget) : value;
  return typeof read === 'string' ? guarded(read, form) : json.write(read).text;
}

const TSV_ESCAPES: Record<string, string> = { '\\': '\\\\', '\t': '\\t', '\n': '\\n', '\r': '\\r' };

/** One line of a table, without its end. */
function lineOf(cells: readonly string[], format: TableFormat): string {
  if (format === 'tsv') {
    return cells.map((cell) => cell.replace(/[\\\t\n\r]/g, (sign) => TSV_ESCAPES[sign] ?? sign)).join('\t');
  }
  // Readers pass over an empty line.
  if (cells.length === 1 && cells[0] === '') return '""';
  return cells.map((cell) => (/[",\r\n]/.test(cell) ? `"${cell.replaceAll('"', '""')}"` : cell)).join(',');
}

/** The line of names. */
export const headOf = (form: TableForm): string =>
  lineOf(
    form.columns.map(({ name }) => guarded(name, form)),
    form.format,
  );

/** The line of an output. More than `most` characters break a limit. */
export function rowOf(
  output: Value,
  form: TableForm,
  json: JsonWriter,
  budget: Budget,
  most: number,
): string {
  let length = 0;
  const cells = form.columns.map(({ path }) => {
    let value = output;
    for (const name of path) value = value instanceof Members ? value.members.get(name) : undefined;
    const cell = cellOf(value, form, json, budget);
    length += cell.length;
    if (length > most) throw new Stop();
    return cell;
  });
  return lineOf(cells, form.format);
}
