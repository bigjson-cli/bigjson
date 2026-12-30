// The demo page for the tests of the lists of the filter popup. The popup itself is a small fake
// with the signatures of the plan: a session and a draft.
import { vi } from 'vitest';
import type { DemoOptions } from '../src/demo/server.ts';
import type { Session } from '../src/session.ts';
import type { TestBackend } from './backend.ts';
import { closePages, openPage } from './panels-page.ts';

export interface FakeDraft {
  text: string;
  state: { is: string };
  add: ReturnType<typeof vi.fn<(text: string) => Promise<void>>>;
  setText: ReturnType<typeof vi.fn<(text: string) => Promise<void>>>;
}

export const fakeDraft = (): FakeDraft => ({
  text: '',
  state: { is: 'empty' },
  add: vi.fn(async () => {}),
  setText: vi.fn(async () => {}),
});

export async function openLists(
  options: DemoOptions = {},
  prepare: (backend: TestBackend) => void = () => {},
): Promise<{ session: Session; draft: FakeDraft; backend: TestBackend }> {
  const { session, backend } = await openPage(options, prepare);
  return { session, backend, draft: fakeDraft() };
}

export { closePages };
