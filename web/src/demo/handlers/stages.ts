import { type Handlers, Refusal } from '../handler.ts';
import { conditionOf, joinedText } from '../stages.ts';

export default {
  'stages.get': ({ file, container }, { server }) => ({
    stages: [...server.stages.get(server.file(file), container)],
  }),

  'stages.change': ({ file: id, container, change }, { server, tab }) => {
    const file = server.file(id);
    const before = server.stages.get(file, container);
    const answer = server.stages.change(file, container, change);
    if (server.stages.get(file, container) !== before) {
      const { stages } = answer;
      for (const other of server.tabs) {
        if (other !== tab) other.send({ ev: 'stages.updated', file: id, container, stages });
      }
    }
    return answer;
  },

  'stages.text': ({ within }) => {
    const text = joinedText(within);
    try {
      conditionOf(text, []);
    } catch (error) {
      if (!(error instanceof Refusal)) throw error;
      throw new Refusal('filter', 'This chain is too long for one filter');
    }
    return { text };
  },
} satisfies Handlers;
