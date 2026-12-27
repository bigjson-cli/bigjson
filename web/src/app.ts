import type { Backend } from './backend.ts';
import { createClient } from './client.ts';
import { mountDataView } from './dataview.ts';
import { $ } from './dom.ts';
import { buildLayout } from './layout.ts';
import { mountPanels } from './panels.ts';
import { wouldLoseChanges } from './saveas.ts';
import { Session } from './session.ts';

/** Puts the page into `root`, the empty `<body>`, and connects it. */
export function startApp(root: HTMLElement, backend: Backend): Session {
  buildLayout(root);
  const session = new Session(createClient(backend));
  session.attach(mountDataView($('viewport'), session));
  mountPanels(session);
  window.addEventListener('beforeunload', (event) => {
    if (wouldLoseChanges(session)) event.preventDefault();
  });
  session.start();
  return session;
}
