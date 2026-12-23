// Number, percentage and size formatting used all over the UI.

const WHOLE = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });

export const formatCount = (value) => WHOLE.format(value);

/** 0.0312 -> "3.1%". Never rounds a rare share down to 0 or up to 100. */
export function formatPercent(share, digits = 1) {
  const percent = share * 100;
  if (percent === 0 || percent === 100) return `${percent}%`;
  const smallest = 10 ** -digits;
  if (percent < smallest) return `<${smallest}%`;
  if (percent > 100 - smallest) return `>${(100 - smallest).toFixed(digits)}%`;
  return `${percent.toFixed(digits).replace(/\.0+$/, '')}%`;
}

/** A share estimated from a sample. "All of them" needs no sign. */
export const formatShare = (share) => (share === 1 ? '100%' : `≈${formatPercent(share)}`);

/** An estimated share: a percentage, or a count when the share is tiny. */
export function formatEstimate(share, total) {
  return share < 0.001 ? `≈${formatCount(Math.max(1, Math.round(share * total)))}` : `≈${formatPercent(share)}`;
}

export function formatBytes(bytes) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let unit = 0;
  while (bytes >= 1000 && unit < units.length - 1) {
    bytes /= 1000;
    unit++;
  }
  return `${bytes >= 100 || unit === 0 ? Math.round(bytes) : bytes.toFixed(1)} ${units[unit]}`;
}

/** "38,412 match · 1.92%", or the running number while the pass goes on. */
export function formatMatches(count, verb = 'match') {
  if (count.running) return `${formatCount(count.matched)} so far`;
  return `${formatCount(count.matched)} ${verb} · ${formatPercent(count.matched / Math.max(1, count.visited), 2)}`;
}

export const formatSeconds = (ms) => `${(ms / 1000).toFixed(1)} s`;

export const plural = (count, one, many = `${one}s`) => `${formatCount(count)} ${count === 1 ? one : many}`;
