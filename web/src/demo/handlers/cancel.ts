import type { Handlers } from '../handler.ts';

export default {
  // A request that is done, or was never sent, is no error: the page cannot know
  // that the answer is already on its way. A stopped `view.open` ends in another
  // way, by a `view.count`: its count is stopped, also long after the answer.
  cancel: ({ target }, { tab }) => {
    tab.stop(target, ['view.window', 'record.get', 'save', 'save.as', 'export', 'export.preview']);
    for (const { openedBy, count } of tab.views.values()) if (openedBy === target) count?.stop();
    return {};
  },
} satisfies Handlers;
