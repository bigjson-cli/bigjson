// Keeps a finished or running count right after a few records were edited,
// without going over the file again. No DOM.

/**
 * Records that differ between two lists of pending changes, in one container.
 * @returns {number[] | null} ids, or null when a bulk change came or went:
 *          that can touch any record, so everything must be counted again
 */
export function touchedRecords(before, after, scope) {
  const [old, now] = [new Set(before), new Set(after)];
  const changed = [...before.filter((change) => !now.has(change)), ...after.filter((change) => !old.has(change))]
    .filter((change) => change.scope === scope);
  return changed.some((change) => change.type === 'bulk') ? null : [...new Set(changed.map((change) => change.id))];
}

/**
 * The count as if it had been made on `view`.
 * @param raw      what the worker reports, see worker.js; it counts `basis`
 * @param basis    the RecordView as it was when that count started
 * @param view     the RecordView now
 * @param touched  ids of all records edited since
 */
export function adjustCount(raw, basis, view, touched) {
  if (!raw?.ticks || !touched.size) return raw; // no ticks: nothing was counted yet
  const count = { ...raw, ticks: [...raw.ticks], kinds: { ...raw.kinds } };
  const add = (found, id, sign) => {
    if (!found) return;
    for (const kind of found.kinds) {
      count.kinds[kind] = (count.kinds[kind] ?? 0) + sign;
      if (!count.kinds[kind]) delete count.kinds[kind];
    }
    if (!found.pass) return;
    count.matched += sign;
    count.ticks[Math.floor((id / view.total) * count.ticks.length)] += sign;
  };
  for (const id of touched) {
    // The worker counts inserted records (fractions) first, the others in order.
    if (id >= raw.target || (Number.isInteger(id) && id >= raw.visited)) continue;
    add(basis.inspect(id), id, -1);
    add(view.inspect(id), id, 1);
  }
  return count;
}
