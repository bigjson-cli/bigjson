// How numbers, sizes, shares and times are written, everywhere in the UI.
import { data, type Text } from './text.ts';

const WHOLE = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });

export const formatCount = (value: number): string => WHOLE.format(value);

/**
 * A number of a file, given as its text: only the thousands are marked. It never
 * becomes a JavaScript number, so no digit is lost.
 */
export const formatNumber = (text: string): string =>
  text.replace(/^-?\d+/, (whole) => whole.replace(/\B(?=(?:\d{3})+$)/g, ','));

/** 0.0312 -> "3.1%". Never rounds a rare share down to 0 or up to 100. */
export function formatPercent(share: number, digits = 1): string {
  const percent = share * 100;
  if (percent === 0 || percent === 100) return `${percent}%`;
  const smallest = 10 ** -digits;
  if (percent < smallest) return `<${smallest}%`;
  if (percent > 100 - smallest) return `>${(100 - smallest).toFixed(digits)}%`;
  const written = percent.toFixed(digits);
  // Zeros at the end say nothing: up to so many decimals.
  return `${digits > 0 ? written.replace(/\.?0+$/, '') : written}%`;
}

/** A share estimated from a sample. "All of them" needs no sign. */
export const formatShare = (share: number): string => (share === 1 ? '100%' : `≈${formatPercent(share)}`);

/** An estimated share: a percentage, or a count when the share is tiny. */
export const formatEstimate = (share: number, total: number): string =>
  share < 0.001 ? `≈${formatCount(Math.max(1, Math.round(share * total)))}` : `≈${formatPercent(share)}`;

/** 3000000 -> "3 MB", 41300000 -> "41.3 MB". 1 KB has 1,000 bytes. */
export function formatBytes(bytes: number): string {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let size = bytes;
  let unit = 0;
  // What would be written as 1000 is 1 of the next unit.
  while (size >= 999.5 && unit < units.length - 1) {
    size /= 1000;
    unit += 1;
  }
  const written = size >= 100 || unit === 0 ? `${Math.round(size)}` : size.toFixed(1);
  return `${written.replace(/\.0$/, '')} ${units[unit]}`;
}

/**
 * A size and its limit for one sentence. When both would read the same, they are written to the
 * byte: "1,048,577 B" and "1,048,576 B".
 */
export function bytesApart(one: number, other: number): [Text, Text] {
  const isSame = one !== other && formatBytes(one) === formatBytes(other);
  const write = (value: number): Text => data(isSame ? `${formatCount(value)} B` : formatBytes(value));
  return [write(one), write(other)];
}

export const formatSeconds = (ms: number): string => `${(ms / 1000).toFixed(1)} s`;

export const plural = (count: number, one: string, many = `${one}s`): string =>
  `${formatCount(count)} ${count === 1 ? one : many}`;

/** A text for the page: a long one is cut, the whole stays with whoever uses it. */
export function cut(text: string, length: number): string {
  if (text.length <= length) return text;
  // Not between the two halves of a character.
  return `${text.slice(0, length).replace(/[\ud800-\udbff]$/, '')}…`;
}

/** What a reader takes for one sign: a letter with its accents, or a family that is one picture. */
const signs = new Intl.Segmenter();

/** As `cut`, but between two signs. A sign that is longer than all of it is cut through. */
function cutSigns(text: string, length: number): string {
  if (text.length <= length) return text;
  const at = signs.segment(text).containing(length)?.index ?? 0;
  return at > 0 ? `${text.slice(0, at)}…` : cut(text, length);
}

/**
 * A name or a filter as it stands on the page: cut, and without what is no sign there or
 * turns the direction of the text around it. The marks `U+061C`, `U+200E` and `U+200F`
 * stay, as names in Arabic or Hebrew hold them: they act only inside the part that they are
 * in, so where a name stands in a sentence it is isolated from the rest of it.
 */
export const shownText = (text: string, length: number): string =>
  cutSigns(text, length)
    .replace(/[\t\n\r]/g, ' ')
    .replace(/[\p{Cc}\u2028-\u202e\u2066-\u2069]/gu, '\ufffd');
