import * as terminal from '../../texts/terminal.ts';
import { type Call, type Handlers, Refusal } from '../handler.ts';

/** Tells every tab about the files and the open session, after the answer. */
const tellAll = ({ server, afterAnswer }: Call) =>
  afterAnswer(() => {
    server.tellFiles();
    server.sendToAll({ ev: 'session.updated', session: server.sessions.opened });
  });

export default {
  'session.list': (_, { server }) => ({
    folder: server.sessions.folder,
    sessions: server.sessions.list(),
  }),

  'session.open': ({ session, force = false }, call) => {
    const { sessions } = call.server;
    if (session === undefined) {
      // not a text: the words of the library with which the program reads a message
      throw new Refusal('bad_request', terminal.messageUnreadable('missing field `session`'));
    }
    if (sessions.open(session, force, call.tab)) tellAll(call);
    return { session: sessions.opened };
  },

  'session.create': ({ name, files, force = false }, call) => {
    const { sessions } = call.server;
    sessions.create(name, files, force, call.tab);
    tellAll(call);
    return { session: sessions.opened };
  },

  'session.rename': ({ session, name }, { server, afterAnswer }) => {
    if (server.sessions.rename(session, name)) {
      afterAnswer(() => server.sendToAll({ ev: 'session.updated', session: server.sessions.opened }));
    }
    return {};
  },

  'session.duplicate': ({ session, name }, { server }) => ({ id: server.sessions.duplicate(session, name) }),

  'session.delete': ({ session }, { server }) => {
    server.sessions.delete(session);
    return {};
  },

  'session.save': ({ session, view }, { server }) => {
    server.sessions.save(view, session);
    return {};
  },

  'session.mend': ({ files, how, path }, call) => {
    call.server.sessions.mend(files, how, path);
    tellAll(call);
    return {};
  },
} satisfies Handlers;
