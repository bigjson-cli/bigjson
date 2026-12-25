import type { Handlers } from '../handler.ts';
import { joinedText } from '../stages.ts';

export default {
  'stages.get': ({ file, container }, { server }) => ({
    stages: server.stages.get(server.file(file), container),
  }),

  'stages.change': ({ file, container, change }, { server }) =>
    server.stages.change(server.file(file), container, change),

  'stages.text': ({ within }) => ({ text: joinedText(within) }),
} satisfies Handlers;
