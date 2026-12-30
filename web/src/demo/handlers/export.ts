// `export` and `export.preview`. Nothing is written in truth: an export only counts.
import type { ExportAnswer, ExportPreviewAnswer, PreviewEnd } from '../../protocol/index.ts';
import * as files from '../../texts/files.ts';
import * as paths from '../../texts/paths.ts';
import * as saving from '../../texts/saving.ts';
import * as terminal from '../../texts/terminal.ts';
import { wholeText } from '../containers.ts';
import { type Call, type Handlers, Refusal } from '../handler.ts';
import type { Index } from '../indexing.ts';
import { PREVIEW_OUTPUTS, PREVIEW_RECORDS, PREVIEW_TEXT_BYTES, TALLY_FILES } from '../limits.ts';
import type { DemoRow, DemoRows } from '../overlay.ts';
import { matches } from '../passes.ts';
import { profileLists } from '../profile.ts';
import { queryFromFields } from '../queries/analysis.ts';
import { QueryError } from '../queries/lexer.ts';
import { isAll } from '../queries/parser.ts';
import { type ExportSettings, type Outcome, openExport } from '../queries/run.ts';
import { refuseOwnFolder } from '../saving.ts';
import type { DemoServer, DemoTab, DemoView } from '../server.ts';
import { cutToBytes, utf8Length } from '../text.ts';
import { newFile, noteExport } from './fs.ts';
import { profileOf } from './query.ts';

/** So long the records are worked on in one go, in milliseconds. A query can take long for each. */
const WORK_MS = 50;

// ------------------------------------------------------- what is made of a record

/** What becomes of the records. */
interface Plan {
  outcomeOf(row: DemoRow): Outcome;
  /** The text of an export with these outputs. */
  textOf(outputs: readonly string[]): string;
  /** The records are written as they are: there is no query, and no table. */
  isPlain: boolean;
}

const isTable = ({ format }: ExportSettings): boolean => format === 'csv' || format === 'tsv';
const hasNoQuery = ({ query = '' }: ExportSettings): boolean => isAll(query);
/** A table without a query has the fields as its columns. */
const needsFields = (settings: ExportSettings): boolean => isTable(settings) && hasNoQuery(settings);

/** Reads the settings. Throws a `Refusal`. */
function planOf(settings: ExportSettings): Plan {
  const isPlain = hasNoQuery(settings) && !isTable(settings);
  const { outputsOf, textOf } = refusing(() => openExport(settings));
  const outcomeOf = ({ record, key: place }: DemoRow): Outcome => {
    const { key, valid } = record;
    // A new record has no number until it is saved.
    const number = typeof place === 'number' ? place + 1 : undefined;
    const text = wholeText(record);
    // As it is, a record is written whatever its size is.
    if (isPlain && settings.format === 'json') return valid === false ? 'broken' : [text ?? record.text];
    if (text === null) return isPlain ? [record.text] : 'failed';
    return outputsOf({ text, ...(number !== undefined && { number }), ...(key !== undefined && { key }) });
  };
  return { outcomeOf, textOf, isPlain };
}

/** The plan of a table without a query, from the records that are known. */
function planFromFields(sources: readonly Source[], settings: ExportSettings): Plan {
  const [first] = sources;
  const profile =
    first && sources.length === 1
      ? profileOf(first.rows, first.rev, first.index.records)
      : profileLists(sources.map(({ rows, index }) => ({ rows, count: index.records })));
  return planOf({ ...settings, query: refusing(() => queryFromFields(profile)) });
}

function refusing<T>(work: () => T): T {
  try {
    return work();
  } catch (error) {
    if (error instanceof QueryError) throw new Refusal(error.code, error.message, error.span);
    throw error;
  }
}

// ------------------------------------------------------------------- the records

/** What is written: the records as they looked when it began. A save does not touch them. */
interface Source {
  rows: DemoRows;
  rev: number;
  index: Index;
  filter: DemoView['filter'];
}

const sourceOf = (server: DemoServer, { file, path, container, filter }: DemoView): Source => {
  // One that is gone is refused.
  server.pending.rowsThere(file, path);
  const rows = server.pending.copyOf(file, path);
  return { rows, rev: file.rev, index: server.index(file, path, container), filter };
};

/**
 * Shows the records of a view, in their order, until `see` says no. `isMatch` is `null` for a
 * record that the filter cannot test. It tests all of them itself, so it needs no count.
 *
 * @param ends  resolves when there is no more time. With it the first records come at once
 */
