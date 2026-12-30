// The demo page for the tests of the lists of the filter popup. The popup itself is a small fake
// with the signatures of the plan: a session and a draft.
import { vi } from 'vitest';
import type { DemoOptions } from '../src/demo/server.ts';
import type { FilterDraft } from '../src/filterdraft.ts';
import type { Session } from '../src/session.ts';
import type { TestBackend } from './backend.ts';
import { closePages, openPage } from './panels-page.ts';

export interface FakeDraft {
  text: string;
  state: FilterDraft['state'];
  add: ReturnType<typeof vi.fn<(text: string) => Promise<void>>>;
  replace: ReturnType<typeof vi.fn<(text: string) => Promise<void>>>;
  tree: FilterDraft['tree'];
  wrong: FilterDraft['wrong'];
}

export const WRONG: FilterDraft['state'] = { is: 'wrong', message: 'x', start: 0, end: 1, box: null };

export const fakeDraft = (): FakeDraft => ({
  text: '',
  state: { is: 'empty' },
  add: vi.fn(async () => {}),
  replace: vi.fn(async () => {}),
  tree: { not: false, join: 'and', nodes: [] },
  wrong: null,
});

export async function openLists(
  options: DemoOptions = {},
  prepare: (backend: TestBackend) => void = () => {},
): Promise<{ session: Session; draft: FakeDraft; backend: TestBackend }> {
  const { session, backend } = await openPage(options, prepare);
  return { session, backend, draft: fakeDraft() };
}

export { closePages };
