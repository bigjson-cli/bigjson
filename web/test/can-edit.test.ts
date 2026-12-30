// @vitest-environment happy-dom
// Whether the page offers editing: not with `--read-only`, and not before the server has said that.
import { afterEach, describe, expect, it } from 'vitest';
import { DemoServer } from '../src/demo/server.ts';
import { Session } from '../src/session.ts';
import { TestBackend, testClient } from './backend.ts';

const open: Session[] = [];
afterEach(() => {
  for (const { client } of open.splice(0)) client.close();
});

describe('canEdit', () => {
  it.each([
    { readOnly: false, canEdit: true },
    { readOnly: true, canEdit: false },
  ])('read-only: $readOnly', async ({ readOnly, canEdit }) => {
    const session = new Session(testClient(new TestBackend(new DemoServer({ samples: [], sessions: [] }))));
    open.push(session);
    // Nobody has said it yet.
    expect(session.canEdit).toBe(false);
    await session.start();
    Object.assign(session.client.hello as object, { readOnly });
    expect(session.canEdit).toBe(canEdit);
  });
});
