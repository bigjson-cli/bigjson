import type { Backend } from '../backend.ts';
import { RequestError } from '../client.ts';
import * as demo from '../texts/demo.ts';
import { DemoServer } from './server.ts';
import { createDemoTransport } from './transport.ts';

/** The page on a demo server. Several backends on one server are several tabs. */
export function demoBackend(server: DemoServer = new DemoServer()): Backend {
  return {
    connect: () => createDemoTransport(server),
    upload: async () => {
      throw new RequestError('upload', demo.noCopies);
    },
  };
}