async function walk(
  { rows, index, filter }: Source,
  { server, signal }: Call,
  see: (row: DemoRow, isMatch: true | null) => boolean,
  ends?: Promise<void>,
): Promise<'all' | 'stopped' | 'time'> {
  const { container } = rows;
  let isOver = false;
  const over = ends?.then(() => {
    isOver = true;
  });
  /** Waits, and says whether to go on. */
  const goesOnAfter = async (turn: Promise<void>): Promise<boolean> => {
    await (over ? Promise.race([turn, over]) : turn);
    // It is answered with this already. No file is left.
    if (signal.aborted) throw new Refusal('cancelled', files.stopped);
    return !isOver;
  };

  let toTest = ends ? server.pace.recordsAtOnce : 0;
  let begun = performance.now();
  /** Those that are marked deleted do not leave the file. */
  const show = (row: DemoRow | null): boolean => {
    if (!row || row.state === 'deleted') return true;
    const isMatch = filter ? matches(filter, row) : true;
    return isMatch === false || see(row, isMatch);
  };
  const showNews = (at: number) => rows.newsAfter(at).every((id) => show(rows.newRow(id)));
  if (!showNews(-1)) return 'stopped';
  for (let at = 0; !index.done || at < container.count; ) {
    const isKnown = at < index.records;
    if (!isKnown || toTest === 0) {
      if (!(await goesOnAfter(isKnown ? server.pace.next() : index.next(signal)))) return 'time';
      toTest = server.pace.records;
      begun = performance.now();
    } else if (performance.now() - begun > WORK_MS) {
      if (!(await goesOnAfter(new Promise((resolve) => setTimeout(resolve))))) return 'time';
      begun = performance.now();
    }
    for (const last = Math.min(at + toTest, index.records); at < last; ) {
      if (!show(rows.at(at)) || !showNews(at)) return 'stopped';
      at += 1;
      toTest -= 1;
      if (performance.now() - begun > WORK_MS) break;
    }
  }
  return 'all';
}

// --------------------------------------------------------------------- a preview

/** What stands between two outputs, or ends each, in bytes. */
const BETWEEN = { jsonl: 1, json: 2, csv: 2, tsv: 1 };
const CUT = '…';

/** The text of a preview. */
class Shown {
  readonly #format: ExportSettings['format'];
  readonly #textOf: Plan['textOf'];
  readonly #outputs: string[] = [];
  /** Where each of them begins, in bytes. */
  readonly #starts: number[] = [];
  #bytes: number;

  constructor(format: ExportSettings['format'], { textOf }: Plan) {
    this.#format = format;
    this.#textOf = textOf;
    this.#bytes = utf8Length(this.#beginning());
  }

  get isFull(): boolean {
    return this.#outputs.length >= PREVIEW_OUTPUTS || this.#bytes >= PREVIEW_TEXT_BYTES;
  }

  add(outputs: readonly string[]): void {
    for (const output of outputs.slice(0, PREVIEW_OUTPUTS - this.#outputs.length)) {
      const isFirst = this.#outputs.length === 0;
      this.#starts.push(this.#bytes);
      this.#outputs.push(output);
      this.#bytes += utf8Length(output) + (isFirst && this.#format === 'json' ? 0 : BETWEEN[this.#format]);
    }
  }

  /** The start of an export with these outputs, up to the end of the last one. */
  #beginning(): string {
    return this.#format === 'json' ? `[\n${this.#outputs.join(',\n')}` : this.#textOf(this.#outputs);
  }

