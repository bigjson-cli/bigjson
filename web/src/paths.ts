// Paths to containers and values. See the design spec, section 5.
import type { ContainerPath, ExportFormat, ValuePath, ViewKind, ViewRecord } from './protocol/index.ts';

/**
 * The path of a value inside a record of the container at `path`. Only a record
 * of the file itself is named by its id; any other by its position or its key.
 *
 * `null` when `record.number` or `record.key`, which the rule needs, is not known.
 */
export function pathInside(
  path: ContainerPath,
  kind: ViewKind,
  record: ViewRecord,
  steps: ValuePath,
): ContainerPath | null {
  if (path.length === 0) return [record.id, ...steps];
  if (kind === 'list') return record.number === null ? null : [...path, record.number - 1, ...steps];
  return record.key === undefined ? null : [...path, record.key, ...steps];
}

const WORD = /^[\p{L}_][\p{L}\p{N}_]*$/u;
/** Words of the filter language: as a name they need a dot before them. */
const RESERVED = new Set(
  // not a text: the words of the filter language
  'and or not in is contains icontains startswith endswith matches true false null'.split(' '),
);

/** Path text as in the Conditions reference, 2.2: `user.email`, `items[0]`, `."user-agent"`. */
export function pathText(steps: ValuePath): string {
  let text = '';
  for (const step of steps) {
    if (typeof step === 'number') text += `[${step}]`;
    else if (!WORD.test(step)) text += `.${JSON.stringify(step)}`;
    else text += text !== '' || RESERVED.has(step.toLowerCase()) ? `.${step}` : step;
  }
  return text || '.';
}

/**
 * The name of an open file. When another one has the same, with so many of its folders that the two
 * can be told apart: `one/users.jsonl`.
 */
export function nameAmong(
  { info: { name, path } }: { info: { name: string; path: string } },
  open: readonly { info: { name: string; path: string } }[],
): string {
  const others = open.flatMap(({ info }) => (info.name === name && info.path !== path ? [info.path] : []));
  // That of a copy is not the end of its path, which means nothing to the user.
  if (others.length === 0 || !path.endsWith(name)) return name;
  const isSign = (at: number) => path[at] === '/' || path[at] === '\\';
  for (let at = path.length - name.length - 2; at >= 0; at--) {
    const end = path.slice(at + 1);
    if (isSign(at) && !others.some((other) => other.endsWith(path.slice(at)))) return end;
  }
  return path;
}

/**
 * The name of an export of a file, as the server calls a download: without its last
 * extension, whatever it is (a name that is only one stays), then `.filtered` when the view
 * has a filter and `.export` when it has none, then the ending of the format.
 */
export function suggestedName(name: string, format: ExportFormat, isFiltered: boolean): string {
  const dot = name.lastIndexOf('.');
  return `${dot > 0 ? name.slice(0, dot) : name}.${isFiltered ? 'filtered' : 'export'}.${format}`;
}
