import type { Handlers } from '../handler.ts';

export default {
  'change.add': ({ file: id, change }, { server, tab, afterAnswer }) => {
    const file = server.file(id);
    const view = change.kind === 'bulk' ? tab.view(change.view) : null;
    const { answer, tell } = server.pending.add(file, change, view);
    afterAnswer(tell);
    return answer;
  },

  'change.undo': ({ file }, { server, afterAnswer }) => {
    afterAnswer(server.pending.step(server.file(file), 'undo'));
    return {};
  },

  'change.redo': ({ file }, { server, afterAnswer }) => {
    afterAnswer(server.pending.step(server.file(file), 'redo'));
    return {};
  },

  'change.discard': ({ file }, { server, afterAnswer }) => {
    afterAnswer(server.pending.step(server.file(file), 'discard'));
    return {};
  },

  'change.revert': ({ file, seq }, { server, afterAnswer }) => {
    afterAnswer(server.pending.step(server.file(file), { revert: seq }));
    return {};
  },

  'change.list': ({ file, before }, { server }) => server.pending.list(server.file(file), before),

  // As an export: nothing is written in truth.
  'changes.export': ({ file }, { server }) => {
    server.file(file);
    return { download: 'demo' };
  },

  'container.find': ({ file, container, record, path }, { server }) => ({
    container: server.pending.find(server.file(file), container, record, path),
  }),

  // A newer one ends the older ones of its tab: `DemoTab.receive`.
  'bulk.preview': ({ view, action }, { server, tab }) => server.pending.preview(tab.view(view), action),
} satisfies Handlers;
