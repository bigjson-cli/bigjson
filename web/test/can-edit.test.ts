// @vitest-environment happy-dom
// Whether the page offers editing: not before the server has answered.
import { expect, it } from 'vitest';
import { DemoServer } from '../src/demo/server.ts';
import { Session } from '../src/session.ts';
import { TestBackend, testClient } from './backend.ts';

it('the page offers editing when the server has answered', async () => {
  const session = new Session(testClient(new TestBackend(new DemoServer({ samples: [], sessions: [] }))));
  expect(session.canEdit).toBe(false);
  await session.start();
  expect(session.canEdit).toBe(true);
  session.client.close();
});
