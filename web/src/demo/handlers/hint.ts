import type { Handlers } from '../handler.ts';
import { LIMITS } from '../limits.ts';

export default {
  // The files of the demo change only when a test says so, so there is nothing to look
  // after. But a save leads the tab back to this place.
  'view.hint': ({ view: id, anchor, keep }, { tab }) => {
    const view = tab.view(id);
    view.hint = { anchor, keep: (keep ?? view.hint.keep).slice(0, LIMITS.keepIds) };
    return {};
  },
} satisfies Handlers;
