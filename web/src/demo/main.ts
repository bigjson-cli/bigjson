// The page of the product on the demo server, for development: `/demo.html`.
//
// `?indexing=20,300` indexes each file in 20 steps, 300 ms apart; `?delay=500`
// lets every request wait for 500 ms.
import { startApp } from '../app.ts';
import { boot } from '../boot.ts';
import { demoBackend } from './backend.ts';
import { type DemoOptions, DemoServer } from './server.ts';

function optionsOf(query: URLSearchParams): DemoOptions {
  const [steps, every] = (query.get('indexing') ?? '').split(',').map(Number);
  const delay = Number(query.get('delay'));
  return {
    ...(steps && every && { indexing: { steps, every } }),
    ...(delay > 0 && { delay: () => delay }),
  };
}

boot();
startApp(document.body, demoBackend(new DemoServer(optionsOf(new URLSearchParams(location.search)))));