  /** @param isAll  no more outputs come */
  answer(isAll: boolean): Pick<ExportPreviewAnswer, 'text' | 'outputs'> {
    const isWhole = isAll && this.#outputs.length === 0;
    const text = isWhole ? this.#textOf([]) : this.#beginning();
    if (utf8Length(text) <= PREVIEW_TEXT_BYTES) return { text, outputs: this.#outputs.length };
    const start = cutToBytes(text, PREVIEW_TEXT_BYTES - utf8Length(CUT));
    const end = utf8Length(start);
    return { text: start + CUT, outputs: this.#starts.filter((at) => at < end).length };
  }
}

// ------------------------------------------------------------------ the requests

/** The whole path of the file to be written. */
function targetOf(server: DemoServer, given: string, overwrite: boolean): string {
  const { path, hasFolder, isFolder, exists } = newFile(server, given);
  refuseOwnFolder(path);
  if (!hasFolder) {
    throw new Refusal('not_found', paths.notAFolder(given.slice(0, given.lastIndexOf('/')) || '/'));
  }
  const name = path.slice(path.lastIndexOf('/') + 1);
  if (server.files.some((open) => open.path === path)) {
    throw new Refusal('write_failed', saving.targetIsOpen(name));
  }
  if (exists && !overwrite) throw new Refusal('exists', files.exists(name));
  if (isFolder) throw new Refusal('write_failed', files.cannotBeWritten(path, files.aFolder));
  return path;
}

/** The views of an export, in the order of its records. */
function viewsOf(tab: DemoTab, ids: readonly number[]): DemoView[] {
  const views = ids.map((id) => tab.view(id));
  if (views.length > TALLY_FILES || new Set(ids).size < ids.length) {
    // not a text: no page of ours asks for it
    throw new Refusal('bad_request', terminal.messageUnreadable('too many views, or one of them twice'));
  }
  return views;
}

export default {
  export: async (
    { view: id, more = [], path, overwrite = false, ...settings },
    call,
  ): Promise<ExportAnswer> => {
    const { server, tab, signal } = call;
    const sources = viewsOf(tab, [id, ...more]).map((view) => sourceOf(server, view));
    let plan = needsFields(settings) ? null : planOf(settings);
    const target = path === undefined ? null : targetOf(server, path, overwrite);
    if (!plan) {
      // The columns are those of the best sample.
      for (const { index } of sources) while (!index.done) await index.next(signal);
      plan = planFromFields(sources, settings);
    }

    const { outcomeOf } = plan;
    let [records, skipped, failed] = [0, 0, 0];
    let firstFailed: number | undefined;
    const see = (row: DemoRow, isMatch: true | null) => {
      // The filter cannot test it for its size, so nobody knows whether it belongs there.
      const outcome = isMatch ? outcomeOf(row) : 'failed';
      if (outcome === 'broken') skipped += 1;
      else if (outcome !== 'failed') records += outcome.length;
      else {
        failed += 1;
        if (typeof row.key === 'number') firstFailed ??= row.key + 1;
      }
      return true;
    };
    // One file after the other.
    for (const source of sources) await walk(source, call, see);
    const counts = { records, skipped, failed, ...(firstFailed !== undefined && { firstFailed }) };
    if (target === null) return { ...counts, download: 'demo' };
    noteExport(server, target);
    return { ...counts, path: target };
  },

  // A newer one ends the older ones of its tab: `DemoTab.receive`.
  'export.preview': async ({ view: id, ...settings }, call): Promise<ExportPreviewAnswer> => {
    const { server, tab, signal } = call;
    const source = sourceOf(server, tab.view(id));
    const ends = server.previewEnds();
    let [looked, skipped, failed] = [0, 0, 0];
    let plan: Plan;
    if (needsFields(settings)) {
      // The fields that are known now. An export waits for all records.
      const { index } = source;
      let isOver = false;
      const over = ends.then(() => {
        isOver = true;
      });
      while (!index.done && index.records === 0 && !isOver) await Promise.race([index.next(signal), over]);
      if (isOver) return { text: '', outputs: 0, looked, skipped, failed, end: 'time' };
      plan = planFromFields([source], settings);
    } else {
      plan = planOf(settings);
    }

    const { outcomeOf } = plan;
    const shown = new Shown(settings.format, plan);
    const end = await walk(
      source,
      call,
      (row, isMatch) => {
        if (isMatch === null) {
          // As an export counts it. It is none of the records of the view.
          if (looked < PREVIEW_RECORDS) failed += 1;
          return true;
        }
        // One more than are looked at: so it is known whether these are all.
        if (looked === PREVIEW_RECORDS || shown.isFull) return false;
        looked += 1;
        const outcome = outcomeOf(row);
        if (outcome === 'broken') skipped += 1;
        else if (outcome === 'failed') failed += 1;
        else shown.add(outcome);
        return !shown.isFull;
      },
      ends,
    );
    const isLimited = end === 'stopped' || (end === 'time' && looked === PREVIEW_RECORDS);
    const why: PreviewEnd = isLimited ? 'limit' : end === 'all' ? 'all' : 'time';
    return { ...shown.answer(why === 'all'), looked, skipped, failed, end: why };
  },
} satisfies Handlers;
