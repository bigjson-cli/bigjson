// @vitest-environment happy-dom
// Whether the page offers editing: the server does, and bigjson was not started with `--read-only`.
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
    { editing: true, readOnly: false, canEdit: true },
    { editing: true, readOnly: true, canEdit: false },
    { editing: false, readOnly: false, canEdit: false },
    { editing: false, readOnly: true, canEdit: false },
  ])('editing offered: $editing, read-only: $readOnly', async ({ editing, readOnly, canEdit }) => {
    const session = new Session(testClient(new TestBackend(new DemoServer({ samples: [], sessions: [] }))));
    open.push(session);
    // Nobody has said it yet.
    expect(session.canEdit).toBe(false);
    await session.start();
    Object.assign(session.client.hello as object, { editing, readOnly });
    expect(session.canEdit).toBe(canEdit);
  });
});
