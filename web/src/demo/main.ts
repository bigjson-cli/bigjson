// The page of the product on the demo server, for development: `/demo.html`.
//
// `?indexing=20,300` indexes each file in 20 steps, 300 ms apart; `?delay=500`
// lets every request wait for 500 ms; `?filtering=5000,100` tests 5,000 records
// every 100 ms; `?saving=20,100` saves in 20 steps, 100 ms apart. `?session=api errors`
// starts with that session, `?exporting=1` with an export that runs.
import { startApp } from '../app.ts';
import { boot } from '../boot.ts';
import { demoBackend } from './backend.ts';
import { type DemoOptions, DemoServer } from './server.ts';
import { DEMO_SESSIONS } from './sessions.ts';

function optionsOf(query: URLSearchParams): DemoOptions {
  const pair = (name: string) => (query.get(name) ?? '').split(',').map(Number);
  const [steps, every] = pair('indexing');
  const [records, pause] = pair('filtering');
  const [writes, wait] = pair('saving');
  const delay = Number(query.get('delay'));
  const opened = query.get('session');
  return {
    ...(steps && every && { indexing: { steps, every } }),
    ...(records && pause && { filtering: { records, every: pause } }),
    ...(writes && wait && { saving: { steps: writes, every: wait } }),
    ...(delay > 0 && { delay: () => delay }),
    ...(opened !== null && {
      sessions: DEMO_SESSIONS.map((session) => ({
        ...session,
        ...(session.name === opened && { state: 'open' as const }),
      })),
    }),
    exporting: query.has('exporting'),
  };
}

boot();
startApp(document.body, demoBackend(new DemoServer(optionsOf(new URLSearchParams(location.search)))));
