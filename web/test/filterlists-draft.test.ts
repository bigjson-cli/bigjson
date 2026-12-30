// @vitest-environment happy-dom
// The lists on the real draft of the popup, with the demo server behind it.
import { afterEach, describe, expect, it } from 'vitest';
import { formOf } from '../src/demo/form.ts';
import { FilterDraft } from '../src/filterdraft.ts';
import { filterLists } from '../src/filterlists.ts';
import type { ProfileGetAnswer } from '../src/protocol/index.ts';
import { until } from './backend.ts';
import { closePages, openLists } from './lists-page.ts';

afterEach(closePages);

const profile: ProfileGetAnswer = {
  fields: [],
  suggestions: [{ group: 'values', text: 'level == "error"', share: 0.5, field: 'level' }],
  sampled: 100,
  whole: true,
};

async function popup() {
  const page = await openLists({}, (backend) => {
    backend.reply = ({ op }) => (op === 'profile.get' ? profile : undefined);
  });
  const { session } = page;
  const draft = new FilterDraft({
    analyze: async (text, cursor) => {
      const place = session.place;
      if (!place) return null;
      const fields = { file: place.file.info.id, container: place.path, text, cursor, tree: true };
      const answer = await session.client.request('analyze', fields).catch(() => null);
      if (!answer) return null;
      // The demo's handler does not send the tree yet (part v3a): its own function gives it here.
      const tree = formOf(text);
      return tree ? { ...answer, tree } : answer;
    },
    changed: () => part.changed(),
  });
  const part = filterLists({ session, draft });
  part.changed();
  const use = () => part.host.querySelector<HTMLButtonElement>('.list button.use');
  await until(() => use() !== null, 'the suggestion');
  const add = async (shiftKey = false) => {
    use()?.dispatchEvent(new MouseEvent('click', { bubbles: true, shiftKey }));
    await until(() => draft.text.includes('level'), 'the filter');
  };
  return { ...page, part, draft, add };
}

describe('suggested adds with and', () => {
  it('to an empty draft', async () => {
    const { draft, add, session } = await popup();
    await add();
    expect(draft.text).toBe('level == "error"');
    expect(session.place?.filter).toBeNull();
  });

  it.each([false, true])('to an or, which becomes a level of its own (shift %s)', async (shift) => {
    const { draft, add } = await popup();
    await draft.setText('a == 1 or b == 2');
    await add(shift);
    expect(draft.text).toBe('(\n  a == 1\n  or b == 2\n)\nand level == "error"');
  });
});
