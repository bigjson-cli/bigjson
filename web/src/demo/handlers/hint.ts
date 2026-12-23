import type { Handlers } from '../handler.ts';

export default {
  // The files of the demo never change, so there is nothing to look after. But a
  // view that is not open any more is told, as by the real server.
  'view.hint': ({ view }, { tab }) => {
    tab.view(view);
    return {};
  },
} satisfies Handlers;
