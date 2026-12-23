// Background work that must never touch the page's frame rate: the field
// profile, and the counting pass over a container.
import { ChangeLog } from './changes.js';
import { containerAt, datasetById } from './data.js';
import { makePredicate } from './predicate.js';
import { profileContainer } from './profile.js';
import { RecordView } from './view.js';

const COUNT_LIMIT = 1_000_000; // records one pass visits in the preview
const SLICE = 40; // ms between checks for a newer request
const REPORT_EVERY = 120; // ms
export const TICKS = 400; // match density is reported in this many parts of the file

let newestCount = 0;

/** The records as the page sees them, edits included. */
function openView({ dataset, scope, changes, spec = null }) {
  const container = containerAt(datasetById(dataset), scope);
  return new RecordView(container, new ChangeLog(changes).overlay(scope), makePredicate(spec));
}

const nextTask = () => new Promise((resolve) => setTimeout(resolve, 0));

async function count(request) {
  const ticket = ++newestCount;
  const view = openView(request);
  const last = Math.min(view.total, COUNT_LIMIT);
  const started = performance.now();
  const ticks = new Array(TICKS).fill(0);
  const kinds = {};
  let matched = 0;
  let reported = 0;

  const visit = (id) => {
    const found = view.inspect(id);
    if (!found) return;
    for (const kind of found.kinds) kinds[kind] = (kinds[kind] ?? 0) + 1;
    if (!found.pass) return;
    matched++;
    ticks[Math.floor((id / view.total) * TICKS)]++;
  };
  const report = (visited, done) => self.postMessage({
    id: request.id,
    done,
    result: { matched, visited, target: last, elapsed: performance.now() - started, limited: last < view.total, ticks: [...ticks], kinds: { ...kinds } },
  });

  for (const id of view.inserted) if (id < last) visit(id);
  let at = 0;
  while (at < last) {
    const sliceEnd = performance.now() + SLICE;
    while (at < last && performance.now() < sliceEnd) for (const end = Math.min(last, at + 200); at < end; at++) visit(at);
    if (performance.now() - reported > REPORT_EVERY) {
      reported = performance.now();
      report(at, false);
    }
    await nextTask();
    if (ticket !== newestCount) return; // a newer request, or a cancel
  }
  report(last, true);
}

const JOBS = {
  count,
  cancel: () => newestCount++,
  profile(request) {
    const view = openView(request);
    self.postMessage({ id: request.id, done: true, result: profileContainer({ count: view.total, get: (id) => view.record(id) }) });
  },
};

self.onmessage = ({ data }) => JOBS[data.job](data);
