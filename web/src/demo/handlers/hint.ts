import { type Handlers, Refusal } from '../handler.ts';
import { LIMITS } from '../limits.ts';

export default {
  // The files of the demo change only when a test says so, so there is nothing to look
  // after. But a save leads the tab back to this place.
  'view.hint': ({ view: id, anchor, keep }, { tab }) => {
    const view = tab.view(id);
    // not a text: only a page with a fault sends this
    if (keep && keep.length > LIMITS.keepIds) throw new Refusal('bad_request', '`keep` has too many ids');
    view.hint = { anchor, keep: keep ?? view.hint.keep };
    return {};
  },
} satisfies Handlers;
