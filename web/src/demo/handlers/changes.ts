import type { Handlers } from '../handler.ts';
import { follow, indexOfStep } from './view.ts';

export default {
  'change.add': ({ file: id, change, rev }, { server, tab, afterAnswer }) => {
    const file = server.file(id);
    server.pending.checkSeen(file, rev);
    const view = change.kind === 'bulk' ? tab.view(change.view) : null;
    const { answer, tell } = server.pending.add(file, change, view);
    afterAnswer(tell);
    return answer;
  },

  'change.undo': ({ file, seq }, { server, afterAnswer }) => {
    afterAnswer(server.pending.step(server.file(file), seq === undefined ? 'undo' : { undo: seq }));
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

  'change.revert': ({ file, seq, rev }, { server, afterAnswer }) => {
    server.pending.checkSeen(server.file(file), rev);
    afterAnswer(server.pending.step(server.file(file), { revert: seq }));
    return {};
  },

  'change.list': ({ file, before }, { server }) => server.pending.list(server.file(file), before),

  // As an export: nothing is written in truth.
  'changes.export': ({ file }, { server }) => {
    server.file(file);
    return { download: 'demo' };
  },

  'container.find': ({ file, container, record, path, rev }, { server }) => {
    server.pending.checkSeen(server.file(file), rev);
    return { container: server.pending.find(server.file(file), container, record, path) };
  },

  'container.named': ({ file, name }, { server }) => {
    const { root } = server.file(file);
    const at = root.kind === 'object' ? indexOfStep(root, name) : null;
    const container = [at === null ? '' : root.record(at).id];
    follow(root, container); // refuses what is no list and no object
    return { container };
  },

  // A newer one ends the older ones of its tab: `DemoTab.receive`.
  'bulk.preview': ({ view, action }, { server, tab }) => server.pending.preview(tab.view(view), action),
} satisfies Handlers;
