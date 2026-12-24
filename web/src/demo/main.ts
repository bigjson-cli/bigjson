// The page of the product on the demo server, for development: `/demo.html`.
//
// `?indexing=20,300` indexes each file in 20 steps, 300 ms apart; `?delay=500`
// lets every request wait for 500 ms; `?filtering=5000,100` tests 5,000 records
// every 100 ms.
import { startApp } from '../app.ts';
import { boot } from '../boot.ts';
import { demoBackend } from './backend.ts';
import { type DemoOptions, DemoServer } from './server.ts';

function optionsOf(query: URLSearchParams): DemoOptions {
  const pair = (name: string) => (query.get(name) ?? '').split(',').map(Number);
  const [steps, every] = pair('indexing');
  const [records, pause] = pair('filtering');
  const delay = Number(query.get('delay'));
  return {
    ...(steps && every && { indexing: { steps, every } }),
    ...(records && pause && { filtering: { records, every: pause } }),
    ...(delay > 0 && { delay: () => delay }),
  };
}

boot();
startApp(document.body, demoBackend(new DemoServer(optionsOf(new URLSearchParams(location.search)))));
