import { expect, it } from 'vitest';
import { breachesOf, errorsOf } from '../e2e/faults.ts';

const HOST = '127.0.0.1:35519';
const firefox = (host: string) =>
  `error: [JavaScript Error: "The connection to ws://${host}/ws was interrupted while the page was loading." {file: "http://${host}/assets/index.js" line: 81}]`;

it('a lost connection to the own program is no error', () => {
  const lost = [
    firefox(HOST),
    `error: Firefox can’t establish a connection to the server at ws://${HOST}/ws.`,
    `error: WebSocket connection to 'ws://${HOST}/ws' failed: Could not connect to the server.`,
  ];
  expect(errorsOf(lost, [HOST])).toEqual([]);
});

it('every other error stays', () => {
  const faults = [firefox('127.0.0.1:1'), 'error: TypeError: x is undefined'];
  expect(errorsOf([...faults, 'log: fine'], [HOST])).toEqual(faults);
});

it('only the style of a picture of a failed test in WebKit is not the page’s', () => {
  const style = 'style-src-elem: inline';
  expect(breachesOf([style], { browser: 'webkit', hasFailed: true })).toEqual([]);
  expect(breachesOf([style, style], { browser: 'webkit', hasFailed: true })).toEqual([style]);
  expect(breachesOf([style], { browser: 'webkit', hasFailed: false })).toEqual([style]);
  expect(breachesOf([style], { browser: 'firefox', hasFailed: true })).toEqual([style]);
  expect(breachesOf(['style-src-attr: inline'], { browser: 'webkit', hasFailed: true })).toHaveLength(1);
});
