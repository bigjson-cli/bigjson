import * as texts from '../../texts/stages.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { checkChain, conditionOf, joinedText, noFilter } from '../stages.ts';
import { follow } from './view.ts';

export default {
  'stages.get': ({ file, container }, { server }) => ({
    stages: [...server.stages.get(server.file(file), container)],
  }),

  'stages.change': ({ file: id, container, change }, { server, tab }) => {
    const file = server.file(id);
    const before = server.stages.get(file, container);
    const answer = server.stages.change(file, container, change, () => {
      server.checkReached(file, container);
      return follow(file.root, container);
    });
    if (server.stages.get(file, container) !== before) {
      const { stages } = answer;
      for (const other of server.tabs) {
        if (other !== tab) other.send({ ev: 'stages.updated', file: id, container, stages });
      }
    }
    return answer;
  },

  'stages.text': ({ within }) => {
    checkChain(within);
    if (within.length === 0) throw noFilter();
    const text = joinedText(within);
    try {
      conditionOf(text, []);
    } catch (error) {
      if (!(error instanceof Refusal)) throw error;
      throw new Refusal('filter', texts.tooLongForOneFilter);
    }
    return { text };
  },
} satisfies Handlers;
