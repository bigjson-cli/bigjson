import * as terminal from '../../texts/terminal.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { LIMITS } from '../limits.ts';

export default {
  // The files of the demo change only when a test says so, so there is nothing to look
  // after. But a save leads the tab back to this place.
  'view.hint': ({ view: id, anchor, keep }, { tab }) => {
    const view = tab.view(id);
    if (keep && keep.length > LIMITS.keepIds) {
      throw new Refusal('bad_request', terminal.messageUnreadable(terminal.tooManyKeptIds));
    }
    view.hint = { anchor, keep: keep ?? view.hint.keep };
    return {};
  },
} satisfies Handlers;
