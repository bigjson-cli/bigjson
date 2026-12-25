// Views on a chain of stages, for tests that are not about the trees of a server. The demo
// server gets each chain as one condition with the same records, so it needs to know none.
import { vi } from 'vitest';
import type { TabPlace } from '../src/files.ts';
import type { Stage, StageId, ViewSpec } from '../src/protocol/index.ts';
import type { Session } from '../src/session.ts';
import { type TestBackend, until } from './backend.ts';

/** From now on notes what each `view.open` asks for, as the page has sent it. */
export function noteChains(backend: TestBackend): (ViewSpec | null)[] {
  const specs: (ViewSpec | null)[] = [];
  const { reply } = backend;
  backend.reply = (message) => {
    if (message.op !== 'view.open') return reply(message);
    specs.push(structuredClone(message.spec));
    const { spec } = message;
    if (spec?.mode === 'filter' && spec.within) {
      const links = spec.within.map(({ text, rest }) => (rest ? `not (${text})` : `(${text})`));
      message.spec = {
        mode: 'filter',
        text: [...links, ...(spec.text ? [`(${spec.text})`] : [])].join(' and '),
      };
    }
    return reply(message);
  };
  return specs;
}

/** Puts the place on the screen on a stage, with an empty bar, and opens its view. */
export async function putOnStage(
  session: Session,
  stages: Stage[],
  stage: StageId | null,
): Promise<TabPlace> {
  // The server knows nothing of this tree.
  vi.spyOn(session.stages, 'load').mockResolvedValue();
  const place = session.place as TabPlace;
  const filter = stage === null ? null : { text: '', highlights: [], unindexed: [] };
  Object.assign(place, { stages, stage, filter, draft: '' });
  const before = place.windows;
  await session.reload(place.file);
  await until(() => place.windows !== null && place.windows !== before, 'the view of the stage');
  if (filter) await until(() => place.count?.done === true, 'the count of the stage');
  return place;
}
