// Which of the things that a browser reports are not faults of the page. No
// Playwright here, so that `test/e2e-faults.test.ts` can test it.

/** A browser tells itself that the program that a test has ended is not there. */
const LOST_CONNECTION = /WebSocket|ERR_CONNECTION|ERR_EMPTY_RESPONSE|establish a connection|connect to/i;

/**
 * The errors among what the console and the page have said.
 *
 * @param hosts  of the programs that the test has started, such as `127.0.0.1:4190`
 */
export function errorsOf(said: readonly string[], hosts: readonly string[]): string[] {
  // Firefox has words of its own for a connection that ends as the page loads.
  // They are allowed for the WebSocket of the test's own programs only.
  const interrupted = hosts.map(
    (host) => `The connection to ws://${host}/ws was interrupted while the page was loading.`,
  );
  return said.filter(
    (line) =>
      line.startsWith('error: ') &&
      !LOST_CONNECTION.test(line) &&
      !interrupted.some((words) => line.includes(words)),
  );
}

export interface Run {
  browser: string;
  /** A test that has failed gets a picture of its page, before the fixtures end. */
  hasFailed: boolean;
}

/**
 * The breaches of the security policy that the page is to blame for.
 *
 * To take a picture in WebKit, Playwright puts `<style>body {}</style>` into the
 * page for a moment (`inPagePrepareForScreenshots`), which the policy refuses.
 * The only pictures are those of failed tests, so one such breach is taken from
 * a failed test in WebKit. A test that passes reports every breach.
 */
export function breachesOf(violations: readonly string[], { browser, hasFailed }: Run): string[] {
  const rest = [...violations];
  const ofPicture = browser === 'webkit' && hasFailed ? rest.indexOf('style-src-elem: inline') : -1;
  if (ofPicture >= 0) rest.splice(ofPicture, 1);
  return rest;
}
