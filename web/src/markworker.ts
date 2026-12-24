// Runs the patterns of a filter, in a worker of its own: a pattern can take for
// ever, and then the page ends this worker. See `marks.ts`, which talks to it.
import type { MarkAnswer, MarkJob } from './marks.ts';

/** Places that are looked for in one text. */
const PLACES_MAX = 1_000;

const worker = globalThis as unknown as {
  onmessage: (event: MessageEvent<MarkJob>) => void;
  postMessage(answer: MarkAnswer): void;
};

/** `null`: the server knows this pattern, but the browser does not. Then nothing is marked. */
function compile(pattern: string, flags: string): RegExp | null {
  for (const all of [`${flags}gu`, `${flags}g`]) {
    try {
      return new RegExp(pattern, all);
    } catch {}
  }
  return null;
}

function placesIn({ text, patterns }: MarkJob): [start: number, end: number][] {
  const places: [number, number][] = [];
  for (const { pattern, flags } of patterns) {
    const regex = compile(pattern, flags);
    if (!regex) continue;
    for (const { index, 0: hit } of text.matchAll(regex)) {
      if (hit === '') continue;
      const end = index + hit.length;
      const last = places.at(-1);
      if (last?.[1] === index) last[1] = end;
      else if (places.length === PLACES_MAX) return places;
      else places.push([index, end]);
    }
  }
  return places;
}

worker.onmessage = ({ data }) => worker.postMessage({ id: data.id, places: placesIn(data) });
worker.postMessage({ ready: true });
