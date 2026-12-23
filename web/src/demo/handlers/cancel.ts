import type { Handlers } from '../handler.ts';

export default {
  // A request that is done, or was never sent, is no error: the page cannot know
  // that the answer is already on its way. A stopped `view.open` ends in another
  // way, by a `view.count`: that belongs to the count, which the demo has not yet.
  cancel: ({ target }, { tab }) => {
    tab.stop(target, ['view.window', 'record.get', 'save', 'save.as', 'export']);
    return {};
  },
} satisfies Handlers;
