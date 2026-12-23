# bigjson phase 0, part 4: Web skeleton and demo transport — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `web/` builds an empty product page, and a demo page shows sample records that reach it only through the `transport` interface.

**Architecture:** `src/transport.ts` is a pipe for the generated protocol messages and knows nothing of WebSocket. Behind it, for development and tests, stands a demo server in `src/demo/`. It gives the preview's sample records made-up but consistent byte offsets, and answers as section 12 of the design spec says. Each request has a handler in a file under `src/demo/handlers/`, and these files are found by themselves.

**Tech Stack:** TypeScript 7.1.2, Vite 8.4.5, Vitest 5.1.2, happy-dom 21.0.4, Biome 2.6.12, @types/node 24.19.5. No runtime dependency.

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). `design/mockup/` holds the approved preview and is never changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`. Where this plan and the spec disagree, stop and report it. Do not pick one silently.
- Rust: edition 2024, toolchain 1.96.0 as pinned in `rust-toolchain.toml`. `unsafe` code is forbidden by the workspace lints.
- Dependencies: only the crates declared in `[workspace.dependencies]` of the root `Cargo.toml`, at the versions written there. A task that needs another crate says so in its report before it adds one.
- `web/` needs Node 22.12 or later; CI uses Node 24. npm is the package manager. `Cargo.lock` and `web/package-lock.json` are committed.
- Every number that the spec fixes (a size, a count, a time) is a constant in `crates/bigjson-core/src/limits.rs`. No other Rust file repeats such a number.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The files under `web/src/protocol/` are generated from the Rust protocol types and are never edited by hand.
- Text files have LF line ends (`.gitattributes`). A test file whose exact bytes matter is written by its test, or lies in a folder named `fixtures`.
- No personal data in code, tests or documents: no person's name, no e-mail address outside `example.com`-style domains, no home folder path.
- Commits: one for each step that says "Commit". The message is in the imperative with a prefix (`feat:`, `test:`, `chore:`, `docs:`) and carries no attribution trailer of any tool.
- English only, in code, comments, messages and documents.

---

## Before you start

- Parts 1 and 2 are done. `web/` holds only `src/protocol/index.ts`, which part 2 generated.
- The repository holds `docs/`, and in it the lock file that Task 1 copies: `docs/superpowers/plans/locks/package-lock.json`.
- Run every command in the folder `web/`, unless a step says otherwise.
- `npm run typecheck` also compiles `crates/bigjson/tests/typescript/`, the check of part 2. The CI job of part 5 runs `npm ci`, `check`, `typecheck`, `test` and `build`, in this order. So no test may need the folder `dist/`.
- The formatter decides the layout of the code. `npx biome check --write .` applies it.

### Task 1: Tools, the product page and its safety check

**Files:**
- Create: `web/package-lock.json` (copied from `docs/superpowers/plans/locks/package-lock.json`, committed)
- Create: `web/package.json`, `web/tsconfig.json`, `web/tsconfig.test.json`, `web/biome.json`, `web/vite.config.ts`
- Create: `web/index.html`, `web/src/main.ts`
- Test: `web/test/build.ts` (a helper), `web/test/page-safety.test.ts`

**Interfaces:**
- Consumes: `web/src/protocol/index.ts` and `crates/bigjson/tests/typescript/` (part 2), for `npm run typecheck`.
- Produces:
  - the npm scripts `dev`, `build`, `check`, `typecheck`, `test`
  - the build output `web/dist/index.html` and `web/dist/assets/*`, for the server's `/` and `/assets/*`
  - `web/src/main.ts`, the entry of the product page. Phase 1 replaces its content.
  - in `web/test/build.ts`: `web: string` and `buildPages(): Promise<{ files: Map<string, string>; sources: string[] }>`
  - Tests are `web/test/**/*.test.ts`. They run in Node. A test that needs a DOM starts with the line `// @vitest-environment happy-dom`.
  - Style sheets are loaded with `<link>` in the page, not imported by a script: the Vite development server turns an imported style sheet into an inline style.

- [ ] **Step 1: Write the manifest and install the tools**

**File: `web/package.json`**

```json
{
  "name": "bigjson-web",
  "version": "0.0.0",
  "private": true,
  "type": "module",
  "engines": {
    "node": ">=22.12"
  },
  "scripts": {
    "dev": "vite",
    "build": "vite build",
    "check": "biome check --error-on-warnings .",
    "typecheck": "tsc -p tsconfig.json && tsc -p tsconfig.test.json && tsc -p ../crates/bigjson/tests/typescript",
    "test": "vitest run"
  },
  "devDependencies": {
    "@biomejs/biome": "2.6.12",
    "@types/node": "24.19.5",
    "happy-dom": "21.0.4",
    "typescript": "7.1.2",
    "vite": "8.4.5",
    "vitest": "5.1.2"
  }
}
```

```bash
cp ../docs/superpowers/plans/locks/package-lock.json package-lock.json
npm ci
```

The first command takes the lock file that this plan was tested with. `npm ci` installs exactly what it names and never changes it. If `npm ci` refuses because the manifest and the lock file do not agree, stop and report it.

Expected:

```text
added 49 packages, and audited 50 packages in 1s
found 0 vulnerabilities
npm warn install-scripts 1 package has install scripts not yet covered by allowScripts:
npm warn install-scripts   fsevents@2.3.3 (install: (install scripts present))
```

The two numbers of packages and the time can differ on another system. The warning is expected, and nothing has to be approved: `fsevents` is an optional package for macOS that Vite works without.

- [ ] **Step 2: Write the settings of the tools**

`tsconfig.json` is for the code of the page, which must not see the types of Node. `tsconfig.test.json` adds them for the tests. It also has `allowJs`, because a test imports the preview, and `skipLibCheck`, because the types of happy-dom 21.0.4 name a type that `@types/node` 24 does not have.

**File: `web/tsconfig.json`**

```json
{
  "compilerOptions": {
    "target": "es2023",
    "lib": ["es2023", "dom", "dom.iterable"],
    "module": "esnext",
    "moduleResolution": "bundler",
    "types": ["vite/client"],
    "resolveJsonModule": true,
    "noEmit": true,

    "strict": true,
    "exactOptionalPropertyTypes": true,
    "noUncheckedIndexedAccess": true,
    "noImplicitOverride": true,
    "noImplicitReturns": true,
    "noFallthroughCasesInSwitch": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,

    "allowImportingTsExtensions": true,
    "erasableSyntaxOnly": true,
    "isolatedModules": true,
    "verbatimModuleSyntax": true
  },
  "include": ["src"]
}
```

**File: `web/tsconfig.test.json`**

```json
{
  "extends": "./tsconfig.json",
  "compilerOptions": {
    "types": ["node", "vite/client"],
    "allowJs": true,
    "skipLibCheck": true
  },
  "include": ["test", "vite.config.ts"]
}
```

**File: `web/biome.json`**

```json
{
  "$schema": "./node_modules/@biomejs/biome/configuration_schema.json",
  "root": true,
  "files": {
    "includes": ["**", "!src/protocol", "!dist"]
  },
  "formatter": {
    "indentStyle": "space",
    "indentWidth": 2,
    "lineWidth": 110
  },
  "javascript": {
    "formatter": {
      "quoteStyle": "single"
    }
  }
}
```

**File: `web/vite.config.ts`**

```ts
import { defineConfig } from 'vitest/config';

// `index.html` is the only page of the build. `npm run dev` serves every HTML
// file of this folder, so also `demo.html`.
export default defineConfig({
  build: {
    outDir: 'dist',
    assetsDir: 'assets',
    // No file becomes a `data:` URL: the page's security policy allows them for
    // pictures only.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
  test: {
    include: ['test/**/*.test.ts'],
  },
});
```

- [ ] **Step 3: Write the failing test**

CI runs the tests before the build, so the test builds the page itself, with the same settings, into a temporary folder.

**File: `web/test/build.ts`**

```ts
import { mkdtemp, readdir, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';

/** The folder `web/`. */
export const web = fileURLToPath(new URL('..', import.meta.url));

export interface Built {
  /** Every file of the build with its text, by its path with `/`. */
  files: Map<string, string>;
  /** The source files whose code is in the build. */
  sources: string[];
}

/** Builds the pages as `npm run build` does, but into a folder that is then deleted. */
export async function buildPages(): Promise<Built> {
  const outDir = await mkdtemp(join(tmpdir(), 'bigjson-web-'));
  const sources = new Set<string>();
  try {
    await build({
      root: web,
      mode: 'production',
      logLevel: 'error',
      build: { outDir, emptyOutDir: true },
      plugins: [
        {
          name: 'note-sources',
          generateBundle(_, bundle) {
            for (const output of Object.values(bundle)) {
              if (output.type === 'chunk') for (const id of output.moduleIds) sources.add(id);
            }
          },
        },
      ],
    });
    const files = new Map<string, string>();
    for (const entry of await readdir(outDir, { recursive: true, withFileTypes: true })) {
      if (!entry.isFile()) continue;
      const path = join(entry.parentPath, entry.name);
      files.set(path.slice(outDir.length + 1).replaceAll('\\', '/'), await readFile(path, 'utf8'));
    }
    return { files, sources: [...sources].map((id) => id.replaceAll('\\', '/')) };
  } finally {
    await rm(outDir, { recursive: true, force: true });
  }
}
```

**File: `web/test/page-safety.test.ts`**

```ts
// The page's security policy (design spec, section 12, "Page safety") blocks
// inline scripts and inline styles. These tests find them before a browser does.
import { readdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { Window } from 'happy-dom';
import { beforeAll, describe, expect, it } from 'vitest';
import { type Built, buildPages, web } from './build.ts';

/** What the security policy would block in a page. */
function blockedParts(html: string): string[] {
  const page = new new Window().DOMParser().parseFromString(html, 'text/html');
  const found: string[] = [];
  for (const node of page.querySelectorAll('*')) {
    const tag = node.tagName.toLowerCase();
    if (tag === 'script' && (!node.hasAttribute('src') || node.textContent.trim() !== '')) {
      found.push('inline script');
    }
    if (tag === 'style') found.push('inline style');
    for (const name of node.getAttributeNames()) {
      if (name === 'style') found.push('style attribute');
      if (name.startsWith('on')) found.push('inline script');
      if (/^\s*javascript:/i.test(node.getAttribute(name) ?? '')) found.push('inline script');
    }
  }
  return found;
}

describe('the check itself', () => {
  it.each([
    ['<script>start()</script>', 'inline script'],
    ['<body onload="start()">', 'inline script'],
    ['<a href="javascript:start()">x</a>', 'inline script'],
    ['<style>p { color: red }</style>', 'inline style'],
    ['<p style="color: red">x</p>', 'style attribute'],
  ])('finds what is blocked in %s', (html, part) => {
    expect(blockedParts(html)).toEqual([part]);
  });

  it('accepts files of the page', () => {
    const html = '<script type="module" src="/a.js"></script><link rel="stylesheet" href="/a.css">';
    expect(blockedParts(html)).toEqual([]);
  });
});

describe('source pages', async () => {
  const pages = (await readdir(web)).filter((name) => name.endsWith('.html'));

  it('are found', () => {
    expect(pages).toContain('index.html');
  });

  it.each(pages)('%s has no inline script, inline style or style attribute', async (name) => {
    expect(blockedParts(await readFile(join(web, name), 'utf8'))).toEqual([]);
  });
});

describe('the build', () => {
  let built: Built;
  beforeAll(async () => {
    built = await buildPages();
  }, 60_000);

  it('has index.html, and everything else under assets/', () => {
    const paths = [...built.files.keys()];
    expect(paths).toContain('index.html');
    expect(paths.filter((path) => path !== 'index.html' && !path.startsWith('assets/'))).toEqual([]);
    expect(built.files.get('index.html')).toMatch(/<script [^>]*src="\/assets\/[^"]+\.js"/);
  });

  it('index.html has no inline script, inline style or style attribute', () => {
    expect(blockedParts(built.files.get('index.html') ?? '')).toEqual([]);
  });
});
```

- [ ] **Step 4: Run it and see it fail**

```bash
npm test
```

Expected: the tests of the check itself pass. The others fail, because there is no page:

```text
 FAIL  test/page-safety.test.ts > the build
[UNRESOLVED_ENTRY] Cannot resolve entry module index.html.
 FAIL  test/page-safety.test.ts > source pages > are found
AssertionError: expected [] to include 'index.html'
```

- [ ] **Step 5: Write the page**

**File: `web/index.html`**

```html
<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>bigjson</title>
    <script type="module" src="/src/main.ts"></script>
  </head>
  <body></body>
</html>
```

**File: `web/src/main.ts`**

```ts
// The page of the product. The UI of the preview is ported into it in phase 1.
const line = document.createElement('p');
line.textContent = 'bigjson: the UI is not built yet. It comes in phase 1.';
document.body.append(line);
```

- [ ] **Step 6: Run all checks**

```bash
npm run check
npm run typecheck
npm test
npm run build
```

Expected: no error. `npm test` ends with `Tests  10 passed (10)`. `npm run build` lists two files:

```text
dist/index.html
dist/assets/index-….js
```

- [ ] **Step 7: See that the check can fail**

Put `style="margin:0"` into the `<body>` tag of `web/index.html` and run `npm test`. Expected: two tests fail, one for the source page and one for the built page:

```text
 FAIL  test/page-safety.test.ts > source pages > index.html has no inline script, inline style or style attribute
 FAIL  test/page-safety.test.ts > the build > index.html has no inline script, inline style or style attribute
```

Take it out again and run `npm test`. Expected: all pass.

- [ ] **Step 8: Commit**

```bash
git add package.json package-lock.json tsconfig.json tsconfig.test.json biome.json vite.config.ts index.html src/main.ts test/build.ts test/page-safety.test.ts
git commit -m "feat: add the web skeleton with a page-safety check"
```

### Task 2: The transport interface

**Files:**
- Create: `web/src/transport.ts`

**Interfaces:**
- Consumes: `AnswerMessage`, `Answers`, `ClientRequest`, `RequestMessage`, `ServerEvent` of `web/src/protocol/index.ts`.
- Produces:
  - `interface Transport { readonly state: ConnectionState; send(message: RequestMessage): void; onMessage(listener: (message: ServerMessage) => void): () => void; onState(listener: (state: ConnectionState) => void): () => void; close(): void }`
  - `type ConnectionState = 'connecting' | 'open' | 'closed'`
  - the helper types `Op`, `Fields<O>`, `EventName`, `EventOf<E>`, `ServerMessage`
  - Package 1f writes the WebSocket transport and the typed client on top of this. The doc comments are the contract for both.

This file only declares types, so there is nothing to see fail. Task 5 tests what the comments promise.

- [ ] **Step 1: Write the interface**

**File: `web/src/transport.ts`**

```ts
import type { AnswerMessage, Answers, ClientRequest, RequestMessage, ServerEvent } from './protocol/index.ts';

/** The name of a request. */
export type Op = ClientRequest['op'];

// `Omit` alone turns a union into one type with only the common fields, so
// `prefs.set` would lose the tie between `key` and `value`. `T extends unknown`
// applies it to each member of the union by itself.
type WithoutOp<T> = T extends unknown ? Omit<T, 'op'> : never;

/** The fields of a request, without `id` and `op`. */
export type Fields<O extends Op> = WithoutOp<Extract<ClientRequest, { op: O }>>;

/** The name of an event. */
export type EventName = ServerEvent['ev'];

/** An event by its name. */
export type EventOf<E extends EventName> = Extract<ServerEvent, { ev: E }>;

/**
 * What the server sends. Look for `ev` first: only a message without it is an
 * answer, because the events `error` and `view.records` can have a `re` too.
 */
export type ServerMessage = ServerEvent | AnswerMessage<Answers[Op]>;

/**
 * - `connecting`: the state at the start.
 * - `open`: messages go both ways.
 * - `closed`: the end, whether the page closed it, the connection was lost, or
 *   it could never be made. It never opens again: to connect again, make a new
 *   transport.
 */
export type ConnectionState = 'connecting' | 'open' | 'closed';

/**
 * One connection between the page and the server: a pipe for messages. It does
 * not know what they mean. Matching answers to requests is the client's work.
 *
 * Every message crosses as JSON text. The receiver gets a copy, never the
 * sender's object, and only what JSON can carry.
 *
 * **Order.** Requests reach the server in the order of the calls to `send`.
 * Messages of the server reach the listeners in the order in which it sent
 * them. But the server works on several requests at once, so answers can come in
 * another order than their requests: only `re` says what an answer belongs to.
 *
 * **One end for each request.** While the connection is open, the server ends
 * every request with exactly one of these: an answer with its `re`, or the event
 * `error` with its `re`. One request can get both: a `view.window` that was
 * answered with the end `pending` goes on in `view.records` events, and an
 * `error` can still end those.
 *
 * **Never at once.** No listener is called from inside `send`, or in the same
 * turn of the event loop as the request it answers. No message and no `open`
 * comes in the turn in which the transport was made, so listeners added right
 * then miss nothing.
 */
export interface Transport {
  /** The state now. */
  readonly state: ConnectionState;

  /**
   * Sends a request. The caller chooses `id`, a different one for each request
   * of this transport.
   *
   * - While `connecting`, the request is kept and sent when the connection opens,
   *   before any later one. If it never opens, the request is lost.
   * - When `closed`, it throws an `Error` and sends nothing.
   * - A value that has no JSON text, such as a `bigint`, throws a `TypeError`.
   */
  send(message: RequestMessage): void;

  /**
   * Calls `listener` with every message of the server, answers and events alike.
   * A failed request is not an exception: it comes as the event `error`.
   *
   * @returns stops the calls
   */
  onMessage(listener: (message: ServerMessage) => void): () => void;

  /**
   * Calls `listener` after each change of `state`, not with the state it has now.
   *
   * After `closed` no message comes. Requests that have no answer by then never
   * get one, so the client gives them up here.
   *
   * @returns stops the calls
   */
  onState(listener: (state: ConnectionState) => void): () => void;

  /**
   * Closes the connection. `state` is `closed`, and its listeners have been
   * called, when this returns. A second call does nothing.
   */
  close(): void;
}
```

- [ ] **Step 2: Run all checks**

```bash
npm run check && npm run typecheck && npm test && npm run build
```

Expected: no error, `Tests  10 passed (10)`.

- [ ] **Step 3: Commit**

```bash
git add src/transport.ts
git commit -m "feat: declare the transport between the page and the server"
```

### Task 3: The sample records

**Files:**
- Create: `web/src/demo/data.ts`
- Test: `web/test/data.test.ts`

**Interfaces:**
- Consumes: `FileKind` of the protocol. The test imports `design/mockup/js/data.js`, which is never changed.
- Produces:
  - `type SampleRecord = { text: string; valid: true } | { text: string; valid: false; reason: BrokenReason }`, and `type BrokenReason`, the seven reasons of the server
  - `interface SampleList { count: number; recordBytes: number; make: (index: number) => SampleRecord }`
  - `interface SampleMember { key: string; value: string | SampleList }`
  - `interface SampleFile { dir: string; name: string; kind: FileKind; sizeLabel: string; content: SampleList | SampleMember[] }`
  - `const SAMPLE_FILES: readonly SampleFile[]`

- [ ] **Step 1: Write the failing test**

**File: `web/test/data.test.ts`**

```ts
// The port of the sample data against the module of the preview.
import { describe, expect, it } from 'vitest';
import { DATASETS } from '../../design/mockup/js/data.js';
import { SAMPLE_FILES, type SampleList } from '../src/demo/data.ts';

const COMPARED = 300; // records of each file

interface PreviewList {
  count: number;
  get: (index: number) => { text: string; valid: boolean };
}

function expectSameRecords(ours: SampleList, preview: PreviewList): void {
  expect(ours.count).toBe(preview.count);
  const last = ours.count - 1;
  for (const index of [...Array(COMPARED).keys(), Math.floor(last / 2), last]) {
    const { text, valid } = preview.get(index);
    expect(ours.make(index), `record ${index}`).toMatchObject({ text, valid });
  }
}

it('has the four files of the preview', () => {
  const facts = SAMPLE_FILES.map(({ dir, name, kind, sizeLabel }) => ({ dir, name, kind, sizeLabel }));
  expect(facts).toEqual(
    DATASETS.map(({ dir, name, format, sizeLabel }) => ({ dir, name, kind: format, sizeLabel })),
  );
});

describe.each(SAMPLE_FILES)('$name', ({ name, content }) => {
  const root = DATASETS.find((dataset) => dataset.name === name)?.root;
  if (!root) throw new Error(`${name} is not in the preview`);

  if (!Array.isArray(content)) {
    it('has the records of the preview', () => expectSameRecords(content, root));
    return;
  }

  it('has the members of the preview', () => {
    expect(content.map((member) => member.key)).toEqual(content.map((_, i) => root.get(i).key));
    content.forEach(({ key, value }, i) => {
      if (typeof value === 'string') expect(value).toBe(root.get(i).text);
      else {
        const list: PreviewList | null = root.child(key);
        if (!list) throw new Error(`${key} is not a list in the preview`);
        expectSameRecords(value, list);
      }
    });
  });
});

it('has broken lines, which end inside the string of `path`', () => {
  const events = SAMPLE_FILES[0]?.content as SampleList;
  const broken = Array.from({ length: 20_000 }, (_, i) => events.make(i)).filter((record) => !record.valid);
  expect(broken.length).toBeGreaterThan(0);
  for (const record of broken) {
    expect(record).toHaveProperty('reason', 'the value is not complete');
    expect(() => JSON.parse(record.text)).toThrow();
    // Nothing but the end is missing, so there is no earlier fault.
    expect(JSON.parse(`${record.text}"}`)).toHaveProperty('path');
  }
});
```

- [ ] **Step 2: Run it and see it fail**

```bash
npx vitest run test/data.test.ts
```

Expected:

```text
 FAIL  test/data.test.ts [ test/data.test.ts ]
Error: Cannot find module '../src/demo/data.ts' imported from …/web/test/data.test.ts
```

- [ ] **Step 3: Write the port**

The order of the calls to the random functions decides what comes out. Keep it.

**File: `web/src/demo/data.ts`**

```ts
// The four sample files of the preview: a typed port of `design/mockup/js/data.js`
// and of what it needs from `record.js`. Every record is a pure function of its
// position, so a "412 GB" file costs nothing to open. The order of the calls to
// the random functions decides what comes out: do not change it.
//
// All names of people and all addresses are made up.
import type { FileKind } from '../protocol/index.ts';

/** The seven reasons of the server (design spec, section 6, "Broken records"). */
export type BrokenReason =
  | 'empty line'
  | 'not valid UTF-8'
  | 'the value is not complete'
  | 'unexpected character'
  | 'escape that JSON does not allow'
  | 'control character in a string'
  | 'text after the end of the value';

/**
 * One record, before it has a place in a file: compact JSON, or the text of a
 * broken line with the first fault in it.
 */
export type SampleRecord =
  { text: string; valid: true } | { text: string; valid: false; reason: BrokenReason };

/** Many records, each made when it is asked for. */
export interface SampleList {
  count: number;
  /**
   * The bytes that a record takes in the file, on average, with what stands
   * between two records. More than the text needs: see `containers.ts`.
   */
  recordBytes: number;
  /** The record at a position, from 0. */
  make: (index: number) => SampleRecord;
}

/** A member of the object that a sample document holds. */
export interface SampleMember {
  key: string;
  /** The value as compact JSON, or a list too long to hold as text. */
  value: string | SampleList;
}

export interface SampleFile {
  /** The folder, with a separator at its end. */
  dir: string;
  name: string;
  kind: FileKind;
  /** The size that the preview shows. */
  sizeLabel: string;
  /** The lines of a JSONL file, or the members of a document. */
  content: SampleList | SampleMember[];
}

const valid = (value: unknown): SampleRecord => ({ text: JSON.stringify(value), valid: true });

// ---------------------------------------------------------------- randomness

let state = 0;

/** mulberry32 step, uniform in [0, 1). */
function rnd(): number {
  state = (state + 0x6d2b79f5) | 0;
  let t = Math.imul(state ^ (state >>> 15), 1 | state);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}

/** Starts the random stream of one record. */
function seed(index: number, salt: number): void {
  let h = Math.imul(index ^ salt, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 16), 0x85ebca6b);
  state = h ^ (h >>> 13);
}

/** Runs `make` on its own random stream, leaving the current one untouched. */
function withSeed<T>(index: number, salt: number, make: (index: number) => T): T {
  const saved = state;
  seed(index, salt);
  const result = make(index);
  state = saved;
  return result;
}

const int = (min: number, max: number): number => min + Math.floor(rnd() * (max - min + 1));
const pick = <T>(list: readonly T[]): T => list[Math.floor(rnd() * list.length)] as T;
const chance = (share: number): boolean => rnd() < share;
const money = (value: number): number => Math.round(value * 100) / 100;

type Weighted<T> = readonly (readonly [T, number])[];

/** Picks from [[value, weight], …]; the weights add up to 1. */
function weighted<T>(table: Weighted<T>): T {
  let r = rnd();
  for (const [value, weight] of table) {
    r -= weight;
    if (r < 0) return value;
  }
  return (table[0] as readonly [T, number])[0];
}

function hex(length: number): string {
  let out = '';
  while (out.length < length)
    out += Math.floor(rnd() * 4294967296)
      .toString(16)
      .padStart(8, '0');
  return out.slice(0, length);
}

function uuid(): string {
  const h = hex(32);
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-4${h.slice(13, 16)}-${pick(['8', '9', 'a', 'b'])}${h.slice(17, 20)}-${h.slice(20)}`;
}

/** Log-normal value: right-skewed like real latencies. */
function skewed(median: number, sigma: number, max: number): number {
  const z = Math.sqrt(-2 * Math.log(1 - rnd())) * Math.cos(2 * Math.PI * rnd());
  return Math.min(max, Math.max(1, Math.round(median * Math.exp(sigma * z))));
}

// ---------------------------------------------------------------- vocabulary

const PEOPLE: readonly (readonly [string, string])[] = [
  ['Mai Tran', 'mai.tran'],
  ['Lucía Fernández', 'lucia.fernandez'],
  ['Jonas Weber', 'jonas.weber'],
  ['Aisha Bello', 'aisha.bello'],
  ['Kenji Watanabe', 'kenji.watanabe'],
  ['Priya Nair', 'priya.nair'],
  ['Søren Holm', 'soren.holm'],
  ['Chloé Martin', 'chloe.martin'],
  ['Oleksandr Kovalenko', 'o.kovalenko'],
  ['Fatima Zahra', 'fatima.zahra'],
  ['Diego Ramos', 'diego.ramos'],
  ['Hannah Cohen', 'hannah.cohen'],
  ['Nguyễn Minh Anh', 'minhanh.nguyen'],
  ['Tomás Silva', 'tomas.silva'],
  ['Ingrid Larsen', 'ingrid.larsen'],
  ['Yusuf Demir', 'yusuf.demir'],
  ['Wei Zhang', 'wei.zhang'],
  ['Amelia Clarke', 'amelia.clarke'],
  ['Kwame Mensah', 'kwame.mensah'],
  ['Zofia Nowak', 'zofia.nowak'],
  ['Ravi Patel', 'ravi.patel'],
  ['Elena Popescu', 'elena.popescu'],
  ['Matteo Ricci', 'matteo.ricci'],
  ['Noor Haddad', 'noor.haddad'],
];
const MAIL_HOSTS = ['example.com', 'example.org', 'mail.example.net', 'shop.example'];
const TAGS = ['checkout', 'mobile', 'web', 'beta', 'promo', 'retry', 'cached', 'eu', 'apac', 'internal'];
const SKUS = [
  'TS-0142',
  'MUG-0031',
  'BAG-2210',
  'CAP-0077',
  'LMP-1903',
  'NBK-0450',
  'SOX-0018',
  'CHR-3301',
  'USB-0911',
  'PEN-0006',
];
const PRODUCTS = [
  'Linen shirt',
  'Stoneware mug',
  'Canvas backpack',
  'Wool cap',
  'Desk lamp',
  'Dotted notebook',
  'Merino socks',
  'Oak chair',
  'USB-C cable',
  'Gel pen',
];
const PRICES = [29.9, 14.5, 89, 24, 64.95, 12.8, 16, 349, 9.99, 2.4];
const PLACES: readonly (readonly [string, string, string])[] = [
  ['Hà Nội', 'VN', '100000'],
  ['Berlin', 'DE', '10115'],
  ['São Paulo', 'BR', '01310-100'],
  ['Lyon', 'FR', '69002'],
  ['Osaka', 'JP', '530-0001'],
  ['Lagos', 'NG', '101241'],
  ['Austin', 'US', '78701'],
  ['Leeds', 'GB', 'LS1 4DY'],
  ['Kraków', 'PL', '31-008'],
  ['Pune', 'IN', '411001'],
  ['Bergen', 'NO', '5003'],
  ['Toronto', 'CA', 'M5V 2T6'],
];
const ERRORS: readonly (readonly [string, string])[] = [
  ['ECONNRESET', 'connection reset by peer'],
  ['ETIMEDOUT', 'upstream timed out'],
  ['DB_DEADLOCK', 'deadlock detected'],
  ['EPOOL', 'connection pool exhausted'],
  ['PAYMENT_DECLINED', 'payment provider returned 502'],
];
const INFO_MESSAGES: Weighted<string> = [
  ['request completed', 0.72],
  ['cache hit', 0.12],
  ['session refreshed', 0.09],
  ['job finished', 0.07],
];
const WARN_MESSAGES = [
  'slow query on orders',
  'rate limit nearly reached',
  'timed out waiting for lock, retrying',
  'deprecated client version',
  'retrying upstream call',
];
const NOTES = [
  'Leave with the neighbour at number 12 if nobody answers.',
  'Gift: please do not include the invoice.',
  'Customer asked to combine this with the previous order.',
  'Call before delivery, the bell is broken.',
  'Address checked by phone.',
  'Second delivery attempt after the first one failed.',
  'Refund the shipping cost if this arrives after the weekend.',
  'Fragile items, pack separately.',
];

// ------------------------------------------------------------------- events

type Service = 'api' | 'auth' | 'billing' | 'search' | 'worker';

interface User {
  id?: string;
  email: string;
  plan: string | null;
}

interface Item {
  sku: string;
  qty: number;
  price: number;
}

const EVENT_COUNT = 1_000_000;
const EVENT_START = Date.UTC(2026, 11, 1);
const EVENT_STEP = 2600; // ms; the jitter stays below it, so ts never goes back

const LEVELS: Weighted<string> = [
  ['info', 0.914],
  ['warn', 0.054],
  ['error', 0.031],
  ['debug', 0.001],
];
const OK_STATUS: Weighted<number> = [
  [200, 0.83],
  [201, 0.07],
  [204, 0.05],
  [301, 0.02],
  [404, 0.03],
];
const WARN_STATUS: Weighted<number> = [
  [200, 0.3],
  [429, 0.25],
  [404, 0.15],
  [400, 0.12],
  [401, 0.1],
  [403, 0.08],
];
const ERROR_STATUS: Weighted<number> = [
  [500, 0.5],
  [502, 0.27],
  [503, 0.23],
];

const ROUTES: Record<Service, readonly (() => string)[]> = {
  api: [
    () => `/v1/products/${int(1, 9999)}`,
    () => '/v1/cart',
    () => '/v1/users/me',
    () => `/v1/categories/${pick(['home', 'desk', 'wear', 'gifts'])}`,
  ],
  auth: [() => '/v1/login', () => '/v1/logout', () => '/oauth/token', () => '/v1/sessions/refresh'],
  billing: [
    () => `/v1/invoices/${int(1000, 99999)}`,
    () => '/v1/payments',
    () => `/v1/refunds/${int(100, 9999)}`,
  ],
  search: [() => `/v1/search?q=${pick(['lamp', 'wool+cap', 'usb-c', 'mug', 'chair'])}`, () => '/v1/suggest'],
  worker: [() => '/jobs/send-receipt', () => '/jobs/resize-image', () => '/jobs/reindex'],
};

function eventUser(): User {
  const user = withSeed<User>(int(0, 19999), 0x5bd1e995, (n) => ({
    id: uuid(),
    email: `${pick(PEOPLE)[1]}${n % 5 ? n % 97 : ''}@${pick(MAIL_HOSTS)}`,
    plan: weighted<string | null>([
      ['free', 0.55],
      ['pro', 0.27],
      ['team', 0.1],
      [null, 0.08],
    ]),
  }));
  if (chance(0.012)) delete user.id;
  if (chance(0.004)) user.email = pick(['n/a', 'bob@', '']);
  return user;
}

function eventTags(): string[] {
  const count = weighted([
    [0, 0.22],
    [1, 0.3],
    [2, 0.28],
    [3, 0.14],
    [4, 0.06],
  ]);
  const start = int(0, TAGS.length - 1);
  const step = pick([1, 3, 7]); // coprime with 10, so tags never repeat
  return Array.from({ length: count }, (_, i) => TAGS[(start + i * step) % TAGS.length] as string);
}

function eventItems(): Item[] {
  return Array.from({ length: int(1, 5) }, () => {
    const n = int(0, SKUS.length - 1);
    return {
      sku: SKUS[n] as string,
      qty: weighted([
        [1, 0.7],
        [2, 0.2],
        [3, 0.07],
        [6, 0.03],
      ]),
      price: PRICES[n] as number,
    };
  });
}

interface LogEvent {
  ts: string;
  level: string;
  service: Service;
  method: string;
  path: string;
  status: number;
  latency_ms: number | string;
  bytes: number;
  user: User;
  trace_id?: string;
  tags?: string[];
  items?: Item[];
  error?: { code: string; message: string };
  msg?: string;
}

function makeEvent(index: number): SampleRecord {
  seed(index, 0x1f83d9ab);
  const level = weighted(LEVELS);
  const isOrder = chance(0.1);
  const service = isOrder
    ? pick<Service>(['api', 'billing'])
    : weighted<Service>([
        ['api', 0.46],
        ['auth', 0.19],
        ['search', 0.17],
        ['worker', 0.1],
        ['billing', 0.08],
      ]);
  const latency = level === 'error' ? skewed(900, 1.2, 30000) : skewed(37, 1.75, 30000);
  const record: LogEvent = {
    ts: new Date(EVENT_START + index * EVENT_STEP + Math.floor(rnd() * EVENT_STEP)).toISOString(),
    level,
    service,
    method: weighted([
      ['GET', 0.68],
      ['POST', 0.22],
      ['PUT', 0.06],
      ['DELETE', 0.04],
    ]),
    path: isOrder ? `/v1/orders/${int(1000, 99999)}` : pick(ROUTES[service])(),
    status: weighted(level === 'error' ? ERROR_STATUS : level === 'warn' ? WARN_STATUS : OK_STATUS),
    latency_ms: chance(0.003) ? String(latency) : latency,
    bytes: skewed(1900, 0.9, 900000),
    user: eventUser(),
  };
  if (!chance(0.17)) record.trace_id = hex(16);
  record.tags = eventTags();
  if (isOrder) record.items = eventItems();
  if (level === 'error') {
    const [code, message] = pick(ERRORS);
    record.error = { code, message };
    record.msg = `request failed: ${message}`;
  } else {
    record.msg = level === 'warn' ? pick(WARN_MESSAGES) : weighted(INFO_MESSAGES);
  }
  const text = JSON.stringify(record);
  if (!chance(0.0005)) return { text, valid: true };
  const cut = text.indexOf('"path":"') + 10 + int(0, 4); // inside the path string
  // All before the cut is valid, so the first fault is that the text ends.
  return { text: text.slice(0, cut), valid: false, reason: 'the value is not complete' };
}

// ------------------------------------------------------------------- orders

const ORDER_COUNT = 250_000;

function makeOrder(index: number): SampleRecord {
  seed(index, 0x3c6ef372);
  const [city, country, zip] = pick(PLACES);
  const lines = Array.from({ length: int(1, 4) }, () => {
    const n = int(0, SKUS.length - 1);
    return {
      sku: SKUS[n] as string,
      name: PRODUCTS[n] as string,
      qty: int(1, 3),
      unit_price: PRICES[n] as number,
    };
  });
  let notes = chance(0.14) ? pick(NOTES) : null;
  if (chance(0.004)) notes = Array.from({ length: int(20, 240) }, () => pick(NOTES)).join(' ');
  return valid({
    id: 700000 + index,
    created_at: new Date(Date.UTC(2026, 0, 1) + index * 122_000 + int(0, 121_000)).toISOString(),
    customer: { id: int(1, 48210), name: pick(PEOPLE)[0], country },
    status: weighted([
      ['shipped', 0.62],
      ['paid', 0.27],
      ['cancelled', 0.07],
      ['refunded', 0.04],
    ]),
    total: money(lines.reduce((sum, line) => sum + line.qty * line.unit_price, 0)),
    currency: 'USD',
    lines,
    shipping: {
      method: weighted([
        ['standard', 0.7],
        ['express', 0.24],
        ['pickup', 0.06],
      ]),
      address: { city, country, zip },
    },
    notes,
  });
}

// -------------------------------------------------------------------- users

const USER_COUNT = 48_210;

function makeUser(index: number): SampleRecord {
  seed(index, 0x510e527f);
  const [name, slug] = pick(PEOPLE);
  const created = Date.UTC(2022, 0, 1) + index * 3_200_000 + int(0, 3_000_000);
  const record: Record<string, unknown> = {
    id: index + 1,
    name,
    email: `${slug}${index}@${pick(MAIL_HOSTS)}`,
    country: pick(PLACES)[1],
    created_at: new Date(created).toISOString(),
    last_seen: chance(0.11)
      ? null
      : new Date(created + Math.floor(rnd() * (Date.UTC(2026, 11, 20) - created))).toISOString(),
    logins: chance(0.06) ? 0 : skewed(24, 1.3, 9000),
    flags: { beta: chance(0.08), newsletter: chance(0.41) },
  };
  if (!chance(0.6)) record.referrer = pick(['google', 'newsletter', 'friend', 'instagram', 'partner']);
  return valid(record);
}

// -------------------------------------------------------------- clickstream

const CLICK_COUNT = 1_200_000_000;
const CLICK_STEP = 26; // ms between events, which spreads them over 2026

function makeClick(index: number): SampleRecord {
  seed(index, 0x2b3e6c1f);
  const event = weighted([
    ['view', 0.55],
    ['scroll', 0.27],
    ['click', 0.172],
    ['purchase', 0.008],
  ]);
  return valid({
    ts: new Date(Date.UTC(2026, 0, 1) + index * CLICK_STEP + int(0, CLICK_STEP - 1)).toISOString(),
    session: hex(12),
    user_id: chance(0.38) ? null : int(1, 48210),
    event,
    url:
      event === 'purchase'
        ? '/checkout/done'
        : pick([
            '/',
            '/p/desk-lamp',
            '/p/oak-chair',
            '/c/home',
            '/cart',
            '/search?q=mug',
            '/p/wool-cap',
            '/help/returns',
          ]),
    x: int(0, 1919),
    y: int(0, 1079),
    ms: skewed(1400, 1, 600000),
  });
}

// -------------------------------------------------------------------- files

const ORDERS: SampleMember[] = [
  { key: 'generated_at', value: JSON.stringify('2026-12-20T02:15:00Z') },
  {
    key: 'meta',
    value: JSON.stringify({ source: 'shop-db', currency: 'USD', count: ORDER_COUNT, schema_version: 3 }),
  },
  { key: 'orders', value: { count: ORDER_COUNT, recordBytes: 1_248, make: makeOrder } },
];

export const SAMPLE_FILES: readonly SampleFile[] = [
  {
    dir: '/var/log/shop/',
    name: 'events-2026-12.jsonl',
    kind: 'jsonl',
    sizeLabel: '560 MB',
    content: { count: EVENT_COUNT, recordBytes: 560, make: makeEvent },
  },
  { dir: '/data/exports/', name: 'orders.json', kind: 'json', sizeLabel: '312 MB', content: ORDERS },
  {
    dir: '/data/exports/',
    name: 'users.jsonl',
    kind: 'jsonl',
    sizeLabel: '19 MB',
    content: { count: USER_COUNT, recordBytes: 394, make: makeUser },
  },
  {
    dir: '/mnt/archive/',
    name: 'clickstream-2026.jsonl',
    kind: 'jsonl',
    sizeLabel: '412 GB',
    content: { count: CLICK_COUNT, recordBytes: 343.33, make: makeClick },
  },
];
```

- [ ] **Step 4: Run the test and see it pass**

```bash
npx vitest run test/data.test.ts
```

Expected: `Tests  6 passed (6)`.

- [ ] **Step 5: Run all checks**

```bash
npm run check && npm run typecheck && npm test && npm run build
```

Expected: no error, `Tests  16 passed (16)`.

- [ ] **Step 6: Commit**

```bash
git add src/demo/data.ts test/data.test.ts
git commit -m "feat: port the sample files of the preview"
```

### Task 4: Places of the records in their files

The id of a record is its byte offset, but the sample files do not exist. This task makes the offsets up, so that all numbers of the protocol agree with each other:

- A long list is cut into blocks of 64 records. Every block has the same number of bytes: 64 times `recordBytes` of the list, rounded. So the block of an offset, or of a record number, is one division, also in the file of "412 GB".
- In a block, the records follow each other with the real sizes of their texts. The bytes left over are blanks, shared out evenly.
- In a JSONL file the blanks stand at the end of a line and belong to the text of the record, as JSON allows. A broken line gets none. So `at + bytes + 1` is always the `at` of the next record, the first record has the id `0`, and the end of the last line is the size of the file.
- In the array `orders` the blanks stand between the items and belong to no record.
- `orders.json` starts with `{`, a line end and two blanks. So its first member has the id `4`.

| File | `recordBytes` | Size of the demo's file | Label in the preview |
|---|---|---|---|
| `events-2026-12.jsonl` | 560 | 560,000,000 | 560 MB |
| `orders.json` | 1,248 | 312,000,149 | 312 MB |
| `users.jsonl` | 394 | 18,994,740 | 19 MB |
| `clickstream-2026.jsonl` | 343.33 | 411,993,750,000 | 412 GB |

**Files:**
- Create: `web/src/demo/text.ts`, `web/src/demo/limits.ts`, `web/src/demo/containers.ts`
- Test: `web/test/text.test.ts`, `web/test/containers.test.ts`, `web/test/limits.test.ts`

**Interfaces:**
- Consumes: `SAMPLE_FILES` and the types of Task 3; `Limits`, `RecordId`, `ViewKind` of the protocol. From part 1: `crates/bigjson-core/src/limits.rs`, which a test reads.
- Produces:
  - `text.ts`: `utf8Length(text: string): number`, `cutToBytes(text: string, max: number): string`, `withoutSpace(json: string): string`, `childrenOf(text: string): Child[] | null`
  - `limits.ts`: `LIMITS: Limits`, `ONE_LINE_BYTES`, `WINDOW_TEXT_BYTES`, `DRAW_CHECK_BYTES`
  - `containers.ts`: `layOut(file: SampleFile): { size: number; root: Container }`, `textToSend(record: DemoRecord, whole: boolean): { text: string; cut: boolean }`, and the types `Container` (`kind`, `start`, `end`, `count`, `record(index)`, `indexFrom(offset)`) and `DemoRecord` (`id`, `at`, `bytes`, `key?`, `valid`, `reason?`, `text`, `inside()`)

- [ ] **Step 1: Write the failing tests**

**File: `web/test/text.test.ts`**

```ts
import { describe, expect, it } from 'vitest';
import { childrenOf, cutToBytes, utf8Length, withoutSpace } from '../src/demo/text.ts';

describe('cutToBytes', () => {
  it('keeps a text that fits', () => {
    expect(cutToBytes('a€', 4)).toBe('a€');
  });

  it('cuts between characters', () => {
    expect(cutToBytes('a€b', 3)).toBe('a');
    expect(cutToBytes('a😀b', 4)).toBe('a');
    expect(cutToBytes('a😀b', 5)).toBe('a😀');
  });
});

describe('withoutSpace', () => {
  it('removes white space outside strings only', () => {
    expect(withoutSpace('{ "a b" : [1,\n\t2] , "c": "x \\" y" }  ')).toBe('{"a b":[1,2],"c":"x \\" y"}');
  });

  it('accepts a text that ends inside a string', () => {
    expect(withoutSpace('[ "a b", "c d')).toBe('["a b","c d');
  });
});

describe('childrenOf', () => {
  it('finds the items of an array', () => {
    const text = '[1, "a,]", {"b": [2]}, []]';
    const items = childrenOf(text)?.map(({ start, end }) => text.slice(start, end));
    expect(items).toEqual(['1', '"a,]"', '{"b": [2]}', '[]']);
  });

  it('finds the members of an object, also with the same name', () => {
    const text = '{ "a" : 1, "a":{"b":null} }';
    const members = childrenOf(text)?.map(({ name, start, valueStart, end }) => [
      name,
      start,
      text.slice(valueStart, end),
    ]);
    expect(members).toEqual([
      ['"a"', 2, '1'],
      ['"a"', 11, '{"b":null}'],
    ]);
  });

  it('knows empty containers and other values', () => {
    expect(childrenOf('[]')).toEqual([]);
    expect(childrenOf('{ }')).toEqual([]);
    expect(childrenOf('"[1]"')).toBeNull();
    expect(childrenOf('12')).toBeNull();
  });
});

it('utf8Length counts bytes', () => {
  expect(utf8Length('aé€😀')).toBe(10);
});
```

**File: `web/test/containers.test.ts`**

```ts
// The made-up places of the sample records must fit together as in a real file.
import { describe, expect, it } from 'vitest';
import { type Container, layOut } from '../src/demo/containers.ts';
import { SAMPLE_FILES } from '../src/demo/data.ts';
import { utf8Length } from '../src/demo/text.ts';

const files = SAMPLE_FILES.map((sample) => ({ name: sample.name, sample, ...layOut(sample) }));

function rootOf(name: string): Container {
  const file = files.find((other) => other.name === name);
  if (!file) throw new Error(name);
  return file.root;
}

const orders = rootOf('orders.json').record(2).inside() as Container;
const longLists: [string, Container, number][] = [
  ['events-2026-12.jsonl', rootOf('events-2026-12.jsonl'), 1],
  ['orders in orders.json', orders, 6],
  ['users.jsonl', rootOf('users.jsonl'), 1],
  ['clickstream-2026.jsonl', rootOf('clickstream-2026.jsonl'), 1],
];

it.each(files)('$name has nearly the size of its label', ({ sample, size }) => {
  const [number, unit] = sample.sizeLabel.split(' ');
  const label = Number(number) * (unit === 'GB' ? 1e9 : 1e6);
  expect(Math.abs(size / label - 1)).toBeLessThan(0.01);
});

describe.each(longLists)('%s', (_, list, gap) => {
  const runs = [0, Math.floor(list.count / 2), list.count - 200];

  it.each(runs)('records follow each other from %i on', (from) => {
    for (let i = from; i < from + 199; i++) {
      const record = list.record(i);
      const next = list.record(i + 1);
      expect(record.id).toBe(String(record.at));
      expect(record.bytes).toBe(utf8Length(record.text));
      const free = next.at - (record.at + record.bytes);
      if (gap === 1) expect(free).toBe(1);
      else expect(free).toBeGreaterThanOrEqual(gap);
    }
  });

  it('starts and ends with its first and last record', () => {
    const first = list.record(0);
    const last = list.record(list.count - 1);
    expect(first.at).toBe(gap === 1 ? list.start : list.start + 6);
    if (gap === 1) expect(last.at + last.bytes + 1).toBe(list.end);
    else expect(last.at + last.bytes).toBeLessThan(list.end);
  });

  it('finds a record by its offset', () => {
    for (const i of [0, 1, 63, 64, 65, list.count - 1]) {
      const { at } = list.record(i);
      expect(list.indexFrom(at)).toBe(i);
      expect(list.indexFrom(at + 1)).toBe(i + 1);
    }
    expect(list.indexFrom(list.end)).toBe(list.count);
  });
});

describe('orders.json', () => {
  const root = rootOf('orders.json');

  it('has its members where the text of the file would have them', () => {
    const [date, meta, list] = [root.record(0), root.record(1), root.record(2)];
    const start = [
      '{',
      `  "generated_at": ${date.text},`,
      `  "meta": ${meta.text},`,
      '  "orders": [',
      `    ${orders.record(0).text}`,
    ].join('\n');
    expect(start.indexOf('"generated_at"')).toBe(date.at);
    expect(start.indexOf('"meta"')).toBe(meta.at);
    expect(start.indexOf('"orders"')).toBe(list.at);
    expect(start.indexOf('[')).toBe(orders.start);
    expect(start.indexOf('{"id"')).toBe(orders.record(0).at);
    expect(list.bytes).toBe(orders.end - orders.start);
    expect(root.end).toBe(orders.end + 2); // a line end and `}`
  });

  it('has containers inside its records', () => {
    const order = orders.record(5);
    const lines = order.inside()?.record(6).inside();
    expect(order.inside()?.kind).toBe('object');
    expect(order.inside()?.record(6).key).toBe('lines');
    expect(lines?.kind).toBe('list');
    const offset = order.text.indexOf('"lines":');
    const before = utf8Length(order.text.slice(0, offset));
    expect(order.inside()?.record(6).at).toBe(order.at + before);
    expect(lines?.start).toBe(order.at + before + '"lines":'.length);
    expect(root.record(0).inside()).toBeNull();
  });
});
```

The demo repeats some numbers of the Rust core. This test reads them from the Rust file, so that they cannot drift apart:

**File: `web/test/limits.test.ts`**

```ts
// The demo repeats numbers of the Rust core. They must stay the same.
import { readFile } from 'node:fs/promises';
import { beforeAll, expect, it } from 'vitest';
import { DRAW_CHECK_BYTES, LIMITS, ONE_LINE_BYTES, WINDOW_TEXT_BYTES } from '../src/demo/limits.ts';
import type { Limits } from '../src/protocol/index.ts';

const RUST_FILE = 'crates/bigjson-core/src/limits.rs';

/** The Rust constant for each limit that `hello` sends. */
const NAMES: Record<keyof Limits, string> = {
  windowRecords: 'WINDOW_MAX_RECORDS',
  openWhole: 'WHOLE_TEXT_MAX_BYTES',
  copy: 'COPY_MAX_BYTES',
  rawEdit: 'RAW_EDIT_MAX_BYTES',
  duplicate: 'DUPLICATE_MAX_BYTES',
  keepIds: 'KEPT_IDS_MAX',
  hash: 'IDENTITY_PART_BYTES',
  message: 'MESSAGE_MAX_BYTES',
};

const expressions = new Map<string, string>();

beforeAll(async () => {
  const source = await readFile(new URL(`../../${RUST_FILE}`, import.meta.url), 'utf8').catch(() => {
    throw new Error(`${RUST_FILE} is not there. Part 1 of the plan for phase 0 writes it.`);
  });
  for (const [, name, expression] of source.matchAll(/^pub const (\w+): \w+ = ([^;]+);/gm)) {
    expressions.set(name as string, expression as string);
  }
});

/** Works out a constant: a number, another constant, or a product of these. */
function rust(name: string): number {
  const expression = expressions.get(name);
  if (expression === undefined) throw new Error(`${RUST_FILE} has no constant ${name}.`);
  return expression.split('*').reduce((product, part) => {
    const factor = part.trim();
    if (/^\d[\d_]*$/.test(factor)) return product * Number(factor.replaceAll('_', ''));
    if (/^[A-Z]\w*$/.test(factor)) return product * rust(factor);
    throw new Error(`${RUST_FILE}: this test cannot work out ${name} = ${expression}.`);
  }, 1);
}

it.each(Object.entries(NAMES))('`%s` of `hello` is %s', (key, name) => {
  expect(LIMITS[key as keyof Limits]).toBe(rust(name));
});

it.each([
  ['ONE_LINE_MAX_BYTES', ONE_LINE_BYTES],
  ['WINDOW_MAX_TEXT_BYTES', WINDOW_TEXT_BYTES],
  ['DRAW_CHECK_MAX_BYTES', DRAW_CHECK_BYTES],
])('%s is the same in the demo', (name, value) => {
  expect(value).toBe(rust(name));
});
```

- [ ] **Step 2: Run them and see them fail**

```bash
npx vitest run test/text.test.ts test/containers.test.ts test/limits.test.ts
```

Expected:

```text
 FAIL  test/containers.test.ts [ test/containers.test.ts ]
Error: Cannot find module '../src/demo/containers.ts' imported from …/web/test/containers.test.ts
 FAIL  test/limits.test.ts [ test/limits.test.ts ]
Error: Cannot find module '../src/demo/limits.ts' imported from …/web/test/limits.test.ts
 FAIL  test/text.test.ts [ test/text.test.ts ]
Error: Cannot find module '../src/demo/text.ts' imported from …/web/test/text.test.ts
```

- [ ] **Step 3: Write the helpers for JSON text**

**File: `web/src/demo/text.ts`**

```ts
// Helpers for JSON text. The demo server cuts and measures text as the real one
// does: in UTF-8 bytes.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Size of a text in UTF-8 bytes. */
export const utf8Length = (text: string): number => encoder.encode(text).length;

/** The start of a text, at most `max` bytes long, cut between characters. */
export function cutToBytes(text: string, max: number): string {
  if (text.length * 3 <= max) return text;
  const bytes = encoder.encode(text);
  if (bytes.length <= max) return text;
  let end = max;
  // A byte 10xxxxxx is inside a character: go back to the start of that one.
  while (end > 0 && ((bytes[end] ?? 0) & 0xc0) === 0x80) end -= 1;
  return decoder.decode(bytes.subarray(0, end));
}

/** JSON text without the white space outside its strings. */
export const withoutSpace = (json: string): string =>
  json.replace(
    /("[^"\\]*(?:\\.[^"\\]*)*(?:"|$))|[ \t\r\n]+/gs,
    (_, string: string | undefined) => string ?? '',
  );

/** A child of a JSON array or object: where it is in the text around it. */
export interface Child {
  /** The name as written, with its quotes. Only in an object. */
  name?: string;
  /** Start of the item, or of the member's name. */
  start: number;
  /** Start of the value. The same as `start` in an array. */
  valueStart: number;
  /** After the value. */
  end: number;
}

const SPACE = /[ \t\r\n]*/y;
const TOKEN = /"[^"\\]*(?:\\.[^"\\]*)*"|[[\]{}]|[^\s,:[\]{}"]+|[,:\s]+/gsy;

function matchAt(pattern: RegExp, text: string, at: number): string {
  pattern.lastIndex = at;
  return pattern.exec(text)?.[0] ?? '';
}

/** Where the value that starts at `start` ends. */
function valueEnd(text: string, start: number): number {
  let depth = 0;
  let at = start;
  do {
    const token = matchAt(TOKEN, text, at);
    if (token === '') throw new Error('not valid JSON');
    if (token === '{' || token === '[') depth += 1;
    if (token === '}' || token === ']') depth -= 1;
    at += token.length;
  } while (depth > 0);
  return at;
}

/** The items or members of a valid JSON array or object; `null` for any other value. */
export function childrenOf(text: string): Child[] | null {
  const skipSpace = (at: number) => at + matchAt(SPACE, text, at).length;
  const open = skipSpace(0);
  const isObject = text[open] === '{';
  if (!isObject && text[open] !== '[') return null;
  const children: Child[] = [];
  let at = skipSpace(open + 1);
  while (text[at] !== '}' && text[at] !== ']') {
    const start = at;
    let name: string | undefined;
    if (isObject) {
      name = matchAt(TOKEN, text, at);
      at = skipSpace(at + name.length);
      at = skipSpace(at + 1); // the colon
    }
    const end = valueEnd(text, at);
    children.push({ ...(name !== undefined && { name }), start, valueStart: at, end });
    at = skipSpace(end);
    if (text[at] === ',') at = skipSpace(at + 1);
  }
  return children;
}
```

- [ ] **Step 4: Write the limits**

They repeat numbers of `crates/bigjson-core/src/limits.rs`, because the demo has no server to ask. The product's UI takes them from the answer to `hello`.

**File: `web/src/demo/limits.ts`**

```ts
import type { Limits } from '../protocol/index.ts';

// The numbers of the design spec that the demo server keeps to. The names in the
// comments are those of `crates/bigjson-core/src/limits.rs`.
const KIB = 1024;
const MIB = 1024 * KIB;

/** What `hello` tells the page. */
export const LIMITS: Limits = {
  windowRecords: 200, // WINDOW_MAX_RECORDS
  openWhole: MIB, // WHOLE_TEXT_MAX_BYTES
  copy: 16 * MIB, // COPY_MAX_BYTES
  rawEdit: MIB, // RAW_EDIT_MAX_BYTES
  duplicate: 16 * MIB, // DUPLICATE_MAX_BYTES
  keepIds: 1_000, // KEPT_IDS_MAX
  hash: 64 * KIB, // IDENTITY_PART_BYTES
  message: 40 * MIB, // MESSAGE_MAX_BYTES
};

/** Longest one-line text: ONE_LINE_MAX_BYTES. */
export const ONE_LINE_BYTES = 4 * KIB;

/** A window is cut after this much text: WINDOW_MAX_TEXT_BYTES. */
export const WINDOW_TEXT_BYTES = 4 * MIB;

/** Largest record that is checked for validity just to draw it: DRAW_CHECK_MAX_BYTES. */
export const DRAW_CHECK_BYTES = MIB;
```

- [ ] **Step 5: Write the containers**

**File: `web/src/demo/containers.ts`**

```ts
// Gives the sample records places in files. The files do not exist, so their
// byte offsets are made up, but they fit together as those of a real file do.
//
// A long list is cut into blocks of 64 records. Every block has the same fixed
// number of bytes, so the block of any offset or record number is one division.
// Inside a block each record takes the bytes of its text, and the bytes that are
// left over are blanks, shared out among the records:
//
// - In a JSONL file they stand at the end of the line. JSON allows that, and
//   they are part of the record's text. A broken line gets none.
// - In an array they stand between the items, so they are part of no record.
//
// So in a JSONL file `at + bytes + 1` of a record is the `at` of the next one.

import type { RecordId, ViewKind } from '../protocol/index.ts';
import type { SampleFile, SampleList, SampleMember, SampleRecord } from './data.ts';
import { DRAW_CHECK_BYTES, LIMITS, ONE_LINE_BYTES } from './limits.ts';
import { childrenOf, cutToBytes, utf8Length, withoutSpace } from './text.ts';

/** A record with its place in the file. */
export interface DemoRecord {
  id: RecordId;
  /** Offset of the record's first byte; for a member, of its name. */
  at: number;
  /** Size of the text; for a member, of its value. */
  bytes: number;
  /** The member's name, unescaped. */
  key?: string;
  /** `null` when the record is too large to be checked just to draw it. */
  valid: boolean | null;
  /** Why the record is broken. */
  reason?: string;
  /** The text as it is in the file. Only its start, if `bytes` is above 1 MiB. */
  text: string;
  /** The record's value as a container; `null` if it is no array or object. */
  inside: () => Container | null;
}

/** A list of records at known places in a file. */
export interface Container {
  kind: ViewKind;
  /** Offset of the container's first byte. */
  start: number;
  /** Offset after its last byte. */
  end: number;
  count: number;
  /** The record at a position from 0 to `count` - 1. */
  record: (index: number) => DemoRecord;
  /** The position of the first record that starts at `offset` or later; `count` if there is none. */
  indexFrom: (offset: number) => number;
}

const BLOCK_RECORDS = 64;
const KEPT_BLOCKS = 256;

// ------------------------------------------------------------------ whole files

export interface FileLayout {
  /** Size of the file. */
  size: number;
  root: Container;
}

/** The places of all records of a sample file. */
export function layOut(file: SampleFile): FileLayout {
  if (Array.isArray(file.content)) return document(file.content);
  const root = longList(file.content, 0, 'lines');
  return { size: root.end, root };
}

/** A document whose root is an object. Its members stand on lines of their own. */
function document(members: SampleMember[]): FileLayout {
  const records: DemoRecord[] = [];
  let offset = 2; // after `{` and a line end
  for (const { key, value } of members) {
    const at = offset + 2; // two blanks
    const name = `${JSON.stringify(key)}: `;
    const valueAt = at + utf8Length(name);
    let record: DemoRecord;
    if (typeof value === 'string') {
      record = smallRecord(value, at, valueAt, key);
    } else {
      const list = longList(value, valueAt, 'array');
      record = {
        id: String(at),
        at,
        bytes: list.end - list.start,
        key,
        valid: list.end - list.start > DRAW_CHECK_BYTES ? null : true,
        text: startOf(list),
        inside: () => list,
      };
    }
    records.push(record);
    offset = valueAt + record.bytes + 2; // a comma, or nothing after the last, and a line end
  }
  // The last member has no comma, so `}` stands at `offset` - 1. A line end follows.
  return { size: offset + 1, root: shortList(records, 'object', 0, offset) };
}

// ---------------------------------------------------------------- long lists

/** Bytes that follow each record at least: a line end; or `,`, a line end and four blanks. */
const GAP = { lines: 1, array: 6 };

function longList(list: SampleList, start: number, form: 'lines' | 'array'): Container {
  const { count } = list;
  const blockBytes = Math.round(list.recordBytes * BLOCK_RECORDS);
  // In an array, `[`, a line end and four blanks stand before the first item.
  const first = form === 'lines' ? start : start + 6;
  const blockStart = (block: number) => first + block * blockBytes;
  const lastBlock = Math.floor((count - 1) / BLOCK_RECORDS);
  const lastBlockRecords = count - lastBlock * BLOCK_RECORDS;
  const recordsEnd = blockStart(lastBlock) + Math.round((blockBytes * lastBlockRecords) / BLOCK_RECORDS);
  const kept = new Map<number, DemoRecord[]>();

  function makeBlock(block: number): DemoRecord[] {
    const isLast = block === lastBlock;
    const samples = Array.from({ length: isLast ? lastBlockRecords : BLOCK_RECORDS }, (_, i) =>
      list.make(block * BLOCK_RECORDS + i),
    );
    const sizes = samples.map((sample) => utf8Length(sample.text));
    const used = sizes.reduce((sum, size) => sum + size + GAP[form], 0);
    const spare = (isLast ? recordsEnd : blockStart(block + 1)) - blockStart(block) - used;
    if (spare < 0) throw new Error(`block ${block} needs ${-spare} more bytes`);
    const takers = form === 'lines' ? samples.filter((sample) => sample.valid).length : samples.length;
    let taken = 0;
    let offset = blockStart(block);
    return samples.map((sample, i) => {
      let blanks = 0;
      if (form === 'array' || sample.valid) {
        blanks = Math.floor(spare / takers) + (taken < spare % takers ? 1 : 0);
        taken += 1;
      }
      const record = listRecord(sample, offset, form === 'lines' ? blanks : 0);
      offset += (sizes[i] as number) + blanks + GAP[form];
      return record;
    });
  }

  function blockAt(block: number): DemoRecord[] {
    let records = kept.get(block);
    if (!records) {
      records = makeBlock(block);
      if (kept.size >= KEPT_BLOCKS) kept.clear();
      kept.set(block, records);
    }
    return records;
  }

  return {
    kind: 'list',
    start,
    end: form === 'lines' ? recordsEnd : recordsEnd + 1, // `]`
    count,
    record: (index) => blockAt(Math.floor(index / BLOCK_RECORDS))[index % BLOCK_RECORDS] as DemoRecord,
    indexFrom: (offset) => {
      const block = Math.floor((offset - first) / blockBytes);
      if (block < 0) return 0;
      if (block > lastBlock) return count;
      const inBlock = blockAt(block).findIndex((record) => record.at >= offset);
      return inBlock < 0 ? Math.min(count, (block + 1) * BLOCK_RECORDS) : block * BLOCK_RECORDS + inBlock;
    },
  };
}

function listRecord(sample: SampleRecord, at: number, blanks: number): DemoRecord {
  const record = smallRecord(sample.text + ' '.repeat(blanks), at, at);
  if (sample.valid) return record;
  return { ...record, valid: false, reason: sample.reason, inside: () => null };
}

/** The first bytes of a long array, as they are in the file. */
function startOf(list: Container): string {
  let text = '[\n    ';
  let end = list.start + 6;
  for (let i = 0; i < Math.min(list.count, BLOCK_RECORDS); i++) {
    const record = list.record(i);
    if (i > 0) text += `,${' '.repeat(record.at - end - 6)}\n    `;
    text += record.text;
    end = record.at + record.bytes;
  }
  return text;
}

// --------------------------------------------------- values that fit in memory

function smallRecord(text: string, at: number, valueAt: number, key?: string): DemoRecord {
  return {
    id: String(at),
    at,
    bytes: utf8Length(text),
    ...(key !== undefined && { key }),
    valid: true,
    text,
    inside: () => valueContainer(text, valueAt),
  };
}

/** The items or members of a value whose text starts at `valueAt` in the file. */
function valueContainer(text: string, valueAt: number): Container | null {
  const children = childrenOf(text);
  if (!children) return null;
  let index = 0;
  let offset = valueAt;
  const offsetOf = (to: number) => {
    offset += utf8Length(text.slice(index, to));
    index = to;
    return offset;
  };
  const records = children.map((child) => {
    const at = offsetOf(child.start);
    const childAt = offsetOf(child.valueStart);
    const key = child.name === undefined ? undefined : (JSON.parse(child.name) as string);
    return smallRecord(text.slice(child.valueStart, child.end), at, childAt, key);
  });
  const value = text.trimEnd();
  return shortList(records, value.endsWith('}') ? 'object' : 'list', valueAt, valueAt + utf8Length(value));
}

function shortList(records: DemoRecord[], kind: ViewKind, start: number, end: number): Container {
  return {
    kind,
    start,
    end,
    count: records.length,
    record: (index) => records[index] as DemoRecord,
    indexFrom: (offset) => {
      const index = records.findIndex((record) => record.at >= offset);
      return index < 0 ? records.length : index;
    },
  };
}

// ----------------------------------------------------------------- what is sent

/** The text of a record in a window, and whether it was cut. */
export function textToSend(record: DemoRecord, whole: boolean): { text: string; cut: boolean } {
  const isLarge = record.bytes > LIMITS.openWhole;
  if (whole && !isLarge) return { text: record.text, cut: false };
  // In a broken line nobody can say what is outside the strings: it stays as it is.
  const line = record.valid === false ? record.text : withoutSpace(record.text);
  const text = cutToBytes(line, ONE_LINE_BYTES);
  return { text, cut: isLarge || text.length < line.length };
}
```

- [ ] **Step 6: Run the tests and see them pass**

```bash
npx vitest run test/text.test.ts test/containers.test.ts test/limits.test.ts
```

Expected: `Tests  45 passed (45)`.

- [ ] **Step 7: Run all checks**

```bash
npm run check && npm run typecheck && npm test && npm run build
```

Expected: no error, `Tests  61 passed (61)`.

- [ ] **Step 8: Commit**

```bash
git add src/demo/text.ts src/demo/limits.ts src/demo/containers.ts test/text.test.ts test/containers.test.ts test/limits.test.ts
git commit -m "feat: give the sample records places in their files"
```

### Task 5: The demo server and its transport

**Files:**
- Create: `web/src/demo/handler.ts`, `web/src/demo/server.ts`, `web/src/demo/transport.ts`, `web/src/demo/handlers/hello.ts`
- Test: `web/test/connect.ts` (a helper), `web/test/transport.test.ts`

**Interfaces:**
- Consumes: `Transport` and the helper types (Task 2); `SAMPLE_FILES` (Task 3); `layOut`, `Container`, `LIMITS` (Task 4).
- Produces, for tests of the UI:
  - `createDemoTransport(server?: DemoServer): Transport`. Two transports on one server are two tabs.
  - `new DemoServer({ samples?, delay? })`. `samples` replaces the four files, for a test with records of its own. `delay: (message: RequestMessage) => number` gives the wait of each request in milliseconds.
  - in `web/test/connect.ts`: `connect(server?: DemoServer): TestTab` with `transport`, `events`, `lastId()`, `ask(op, fields)` and `next(ev)`; and `settle()`, which waits until all requests are answered
- Produces, for packages 1f and 1g: **how to add a handler**
  - **The file:** a new file `web/src/demo/handlers/<group>.ts`. The server finds it by itself: no list is edited. Two handlers for one `op` are an error at the start.
  - **The default export:** an object from `op` to handler, with `satisfies Handlers`.
  - **The signature:** `type Handler<O extends Op> = (fields: Fields<O>, call: Call) => Answers[O] | Promise<Answers[O]>`. `fields` are the fields of the request without `id` and `op`. The returned value is the answer; the server adds `re`.
  - **To fail:** `throw new Refusal(code, message)`. The page gets the event `error` with its `re`.
  - **To send an event:** `call.send(event)` sends it to the tab that asked, at once and so before the answer. `call.server.sendToAll(event)` sends it to all tabs. `call.afterAnswer(work)` runs `work` after the answer was sent, for events that must follow it, such as `view.records`.
  - **To be stopped by `cancel`:** the server ends the request with the error `cancelled` by itself, until the last `afterAnswer` work is done. A handler with long work looks at `call.signal`.
  - **State:** `call.server.file(id)` and `call.tab.view(id)` give an open file or view, or refuse with `not_open`. State of a new group, such as preferences, belongs to one server: keep it in a `WeakMap<DemoServer, …>` in the file of the group.

  An example, `web/src/demo/handlers/hint.ts`:

  ```ts
  import type { Handlers } from '../handler.ts';

  export default {
    'view.hint': ({ view }, { tab }) => {
      tab.view(view); // refuses with `not_open`
      return {};
    },
  } satisfies Handlers;
  ```

- [ ] **Step 1: Write the failing test**

**File: `web/test/connect.ts`**

```ts
import { DemoServer } from '../src/demo/server.ts';
import { createDemoTransport } from '../src/demo/transport.ts';
import type { Answers, ErrorReport, ServerEvent } from '../src/protocol/index.ts';
import type { EventName, EventOf, Fields, Op, Transport } from '../src/transport.ts';

/** One tab of a demo server, as a test uses it. */
export interface TestTab {
  transport: Transport;
  /** Everything that is no answer, in order. */
  events: ServerEvent[];
  /** The id that `ask` used last. */
  lastId: () => number;
  /** Resolves with the answer, or rejects with the event `error`. */
  ask: <O extends Op>(op: O, fields: Fields<O>) => Promise<Answers[O]>;
  /** The next event with this name. */
  next: <E extends EventName>(ev: E) => Promise<EventOf<E>>;
}

export function connect(server: DemoServer = new DemoServer()): TestTab {
  const transport = createDemoTransport(server);
  const events: ServerEvent[] = [];
  const waiting = new Map<
    number,
    { resolve: (answer: never) => void; reject: (error: ErrorReport) => void }
  >();
  let id = 0;
  transport.onMessage((message) => {
    if (!('ev' in message)) {
      waiting.get(message.re)?.resolve(message as never);
      return;
    }
    events.push(message);
    if (message.ev === 'error' && message.re !== undefined) waiting.get(message.re)?.reject(message);
  });
  return {
    transport,
    events,
    lastId: () => id,
    ask: (op, fields) =>
      new Promise((resolve, reject) => {
        id += 1;
        waiting.set(id, { resolve, reject });
        transport.send({ id, op, ...fields } as Parameters<Transport['send']>[0]);
      }),
    next: (ev) =>
      new Promise((resolve) => {
        const stop = transport.onMessage((message) => {
          if (!('ev' in message) || message.ev !== ev) return;
          stop();
          resolve(message as never);
        });
      }),
  };
}

/**
 * Waits until everything that was asked for has been answered. It counts turns of
 * the event loop, not time, so it is long enough on a busy computer too: opening a
 * connection and answering a request take one turn each.
 */
export async function settle(): Promise<void> {
  for (let turn = 0; turn < 40; turn++) await new Promise((resolve) => setTimeout(resolve));
}
```

**File: `web/test/transport.test.ts`**

```ts
// What `src/transport.ts` promises, checked on the demo transport.
import { describe, expect, it, vi } from 'vitest';
import { DemoServer, DemoTab } from '../src/demo/server.ts';
import { createDemoTransport } from '../src/demo/transport.ts';
import type { RequestMessage } from '../src/protocol/index.ts';
import type { ConnectionState, ServerMessage, Transport } from '../src/transport.ts';
import { connect, settle } from './connect.ts';

function record(transport: Transport): { messages: ServerMessage[]; states: ConnectionState[] } {
  const messages: ServerMessage[] = [];
  const states: ConnectionState[] = [];
  transport.onMessage((message) => messages.push(message));
  transport.onState((state) => states.push(state));
  return { messages, states };
}

const ids = (messages: ServerMessage[]) => messages.map((message) => ('re' in message ? message.re : null));

describe('answers', () => {
  it('an answer carries the `re` of its request', async () => {
    const transport = createDemoTransport();
    const { messages } = record(transport);
    transport.send({ id: 41, op: 'hello' });
    transport.send({ id: 7, op: 'hello' });
    await settle();
    expect(ids(messages)).toEqual([41, 7]);
  });

  it('an answer never arrives in the turn of its request', async () => {
    const transport = createDemoTransport();
    const { messages } = record(transport);
    await settle();
    transport.send({ id: 1, op: 'hello' });
    await Promise.resolve();
    expect(messages).toEqual([]);
    await settle();
    expect(ids(messages)).toEqual([1]);
  });

  it('answers can come in another order than their requests', async () => {
    const server = new DemoServer({ delay: (message) => (message.id === 1 ? 20 : 0) });
    const transport = createDemoTransport(server);
    const { messages } = record(transport);
    transport.send({ id: 1, op: 'hello' });
    transport.send({ id: 2, op: 'hello' });
    await vi.waitUntil(() => messages.length === 2);
    expect(ids(messages)).toEqual([2, 1]);
  });

  it('`hello` answers with the open files', async () => {
    const { ask } = connect();
    const hello = await ask('hello', {});
    expect(hello.files.map(({ name, kind, records, pending }) => [name, kind, records, pending])).toEqual([
      ['events-2026-12.jsonl', 'jsonl', 1_000_000, 0],
      ['orders.json', 'json', 3, 0],
      ['users.jsonl', 'jsonl', 48_210, 0],
      ['clickstream-2026.jsonl', 'jsonl', 1_200_000_000, 0],
    ]);
    expect(hello.limits.windowRecords).toBe(200);
    expect(hello).toMatchObject({ readOnly: false, roots: [] });
    expect(hello.run).not.toBe((await connect().ask('hello', {})).run);
  });
});

describe('failed requests', () => {
  it('an `op` without a handler gets the error `internal`, which names it', async () => {
    const { ask, lastId } = connect();
    const error = await ask('schema.infer', { file: 1, container: [] }).catch((event) => event);
    expect(error).toMatchObject({ ev: 'error', re: lastId(), code: 'internal' });
    expect(error.message).toContain('`schema.infer`');
  });

  it.each([
    ['no JSON', '{"id": 1', undefined],
    ['no object', 'null', undefined],
    ['no `id`', '{"op": "hello"}', undefined],
    ['no `op`', '{"id": 3}', 3],
  ])('a message with %s gets the error `bad_request`', async (_, text, re) => {
    const received: string[] = [];
    new DemoTab(new DemoServer(), (answer) => received.push(answer)).receive(text);
    expect(received).toEqual([]);
    await settle();
    expect(received.map((answer) => JSON.parse(answer))).toEqual([
      { ev: 'error', code: 'bad_request', message: expect.any(String), ...(re !== undefined && { re }) },
    ]);
  });
});

describe('messages cross as JSON text', () => {
  it('a value without JSON text cannot be sent', () => {
    const transport = createDemoTransport();
    const message = { id: 1n, op: 'hello' } as unknown as RequestMessage;
    expect(() => transport.send(message)).toThrow(TypeError);
  });

  it('a change to a message after sending, or to an answer, does not reach the other side', async () => {
    const { ask, transport } = connect();
    const { messages } = record(transport);
    const message: RequestMessage = { id: 900, op: 'hello' };
    transport.send(message);
    message.id = 901;
    await settle();
    expect(ids(messages)).toEqual([900]);

    (await ask('hello', {})).files.length = 0;
    expect((await ask('hello', {})).files).toHaveLength(4);
  });
});

describe('the state of the connection', () => {
  it('is `connecting`, then `open`, then `closed`', async () => {
    const transport = createDemoTransport();
    const { states } = record(transport);
    expect(transport.state).toBe('connecting');
    await settle();
    expect(transport.state).toBe('open');
    transport.close();
    expect(transport.state).toBe('closed');
    transport.close();
    expect(states).toEqual(['open', 'closed']);
  });

  it('a request sent before it is open is kept, and goes before later ones', async () => {
    const transport = createDemoTransport();
    const { messages } = record(transport);
    transport.onState((state) => {
      if (state === 'open') transport.send({ id: 2, op: 'hello' });
    });
    transport.send({ id: 1, op: 'hello' });
    await settle();
    expect(ids(messages)).toEqual([1, 2]);
  });

  it('a request sent after it is closed throws', () => {
    const transport = createDemoTransport();
    transport.close();
    expect(() => transport.send({ id: 1, op: 'hello' })).toThrow('closed');
  });

  it('nothing comes after `closed`, also when it never opened', async () => {
    const early = createDemoTransport();
    const seen = record(early);
    early.send({ id: 1, op: 'hello' });
    early.close();
    const open = createDemoTransport();
    const seenOpen = record(open);
    await settle();
    open.send({ id: 1, op: 'hello' });
    open.close();
    await settle();
    expect([seen.messages, seen.states]).toEqual([[], ['closed']]);
    expect([seenOpen.messages, seenOpen.states]).toEqual([[], ['open', 'closed']]);
  });

  it('a listener can be taken away', async () => {
    const transport = createDemoTransport();
    const messages: ServerMessage[] = [];
    const stop = transport.onMessage((message) => messages.push(message));
    stop();
    transport.send({ id: 1, op: 'hello' });
    await settle();
    expect(messages).toEqual([]);
  });
});
```

- [ ] **Step 2: Run it and see it fail**

```bash
npx vitest run test/transport.test.ts
```

Expected:

```text
 FAIL  test/transport.test.ts [ test/transport.test.ts ]
Error: Cannot find module '../src/demo/server.ts' imported from …/web/test/transport.test.ts
```

- [ ] **Step 3: Write what a handler is made of**

**File: `web/src/demo/handler.ts`**

```ts
// What a handler of the demo server is made of. See `server.ts`.
import type { Answers, ErrorCode, ServerEvent } from '../protocol/index.ts';
import type { Fields, Op } from '../transport.ts';
import type { DemoServer, DemoTab } from './server.ts';

/** What a handler can use besides the fields of its request. */
export interface Call {
  /** The `id` of the request, for the `re` of an event. */
  readonly id: number;
  /** The open files, shared by all tabs. */
  readonly server: DemoServer;
  /** The tab that asked, with its views. */
  readonly tab: DemoTab;
  /** Aborted when the request is stopped with `cancel` or the tab is closed. */
  readonly signal: AbortSignal;
  /** Sends an event to this tab now, so before the answer. For all tabs: `server.sendToAll`. */
  send(event: ServerEvent): void;
  /**
   * Runs `work` after the answer was sent. For events that must come later than
   * the answer, such as `view.records`. The request can be stopped until `work`
   * is done. Several calls run one after the other.
   */
  afterAnswer(work: () => void | Promise<void>): void;
}

/** Answers one kind of request. To fail, it throws a `Refusal`. */
export type Handler<O extends Op> = (fields: Fields<O>, call: Call) => Answers[O] | Promise<Answers[O]>;

/** The default export of a file in `handlers/`. */
export type Handlers = { readonly [O in Op]?: Handler<O> };

/** Thrown by a handler: the request is answered by the event `error`. */
export class Refusal extends Error {
  readonly code: ErrorCode;

  constructor(code: ErrorCode, message: string) {
    super(message);
    this.code = code;
  }
}
```

- [ ] **Step 4: Write the server**

**File: `web/src/demo/server.ts`**

```ts
// The demo server: it answers the requests of design spec, section 12, from the
// sample files. It holds the open files, the tabs and their views, and passes
// each request to the handler of its `op`.
//
// To answer one more request, add a file to `handlers/` whose default export is
// a `Handlers` object. It is found by itself. See `handler.ts`.
import type {
  ErrorReport,
  FileId,
  OpenFile,
  RequestMessage,
  ServerEvent,
  ViewId,
} from '../protocol/index.ts';
import type { Op, ServerMessage } from '../transport.ts';
import { type Container, layOut } from './containers.ts';
import { SAMPLE_FILES, type SampleFile } from './data.ts';
import { type Call, type Handler, type Handlers, Refusal } from './handler.ts';

const handlers = collect(import.meta.glob<Handlers>('./handlers/*.ts', { eager: true, import: 'default' }));

function collect(files: Record<string, Handlers>): Map<string, Handler<Op>> {
  const found = new Map<string, Handler<Op>>();
  for (const [file, group] of Object.entries(files)) {
    for (const [op, handler] of Object.entries(group)) {
      if (found.has(op)) throw new Error(`${file}: there is already a handler for ${op}`);
      // The key ties the handler to its fields; a map cannot say that.
      found.set(op, handler as Handler<Op>);
    }
  }
  return found;
}

/** An open file. */
export interface DemoFile {
  /** What the page is told about it. */
  info: OpenFile;
  root: Container;
  /** The number of the latest change state. */
  rev: number;
}

/** An open view. It belongs to one tab. */
export interface DemoView {
  id: ViewId;
  file: DemoFile;
  container: Container;
}

export interface DemoOptions {
  /** The files that can be opened. The four sample files, if absent. */
  samples?: readonly SampleFile[];
  /**
   * How long a request waits before it is worked on, in milliseconds. With
   * different times, answers come in another order than their requests.
   */
  delay?: (message: RequestMessage) => number;
}

export class DemoServer {
  /** A random name for this run. */
  readonly run = crypto.randomUUID();
  readonly tabs = new Set<DemoTab>();
  readonly samples: readonly SampleFile[];
  readonly delay: (message: RequestMessage) => number;
  readonly #files = new Map<FileId, DemoFile>();
  #lastFile = 0;
  #lastView = 0;

  /** Starts with all its files open, as if they stood on the command line. */
  constructor(options: DemoOptions = {}) {
    this.delay = options.delay ?? (() => 0);
    this.samples = options.samples ?? SAMPLE_FILES;
    for (const { dir, name } of this.samples) this.openFile(dir + name);
  }

  /** The open files, in the order they were opened. */
  get files(): OpenFile[] {
    return [...this.#files.values()].map((file) => file.info);
  }

  /** An open file by its id. */
  file(id: FileId): DemoFile {
    const file = this.#files.get(id);
    if (!file) throw new Refusal('not_open', 'This file is not open.');
    return file;
  }

  /** Opens a sample file that is not open yet. */
  openFile(path: string): DemoFile {
    const sample = this.samples.find(({ dir, name }) => dir + name === path);
    if (!sample) throw new Refusal('not_found', `No file at \`${path}\``);
    const { size, root } = layOut(sample);
    this.#lastFile += 1;
    const { name, kind } = sample;
    const info = { id: this.#lastFile, path, name, kind, size, pending: 0, records: root.count };
    const file = { info, root, rev: 0 };
    this.#files.set(info.id, file);
    return file;
  }

  /** Closes a file and every view on it, in all tabs. */
  closeFile(id: FileId): void {
    const file = this.file(id);
    this.#files.delete(id);
    for (const tab of this.tabs) {
      for (const view of tab.views.values()) if (view.file === file) tab.views.delete(view.id);
    }
  }

  /** A number for a new view. No number is used twice. */
  nextViewId(): ViewId {
    this.#lastView += 1;
    return this.#lastView;
  }

  sendToAll(event: ServerEvent): void {
    for (const tab of this.tabs) tab.send(event);
  }
}

/** The server's side of one connection. */
export class DemoTab {
  readonly views = new Map<ViewId, DemoView>();
  readonly #server: DemoServer;
  readonly #deliver: (text: string) => void;
  readonly #running = new Map<number, { op: string; stop: AbortController }>();

  /** @param deliver takes each message to the page, as JSON text */
  constructor(server: DemoServer, deliver: (text: string) => void) {
    this.#server = server;
    this.#deliver = deliver;
    server.tabs.add(this);
  }

  /** An open view of this tab by its id. */
  view(id: ViewId): DemoView {
    const view = this.views.get(id);
    if (!view) throw new Refusal('not_open', 'This view is not open.');
    return view;
  }

  /** Takes a message of the page. Its answer comes in a later turn of the event loop. */
  receive(text: string): void {
    const { request: message, error } = readRequest(text);
    if (!message) {
      setTimeout(() => this.send({ ev: 'error', ...error }));
      return;
    }
    const stop = new AbortController();
    this.#running.set(message.id, { op: message.op, stop });
    void this.#work(message, stop.signal).finally(() => this.#running.delete(message.id));
  }

  /** Stops a request that is still worked on: it ends with the error `cancelled`. */
  stop(id: number, ops: readonly Op[]): void {
    const request = this.#running.get(id);
    if (request && (ops as readonly string[]).includes(request.op)) request.stop.abort();
  }

  send(message: ServerMessage): void {
    if (this.#server.tabs.has(this)) this.#deliver(JSON.stringify(message));
  }

  close(): void {
    this.#server.tabs.delete(this);
    for (const { stop } of this.#running.values()) stop.abort();
  }

  async #work(message: RequestMessage, signal: AbortSignal): Promise<void> {
    const { id, op, ...fields } = message;
    const stopped = new Promise<never>((_, reject) => {
      signal.addEventListener('abort', () => reject(new Refusal('cancelled', 'The request was stopped.')));
    });
    stopped.catch(() => {}); // a stop may come when nobody waits any more
    const later: (() => void | Promise<void>)[] = [];
    const call: Call = {
      id,
      server: this.#server,
      tab: this,
      signal,
      send: (event) => {
        if (!signal.aborted) this.send(event);
      },
      afterAnswer: (work) => later.push(work),
    };
    try {
      await Promise.race([
        new Promise((resolve) => setTimeout(resolve, this.#server.delay(message))),
        stopped,
      ]);
      const handler = handlers.get(op);
      if (!handler) throw new Refusal('internal', `The demo server has no handler for \`${op}\`.`);
      const answer = await Promise.race([handler(fields as Parameters<typeof handler>[0], call), stopped]);
      this.send({ ...answer, re: id });
      for (const work of later) await Promise.race([work(), stopped]);
    } catch (error) {
      this.send({ ev: 'error', re: id, ...report(error, op) });
    }
  }
}

function report(error: unknown, op: string): ErrorReport {
  if (error instanceof Refusal) return { code: error.code, message: error.message };
  return { code: 'internal', message: `The demo server failed on \`${op}\`: ${error}` };
}

type Envelope = { request: RequestMessage; error?: never } | { request?: never; error: ErrorReport };

/** Reads the envelope of a request. The handler reads its fields. */
function readRequest(text: string): Envelope {
  const refuse = (message: string, re?: number): Envelope => ({
    error: { ...(re !== undefined && { re }), code: 'bad_request', message },
  });
  let message: unknown;
  try {
    message = JSON.parse(text);
  } catch {
    return refuse('The message is not valid JSON.');
  }
  const { id, op } = (message ?? {}) as { id?: unknown; op?: unknown };
  if (typeof id !== 'number') return refuse('The message has no `id`.');
  if (typeof op !== 'string') return refuse('The message has no `op`.', id);
  return { request: message as RequestMessage };
}
```

- [ ] **Step 5: Write the transport**

**File: `web/src/demo/transport.ts`**

```ts
import type { RequestMessage } from '../protocol/index.ts';
import type { ConnectionState, ServerMessage, Transport } from '../transport.ts';
import { DemoServer, DemoTab } from './server.ts';

/**
 * A connection to a demo server. Two transports on the same server are two tabs
 * on the same bigjson: they share the open files, but not the views.
 */
export function createDemoTransport(server: DemoServer = new DemoServer()): Transport {
  return new DemoTransport(server);
}

class DemoTransport implements Transport {
  state: ConnectionState = 'connecting';
  #tab: DemoTab | null = null;
  #waiting: string[] = [];
  readonly #messageListeners = new Set<(message: ServerMessage) => void>();
  readonly #stateListeners = new Set<(state: ConnectionState) => void>();

  constructor(server: DemoServer) {
    setTimeout(() => {
      if (this.state === 'closed') return;
      const tab = new DemoTab(server, (text) => this.#receive(text));
      this.#tab = tab;
      for (const text of this.#waiting) tab.receive(text);
      this.#waiting = [];
      this.#setState('open');
    });
  }

  send(message: RequestMessage): void {
    if (this.state === 'closed') throw new Error('The connection is closed.');
    const text = JSON.stringify(message);
    if (this.#tab) this.#tab.receive(text);
    else this.#waiting.push(text);
  }

  onMessage(listener: (message: ServerMessage) => void): () => void {
    this.#messageListeners.add(listener);
    return () => this.#messageListeners.delete(listener);
  }

  onState(listener: (state: ConnectionState) => void): () => void {
    this.#stateListeners.add(listener);
    return () => this.#stateListeners.delete(listener);
  }

  close(): void {
    if (this.state === 'closed') return;
    this.#tab?.close();
    this.#waiting = [];
    this.#setState('closed');
  }

  #receive(text: string): void {
    for (const listener of this.#messageListeners) {
      if (this.state === 'closed') return; // an earlier listener closed it
      listener(JSON.parse(text) as ServerMessage); // each gets a copy of its own
    }
  }

  #setState(state: ConnectionState): void {
    this.state = state;
    for (const listener of this.#stateListeners) listener(state);
  }
}
```

- [ ] **Step 6: Write the first handler**

**File: `web/src/demo/handlers/hello.ts`**

```ts
import { version } from '../../../package.json';
import type { Handlers } from '../handler.ts';
import { LIMITS } from '../limits.ts';

export default {
  // `version` is that of the page, so the page has no reason to reload.
  hello: (_, { server }) => ({
    version,
    run: server.run,
    readOnly: false,
    roots: [],
    limits: LIMITS,
    files: server.files,
  }),
} satisfies Handlers;
```

- [ ] **Step 7: Run the test and see it pass**

```bash
npx vitest run test/transport.test.ts
```

Expected: `Tests  16 passed (16)`.

- [ ] **Step 8: Run all checks**

```bash
npm run check && npm run typecheck && npm test && npm run build
```

Expected: no error, `Tests  77 passed (77)`.

- [ ] **Step 9: Commit**

```bash
git add src/demo/handler.ts src/demo/server.ts src/demo/transport.ts src/demo/handlers/hello.ts test/connect.ts test/transport.test.ts
git commit -m "feat: add the demo server and its transport"
```

### Task 6: Views and windows

**Files:**
- Create: `web/src/demo/handlers/view.ts`, `web/src/demo/handlers/cancel.ts`
- Test: `web/test/views.test.ts`

**Interfaces:**
- Consumes: `Handlers`, `Refusal`, `Call` and `DemoTab.stop(id: number, ops: readonly Op[]): void` (Task 5); `Container`, `textToSend` (Task 4); `connect` (Task 5).
- Produces: the requests `view.open` with `spec: null`, `view.window`, `view.close` and `cancel`.

- [ ] **Step 1: Write the failing tests**

There is one test for each rule of design spec, section 12, "Requests".

**File: `web/test/views.test.ts`**

```ts
// One test for each rule of design spec, section 12, about views and windows.
import { beforeEach, describe, expect, it } from 'vitest';
import { layOut } from '../src/demo/containers.ts';
import { SAMPLE_FILES, type SampleFile, type SampleRecord } from '../src/demo/data.ts';
import { DemoServer } from '../src/demo/server.ts';
import { utf8Length } from '../src/demo/text.ts';
import type { View, ViewRecord, ViewWindow, ViewWindowAnswer } from '../src/protocol/index.ts';
import { connect, type TestTab } from './connect.ts';

let tab: TestTab;
beforeEach(() => {
  tab = connect();
});

async function open(name: string, container: (string | number)[] = []): Promise<View> {
  const file = (await tab.ask('hello', {})).files.find((other) => other.name === name);
  return (await tab.ask('view.open', { file: file?.id ?? 0, container, spec: null })).view;
}

/** A window of 5 records from the start, unless `fields` says otherwise. */
const windowOf = (view: View, fields: Partial<ViewWindow> = {}): Promise<ViewWindowAnswer> =>
  tab.ask('view.window', {
    view: view.id,
    from: { fraction: 0 },
    dir: 1,
    count: 5,
    inclusive: true,
    ...fields,
  });

const numbers = (window: ViewWindowAnswer) => window.records.map((record) => record.number);

async function recordAt(view: View, number: number): Promise<ViewRecord> {
  const [record] = (await windowOf(view, { from: { number }, count: 1 })).records;
  if (!record) throw new Error(`no record ${number}`);
  return record;
}

describe('view.open', () => {
  it('answers with the kind, the number of records and the byte span', async () => {
    const { files } = await tab.ask('hello', {});
    expect(await open('users.jsonl')).toEqual({
      id: expect.any(Number),
      kind: 'list',
      records: 48_210,
      start: 0,
      end: files.find((file) => file.name === 'users.jsonl')?.size,
    });
    expect(await open('orders.json')).toMatchObject({ kind: 'object', records: 3, start: 0 });
  });

  it('gives each view its own number', async () => {
    expect((await open('users.jsonl')).id).not.toBe((await open('users.jsonl')).id);
  });

  it('refuses a file that is not open: `not_open`', async () => {
    const answer = tab.ask('view.open', { file: 99, container: [], spec: null });
    await expect(answer).rejects.toMatchObject({ code: 'not_open' });
  });

  it('refuses a spec, which the demo does not know yet', async () => {
    const answer = tab.ask('view.open', { file: 1, container: [], spec: { mode: 'filter', text: 'a' } });
    await expect(answer).rejects.toMatchObject({ code: 'internal' });
  });
});

describe('a container path', () => {
  it('leads into `orders` by the id of its record', async () => {
    const root = await open('orders.json');
    const member = await recordAt(root, 3);
    const orders = await open('orders.json', [member.id]);
    expect(orders).toMatchObject({ kind: 'list', records: 250_000 });
    expect(orders.start).toBeGreaterThan(member.at);
    expect(orders.end).toBe(orders.start + (member.bytes ?? 0));
    const window = await windowOf(orders);
    expect(numbers(window)).toEqual([1, 2, 3, 4, 5]);
    expect(JSON.parse(window.records[0]?.text ?? '').id).toBe(700_000);
  });

  it('goes on with positions and keys', async () => {
    const member = await recordAt(await open('orders.json'), 3);
    const order = await recordAt(await open('orders.json', [member.id]), 6);
    const lines = await open('orders.json', [member.id, 5, 'lines']);
    expect(lines.kind).toBe('list');
    const texts = (await windowOf(lines, { count: 200 })).records.map((record) => JSON.parse(record.text));
    expect(texts).toEqual(JSON.parse(order.text).lines);
  });

  it('starts with a record id in a JSONL file too', async () => {
    const record = await recordAt(await open('users.jsonl'), 1_000);
    const flags = await open('users.jsonl', [record.id, 'flags']);
    expect(flags).toMatchObject({ kind: 'object', records: 2 });
    expect(flags.start).toBeGreaterThan(record.at);
  });

  it('that leads to no container is refused: `container_gone`', async () => {
    const [date, , orders] = (await windowOf(await open('orders.json'))).records.map(({ id }) => id);
    const wrong = [['1'], [date], [orders, 250_000], [orders, 0, 'nothing'], [orders, 0, 'status']];
    for (const container of wrong) {
      const answer = open('orders.json', container as (string | number)[]);
      await expect(answer, JSON.stringify(container)).rejects.toMatchObject({ code: 'container_gone' });
    }
  });
});

describe('view.window: from', () => {
  it('{id} starts at that record', async () => {
    const view = await open('events-2026-12.jsonl');
    const { id } = await recordAt(view, 500_000);
    expect(numbers(await windowOf(view, { from: { id }, count: 3 }))).toEqual([500_000, 500_001, 500_002]);
  });

  it('{id} of no record is refused: `bad_id`', async () => {
    const view = await open('users.jsonl');
    const { at } = await recordAt(view, 10);
    for (const id of [String(at + 1), `0${at}`, `${at}+1`, 'start+1', '', String(view.end)]) {
      const answer = windowOf(view, { from: { id } });
      await expect(answer, id).rejects.toMatchObject({ code: 'bad_id' });
    }
  });

  it('{fraction} is a share of the bytes, and snaps to the next record start', async () => {
    const view = await open('clickstream-2026.jsonl');
    const [record] = (await windowOf(view, { from: { fraction: 0.6 }, count: 1 })).records;
    const [before] = (
      await windowOf(view, { from: { id: record?.id ?? '' }, dir: -1, inclusive: false })
    ).records.slice(-1);
    const offset = view.start + 0.6 * ((view.end ?? 0) - view.start);
    expect(record?.at).toBeGreaterThanOrEqual(offset);
    expect(before?.at).toBeLessThan(offset);
  });

  it('{fraction} worked out from `at` leads back to the record', async () => {
    const back = async (view: View, { id, at }: ViewRecord) => {
      const fraction = (at - view.start) / ((view.end ?? 0) - view.start);
      const window = await windowOf(view, { from: { fraction }, count: 1 });
      expect(window.records[0]?.id).toBe(id);
    };
    const member = await recordAt(await open('orders.json'), 3);
    const views = [await open('orders.json'), await open('orders.json', [member.id])];
    for (const name of ['events-2026-12.jsonl', 'users.jsonl', 'clickstream-2026.jsonl']) {
      views.push(await open(name));
    }
    for (const view of views) {
      for (const record of (await windowOf(view, { count: 200 })).records) await back(view, record);
    }
    const clicks = await open('clickstream-2026.jsonl');
    for (const number of [777_777_777, 1_199_999_801]) {
      const { records } = await windowOf(clicks, { from: { number }, count: 200 });
      expect(records).toHaveLength(200);
      for (const record of records) await back(clicks, record);
    }
  });

  it('{fraction} is rounded down to a whole byte', async () => {
    const view = await open('users.jsonl');
    const { id, at } = await recordAt(view, 1_000);
    const fraction = (at + 0.75) / (view.end ?? 0);
    expect((await windowOf(view, { from: { fraction }, count: 1 })).records[0]?.id).toBe(id);
  });

  it('{fraction} past the last record start takes the last record', async () => {
    const view = await open('users.jsonl');
    expect(numbers(await windowOf(view, { from: { fraction: 1 } }))).toEqual([48_210]);
  });

  it('{fraction} below 0 counts as 0, and above 1 as 1', async () => {
    const view = await open('users.jsonl');
    expect(numbers(await windowOf(view, { from: { fraction: -0.1 }, count: 1 }))).toEqual([1]);
    expect(numbers(await windowOf(view, { from: { fraction: 1.0000000002 } }))).toEqual([48_210]);
  });

  it('a number that JSON cannot carry arrives as `null`, and is refused', async () => {
    const window = windowOf(await open('users.jsonl'), { from: { fraction: Number.NaN } });
    await expect(window).rejects.toMatchObject({ code: 'bad_request' });
  });

  it('{number} starts at the record with that number', async () => {
    const view = await open('clickstream-2026.jsonl');
    const window = await windowOf(view, { from: { number: 1_204_331 }, count: 2 });
    expect(numbers(window)).toEqual([1_204_331, 1_204_332]);
  });

  it('{number} out of range takes the nearest record', async () => {
    const view = await open('users.jsonl');
    expect((await recordAt(view, 0)).number).toBe(1);
    expect((await recordAt(view, 1_000_000)).number).toBe(48_210);
  });
});

describe('view.window: dir, inclusive, count', () => {
  it('dir -1 goes towards the start, and the records stay in file order', async () => {
    const view = await open('users.jsonl');
    const { id } = await recordAt(view, 100);
    expect(numbers(await windowOf(view, { from: { id }, dir: -1, count: 3 }))).toEqual([98, 99, 100]);
  });

  it('inclusive false leaves out the record that `from` names', async () => {
    const view = await open('users.jsonl');
    const { id } = await recordAt(view, 100);
    const after = await windowOf(view, { from: { id }, inclusive: false, count: 2 });
    const before = await windowOf(view, { from: { id }, dir: -1, inclusive: false, count: 2 });
    expect([numbers(after), numbers(before)]).toEqual([
      [101, 102],
      [98, 99],
    ]);
  });

  it('count is capped at 200', async () => {
    expect((await windowOf(await open('users.jsonl'), { count: 5_000 })).records).toHaveLength(200);
  });

  it('a wrong `dir` or `count` is refused: `bad_request`', async () => {
    const view = await open('users.jsonl');
    for (const fields of [{ dir: 0 as 1 }, { count: 1.5 }, { count: -1 }]) {
      await expect(windowOf(view, fields)).rejects.toMatchObject({ code: 'bad_request' });
    }
  });
});

describe('view.window: end, checked, rev', () => {
  it('`end` is null while there are more records that way', async () => {
    const view = await open('users.jsonl');
    expect((await windowOf(view)).end).toBeNull();
    expect((await windowOf(view, { from: { fraction: 1 }, dir: -1 })).end).toBeNull();
  });

  it('`end` is "end" as soon as the last record that way is in the window', async () => {
    const view = await open('users.jsonl');
    const down = await windowOf(view, { from: { number: 48_206 } });
    const up = await windowOf(view, { from: { number: 5 }, dir: -1 });
    expect([numbers(down).at(-1), down.end]).toEqual([48_210, 'end']);
    expect([numbers(up)[0], up.end]).toEqual([1, 'end']);
  });

  it('`end` is "end" with no records behind the last one', async () => {
    const view = await open('users.jsonl');
    const window = await windowOf(view, { from: { fraction: 1 }, inclusive: false });
    expect(window).toMatchObject({ records: [], end: 'end' });
  });

  it('an empty container has no records and the end "end"', async () => {
    const view = await open('events-2026-12.jsonl');
    const { records } = await windowOf(view, { count: 200 });
    const untagged = records.find((record) => record.text.includes('"tags":[]'));
    const tags = await open('events-2026-12.jsonl', [untagged?.id ?? '', 'tags']);
    expect(tags).toMatchObject({ kind: 'list', records: 0 });
    expect(await windowOf(tags)).toMatchObject({ records: [], end: 'end' });
  });

  it('`checked` is 0 without a spec, and `rev` is 0 without changes', async () => {
    expect(await windowOf(await open('users.jsonl'))).toMatchObject({ checked: 0, rev: 0 });
  });
});

describe('a record in a window', () => {
  it('has `id`, `at`, `number`, `bytes`, `valid` and `text`, and nothing without meaning', async () => {
    const [record] = (await windowOf(await open('users.jsonl'))).records;
    expect(record).toEqual({
      id: '0',
      at: 0,
      number: 1,
      bytes: expect.any(Number),
      valid: true,
      text: expect.stringMatching(/^\{"id":1,.*\}$/),
    });
  });

  it('has the `key` of a member in an object container', async () => {
    const { records } = await windowOf(await open('orders.json'));
    expect(records.map(({ key, number }) => [key, number])).toEqual([
      ['generated_at', 1],
      ['meta', 2],
      ['orders', 3],
    ]);
    expect(records[0]).toMatchObject({ text: '"2026-12-20T02:15:00Z"', bytes: 22 });
  });

  it('a broken record has `valid` false, the `reason` of the server and its text', async () => {
    const events = SAMPLE_FILES[0] as SampleFile;
    const { root } = layOut(events);
    let index = 0;
    while (root.record(index).valid) index += 1;
    const record = await recordAt(await open(events.name), index + 1);
    expect(record).toMatchObject({ valid: false, reason: 'the value is not complete' });
    expect(record.text).toBe(root.record(index).text);
    expect(record.bytes).toBe(utf8Length(record.text));
  });

  it('a record above 1 MiB is not checked: `valid` is null, and its text is cut', async () => {
    const orders = await recordAt(await open('orders.json'), 3);
    expect(orders.valid).toBeNull();
    expect(orders.bytes).toBeGreaterThan(300_000_000);
    expect(orders.cut).toBe(true);
    expect(orders.text).toMatch(/^\[\{"id":700000,/);
  });
});

describe('the text of a record', () => {
  async function longOrder(whole: boolean): Promise<ViewRecord> {
    const member = await recordAt(await open('orders.json'), 3);
    const view = await open('orders.json', [member.id]);
    let from = 1;
    for (;;) {
      const { records } = await windowOf(view, { from: { number: from }, count: 200, whole });
      const long = records.find((record) => (record.bytes ?? 0) > 4096);
      if (long) return long;
      from += 200;
    }
  }

  it('is one line without white space outside strings', async () => {
    const [record] = (await windowOf(await open('users.jsonl'))).records;
    expect(record?.text).toBe(JSON.stringify(JSON.parse(record?.text ?? '')));
    expect(record?.bytes).toBeGreaterThan(utf8Length(record?.text ?? ''));
  });

  it('is at most 4 KiB long, with `cut`', async () => {
    const record = await longOrder(false);
    expect(record.cut).toBe(true);
    expect(utf8Length(record.text)).toBeLessThanOrEqual(4096);
    expect(utf8Length(record.text)).toBeGreaterThan(4092);
  });

  it('is the text as it stands in the file with `whole`', async () => {
    const order = await longOrder(true);
    expect(order).not.toHaveProperty('cut');
    expect(utf8Length(order.text)).toBe(order.bytes);

    const [user] = (await windowOf(await open('users.jsonl'), { whole: true })).records;
    expect(utf8Length(user?.text ?? '')).toBe(user?.bytes);
  });

  it('stays one line with `whole` for a record above 1 MiB', async () => {
    const { records } = await windowOf(await open('orders.json'), { whole: true });
    expect(records[2]).toMatchObject({ key: 'orders', cut: true });
    expect(utf8Length(records[2]?.text ?? '')).toBeLessThanOrEqual(4096);
  });

  it('of all records of a window is at most 4 MiB, and `end` says that there is more', async () => {
    const text = JSON.stringify('x'.repeat(1_000_000));
    const make = (): SampleRecord => ({ text, valid: true });
    const content = { count: 10, recordBytes: text.length + 1, make };
    const big: SampleFile = { dir: '/', name: 'big.jsonl', kind: 'jsonl', sizeLabel: '10 MB', content };
    tab = connect(new DemoServer({ samples: [big] }));
    const view = await open('big.jsonl');
    const down = await windowOf(view, { count: 10, whole: true });
    const up = await windowOf(view, { from: { fraction: 1 }, dir: -1, count: 10, whole: true });
    expect([numbers(down), down.end]).toEqual([[1, 2, 3, 4], null]);
    expect([numbers(up), up.end]).toEqual([[7, 8, 9, 10], null]);
  });
});

describe('view.close', () => {
  it('closes the view', async () => {
    const view = await open('users.jsonl');
    expect(await tab.ask('view.close', { view: view.id })).toEqual({ re: tab.lastId() });
    await expect(windowOf(view)).rejects.toMatchObject({ code: 'not_open' });
    await expect(tab.ask('view.close', { view: view.id })).rejects.toMatchObject({ code: 'not_open' });
  });

  it('a view of another tab is not open: `not_open`', async () => {
    const server = new DemoServer();
    tab = connect(server);
    const view = await open('users.jsonl');
    tab = connect(server);
    await expect(windowOf(view)).rejects.toMatchObject({ code: 'not_open' });
  });
});

describe('cancel', () => {
  it('ends a `view.window` that is still worked on with the error `cancelled`', async () => {
    tab = connect(new DemoServer({ delay: ({ op }) => (op === 'view.window' ? 1_000 : 0) }));
    const view = await open('users.jsonl');
    const window = windowOf(view);
    const target = tab.lastId();
    const stopped = expect(window).rejects.toMatchObject({ re: target, code: 'cancelled' });
    expect(await tab.ask('cancel', { target })).toEqual({ re: tab.lastId() });
    await stopped;
  });

  it('answers also when there is nothing to stop', async () => {
    const window = await windowOf(await open('users.jsonl'));
    expect(window.records).toHaveLength(5);
    expect(await tab.ask('cancel', { target: tab.lastId() })).toEqual({ re: tab.lastId() });
    expect(await tab.ask('cancel', { target: 12_345 })).toEqual({ re: tab.lastId() });
    expect(tab.events).toEqual([]);
  });
});
```

- [ ] **Step 2: Run them and see them fail**

```bash
npx vitest run test/views.test.ts
```

Expected: `Tests  39 failed | 1 passed (40)`. The one that passes expects a refusal with `internal`, which it gets for another reason. For example:

```text
 FAIL  test/views.test.ts > view.open > answers with the kind, the number of records and the byte span
Unknown Error: The demo server has no handler for `view.open`.
```

- [ ] **Step 3: Write the handlers for views**

**File: `web/src/demo/handlers/view.ts`**

```ts
import type { ContainerPath, ViewRecord, WindowFrom } from '../../protocol/index.ts';
import { type Container, type DemoRecord, textToSend } from '../containers.ts';
import { type Handlers, Refusal } from '../handler.ts';
import { LIMITS, WINDOW_TEXT_BYTES } from '../limits.ts';
import { utf8Length } from '../text.ts';

export default {
  'view.open': ({ file: id, container: path, spec }, { server, tab }) => {
    const file = server.file(id);
    const container = follow(file.root, path);
    if (spec !== null)
      throw new Refusal('internal', 'The demo server has no filter and no schema check yet.');
    const view = { id: server.nextViewId(), file, container };
    tab.views.set(view.id, view);
    const { kind, count, start, end } = container;
    return { view: { id: view.id, kind, records: count, start, end } };
  },

  'view.window': ({ view: id, from, dir, count, inclusive, whole = false }, { tab }) => {
    const { file, container } = tab.view(id);
    if (dir !== 1 && dir !== -1) throw new Refusal('bad_request', '`dir` must be 1 or -1.');
    if (!Number.isInteger(count) || count < 0) {
      throw new Refusal('bad_request', '`count` must be a whole number.');
    }
    const most = Math.min(count, LIMITS.windowRecords);
    const isInside = (index: number) => index >= 0 && index < container.count;

    const records: ViewRecord[] = [];
    let textBytes = 0;
    let index = placeOf(container, from) + (inclusive ? 0 : dir);
    for (; isInside(index) && records.length < most; index += dir) {
      const record = toSend(container.record(index), index, whole);
      textBytes += utf8Length(record.text);
      if (textBytes > WINDOW_TEXT_BYTES && records.length > 0) break;
      records.push(record);
    }
    if (dir < 0) records.reverse();
    // Without a spec no record is tested.
    return { rev: file.rev, records, end: isInside(index) ? null : 'end', checked: 0 };
  },

  'view.close': ({ view }, { tab }) => {
    tab.view(view);
    tab.views.delete(view);
    return {};
  },
} satisfies Handlers;

/** The container that a path leads to. */
function follow(root: Container, path: ContainerPath): Container {
  let container = root;
  path.forEach((step, depth) => {
    const index = depth === 0 ? indexOfId(container, step) : indexOfStep(container, step);
    const inside = index === null ? null : container.record(index).inside();
    if (!inside) throw new Refusal('container_gone', 'This list or object is no longer there.');
    container = inside;
  });
  return container;
}

/** The position of the record with an id, or `null`. */
function indexOfId(container: Container, id: string | number): number | null {
  if (typeof id !== 'string' || !/^\d+$/.test(id)) return null;
  const index = container.indexFrom(Number(id));
  return index < container.count && container.record(index).id === id ? index : null;
}

/** The position of an item, or of the last member with a name, or `null`. */
function indexOfStep(container: Container, step: string | number): number | null {
  if (container.kind === 'list') {
    return typeof step === 'number' && Number.isInteger(step) && step >= 0 && step < container.count
      ? step
      : null;
  }
  for (let index = container.count - 1; index >= 0; index--) {
    if (container.record(index).key === step) return index;
  }
  return null;
}

/** The position of the record that `from` names. */
function placeOf(container: Container, from: WindowFrom): number {
  const last = Math.max(0, container.count - 1);
  if ('id' in from) {
    const index = indexOfId(container, from.id);
    if (index === null) throw new Refusal('bad_id', 'This record is no longer there.');
    return index;
  }
  if ('fraction' in from) {
    const { fraction } = from;
    if (typeof fraction !== 'number') throw new Refusal('bad_request', '`fraction` must be a number.');
    // As `Extent::at` in the core. Rounded down: a fraction worked out from the
    // `at` of a record can come out a little too low or too high, and must still
    // lead back to that record.
    const share = Math.min(1, Math.max(0, fraction));
    const offset = container.start + Math.floor(share * (container.end - container.start));
    return Math.min(last, container.indexFrom(offset));
  }
  if (!Number.isInteger(from.number)) throw new Refusal('bad_request', '`number` must be a whole number.');
  return Math.min(last, Math.max(0, from.number - 1));
}

function toSend(record: DemoRecord, index: number, whole: boolean): ViewRecord {
  const { id, at, bytes, key, valid, reason } = record;
  const { text, cut } = textToSend(record, whole);
  return {
    id,
    at,
    number: index + 1,
    ...(key !== undefined && { key }),
    bytes,
    valid,
    ...(reason !== undefined && { reason }),
    text,
    ...(cut && { cut }),
  };
}
```

- [ ] **Step 4: Write the handler for `cancel`**

**File: `web/src/demo/handlers/cancel.ts`**

```ts
import type { Handlers } from '../handler.ts';

export default {
  // A request that is done, or was never sent, is no error: the page cannot know
  // that the answer is already on its way. A stopped `view.open` ends in another
  // way, by a `view.count`: that belongs to the count, which the demo has not yet.
  cancel: ({ target }, { tab }) => {
    tab.stop(target, ['view.window', 'save', 'save.as', 'export']);
    return {};
  },
} satisfies Handlers;
```

- [ ] **Step 5: Run the tests and see them pass**

```bash
npx vitest run test/views.test.ts
```

Expected: `Tests  40 passed (40)`.

- [ ] **Step 6: Run all checks**

```bash
npm run check && npm run typecheck && npm test && npm run build
```

Expected: no error, `Tests  117 passed (117)`.

- [ ] **Step 7: Commit**

```bash
git add src/demo/handlers/view.ts src/demo/handlers/cancel.ts test/views.test.ts
git commit -m "feat: answer views and windows in the demo server"
```

### Task 7: Opening and closing files

**Files:**
- Create: `web/src/demo/handlers/file.ts`
- Test: `web/test/files.test.ts`

**Interfaces:**
- Consumes: `Handlers`, `Refusal`, `Call`, `DemoServer.openFile(path)`, `DemoServer.closeFile(id)`, `DemoServer.sendToAll(event)`, `connect` (Task 5); the requests for views (Task 6).
- Produces: the requests `file.open` and `file.close`, and the event `files.updated`.

- [ ] **Step 1: Write the failing tests**

**File: `web/test/files.test.ts`**

```ts
import { expect, it } from 'vitest';
import { DemoServer } from '../src/demo/server.ts';
import { connect, settle } from './connect.ts';

const USERS = '/data/exports/users.jsonl';

it('file.open finds the file that is open already, and tells nobody', async () => {
  const { ask, events } = connect();
  const { files } = await ask('hello', {});
  const { file } = await ask('file.open', { path: USERS });
  expect(file).toEqual(files.find((open) => open.path === USERS));
  await settle();
  expect(events).toEqual([]);
});

it('file.close closes the file for all tabs, with its views', async () => {
  const server = new DemoServer();
  const [one, two] = [connect(server), connect(server)];
  const { file } = await one.ask('file.open', { path: USERS });
  const { view } = await two.ask('view.open', { file: file.id, container: [], spec: null });

  expect(await one.ask('file.close', { file: file.id })).toEqual({ re: one.lastId() });

  expect((await two.ask('hello', {})).files.map((open) => open.path)).not.toContain(USERS);
  await expect(two.ask('view.close', { view: view.id })).rejects.toMatchObject({ code: 'not_open' });
  await expect(one.ask('file.close', { file: file.id })).rejects.toMatchObject({ code: 'not_open' });
});

it('file.open opens a closed file again, under a new id, as the last one', async () => {
  const { ask } = connect();
  const old = (await ask('file.open', { path: USERS })).file;
  await ask('file.close', { file: old.id });
  const { file } = await ask('file.open', { path: USERS, as: 'jsonl' });
  expect(file).toEqual({ ...old, id: expect.any(Number) });
  expect(file.id).not.toBe(old.id);
  expect((await ask('hello', {})).files.at(-1)).toEqual(file);
});

it('files.updated goes to all tabs when a file is closed or opened, after the answer', async () => {
  const server = new DemoServer();
  const [one, two] = [connect(server), connect(server)];
  const { file } = await one.ask('file.open', { path: USERS });
  const order: string[] = [];
  one.transport.onMessage((message) => order.push('ev' in message ? message.ev : 'answer'));

  const told = [one.next('files.updated'), two.next('files.updated')];
  await one.ask('file.close', { file: file.id });
  for (const event of await Promise.all(told)) expect(event.files).toHaveLength(3);

  const toldAgain = [one.next('files.updated'), two.next('files.updated')];
  await one.ask('file.open', { path: USERS });
  for (const event of await Promise.all(toldAgain)) expect(event.files.at(-1)?.path).toBe(USERS);
  expect(order).toEqual(['answer', 'files.updated', 'answer', 'files.updated']);
});

it('file.open refuses a path without a file, and a folder', async () => {
  const { ask } = connect();
  await expect(ask('file.open', { path: '/data/no.json' })).rejects.toMatchObject({
    code: 'not_found',
    message: 'No file at `/data/no.json`',
  });
  await expect(ask('file.open', { path: '/data/exports' })).rejects.toMatchObject({ code: 'is_folder' });
});

it('file.open refuses to read a sample as another kind', async () => {
  const { ask } = connect();
  const { file } = await ask('file.open', { path: USERS });
  await ask('file.close', { file: file.id });
  await expect(ask('file.open', { path: USERS, as: 'json' })).rejects.toMatchObject({ code: 'internal' });
});
```

- [ ] **Step 2: Run them and see them fail**

```bash
npx vitest run test/files.test.ts
```

Expected: every test fails, for example:

```text
 FAIL  test/files.test.ts > file.open finds the file that is open already, and tells nobody
Unknown Error: The demo server has no handler for `file.open`.
```

- [ ] **Step 3: Write the handlers**

**File: `web/src/demo/handlers/file.ts`**

```ts
import { type Call, type Handlers, Refusal } from '../handler.ts';

/** Tells every tab about the open files, after the answer. */
const tellAll = ({ server, afterAnswer }: Call) =>
  afterAnswer(() => server.sendToAll({ ev: 'files.updated', files: server.files }));

export default {
  'file.open': ({ path, as }, call) => {
    const open = call.server.files.find((file) => file.path === path);
    if (open) return { file: open };
    if (call.server.samples.some(({ dir }) => dir.startsWith(`${path.replace(/\/$/, '')}/`))) {
      throw new Refusal('is_folder', `\`${path}\` is a folder.`);
    }
    const sample = call.server.samples.find(({ dir, name }) => dir + name === path);
    if (sample && as && as !== sample.kind) {
      throw new Refusal('internal', `The demo server reads \`${sample.name}\` only as ${sample.kind}.`);
    }
    const file = call.server.openFile(path);
    tellAll(call);
    return { file: file.info };
  },

  'file.close': ({ file }, call) => {
    call.server.closeFile(file);
    tellAll(call);
    return {};
  },
} satisfies Handlers;
```

- [ ] **Step 4: Run the tests and see them pass**

```bash
npx vitest run test/files.test.ts
```

Expected: `Tests  6 passed (6)`.

- [ ] **Step 5: Run all checks**

```bash
npm run check && npm run typecheck && npm test && npm run build
```

Expected: no error, `Tests  123 passed (123)`.

- [ ] **Step 6: Commit**

```bash
git add src/demo/handlers/file.ts test/files.test.ts
git commit -m "feat: open and close files in the demo server"
```

### Task 8: The demo page

**Files:**
- Create: `web/demo.html`, `web/src/demo/main.ts`, `web/src/demo/page.ts`, `web/src/demo/demo.css`
- Test: `web/test/page.test.ts`, `web/test/shipped.test.ts`

**Interfaces:**
- Consumes: `Transport`, `Fields`, `Op` (Task 2); `createDemoTransport` (Task 5); `buildPages` (Task 1).
- Produces: `runDemo(root: HTMLElement, transport: Transport): void`, and the page `/demo.html` of `npm run dev`. The page test of Task 1 checks `demo.html` too, because it reads every HTML file of `web/`.

- [ ] **Step 1: Write the failing test of the page**

**File: `web/test/page.test.ts`**

```ts
// @vitest-environment happy-dom
import { beforeEach, expect, it } from 'vitest';
import { runDemo } from '../src/demo/page.ts';
import { createDemoTransport } from '../src/demo/transport.ts';
import type { OpenFile, RequestMessage, ViewRecord } from '../src/protocol/index.ts';
import type { ServerMessage, Transport } from '../src/transport.ts';
import { settle } from './connect.ts';

let root: HTMLElement;
beforeEach(() => {
  root = document.createElement('main');
  document.body.replaceChildren(root);
});

const lines = () => [...root.querySelectorAll('.records li')].map((line) => line.textContent);

async function click(label: string): Promise<void> {
  const found = [...root.querySelectorAll('button')].find((button) => button.textContent === label);
  if (!found) throw new Error(`no button "${label}"`);
  found.click();
  await settle();
}

async function start(transport: Transport): Promise<void> {
  runDemo(root, transport);
  await settle();
}

it('shows the four files, and the records of the chosen one as text', async () => {
  await start(createDemoTransport());
  const names = [...root.querySelectorAll('.files button')].map((button) => button.textContent);
  expect(names).toEqual(['events-2026-12.jsonl', 'orders.json', 'users.jsonl', 'clickstream-2026.jsonl']);

  await click('users.jsonl');
  expect(lines()).toHaveLength(50);
  expect(lines()[0]).toMatch(/^1\{"id":1,"name":/);
});

it('shows the next window after the first', async () => {
  await start(createDemoTransport());
  await click('users.jsonl');
  await click('Next records');
  expect(lines()).toHaveLength(100);
  expect(lines()[50]).toMatch(/^51\{"id":51,/);
});

it('leads into `orders` and back', async () => {
  await start(createDemoTransport());
  await click('orders.json');
  expect(lines()).toHaveLength(3);
  const zoom = root.querySelectorAll<HTMLButtonElement>('.records li:last-child button');
  expect(zoom).toHaveLength(1);
  zoom[0]?.click();
  await settle();
  expect(lines()).toHaveLength(50);
  expect(lines()[0]).toMatch(/^1\{"id":700000,/);

  await click('Back to the file');
  expect(lines()).toHaveLength(3);
});

it('shows the file that was clicked last', async () => {
  await start(createDemoTransport());
  await click('events-2026-12.jsonl');
  const buttons = [...root.querySelectorAll<HTMLButtonElement>('.files button')];
  buttons[3]?.click();
  buttons[1]?.click();
  buttons[2]?.click();
  await settle();
  expect(root.querySelector('.place .name')?.textContent).toBe('users.jsonl');
  expect(lines()).toHaveLength(50);
  expect(root.querySelector('.note')?.textContent).toBe('');
});

it('shows HTML in names, keys and values as text and creates no element', async () => {
  const html = '<script>alert(1)</script><b>bold</b><img src=x onerror=alert(1)>';
  await start(transportWith(html));
  await click(html);
  expect(lines()).toEqual([`1${html}: ${html}: ${JSON.stringify(html)}`]);
  expect(root.querySelectorAll('script, b, img')).toHaveLength(0);
});

/** A transport that answers with one record, with `html` in every text. */
function transportWith(html: string): Transport {
  const file: OpenFile = {
    id: 1,
    path: html,
    name: html,
    kind: 'json',
    size: 1,
    pending: 0,
    records: 1,
  };
  const record: ViewRecord = {
    id: '0',
    at: 0,
    number: 1,
    key: html,
    bytes: 1,
    valid: false,
    reason: html,
    text: JSON.stringify(html),
  };
  const answers: Record<string, object> = {
    hello: { files: [file] },
    'view.open': { view: { id: 1, kind: 'object', records: 1, start: 0, end: 1 } },
    'view.window': { rev: 0, records: [record], end: 'end', checked: 0 },
  };
  const listeners = new Set<(message: ServerMessage) => void>();
  return {
    state: 'open',
    send({ id, op }: RequestMessage) {
      setTimeout(() => {
        for (const listener of listeners) listener({ re: id, ...answers[op] } as ServerMessage);
      });
    },
    onMessage(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    onState: () => () => {},
    close() {},
  };
}
```

- [ ] **Step 2: Run it and see it fail**

```bash
npx vitest run test/page.test.ts
```

Expected:

```text
 FAIL  test/page.test.ts [ test/page.test.ts ]
Error: Failed to resolve import "../src/demo/page.ts" from "test/page.test.ts". Does the file exist?
```

- [ ] **Step 3: Write the page**

**File: `web/src/demo/page.ts`**

```ts
// The demo page: a plain look at what the transport delivers. It is not the
// product's UI. It knows the interface `Transport` and nothing of the demo server.
import type { Answers, ContainerPath, OpenFile, View, ViewRecord } from '../protocol/index.ts';
import type { Fields, Op, Transport } from '../transport.ts';

const WINDOW = 50; // records

/** Shows the files of the server, and the records of the chosen one, in `root`. */
export function runDemo(root: HTMLElement, transport: Transport): void {
  const ask = asker(transport);
  const files = element('div', 'files');
  const place = element('div', 'place');
  const records = element('ol', 'records');
  const next = button('Next records');
  next.disabled = true;
  const note = element('p', 'note');
  note.setAttribute('role', 'status');
  root.append(files, place, records, next, note);

  /** Counts the calls of `show`: an answer to an earlier one is dropped. */
  let turn = 0;
  let shown: View | null = null;

  transport.onState((state) => {
    if (state === 'closed') note.textContent = 'The connection is closed.';
  });
  run(async () => showFiles((await ask('hello', {})).files));

  function showFiles(open: OpenFile[]): void {
    files.replaceChildren(...open.map((file) => button(file.name, () => show(file, []))));
  }

  /** Shows a container of a file from its first record on. */
  function show(file: OpenFile, container: ContainerPath): void {
    turn += 1;
    const mine = turn;
    next.disabled = true;
    run(async () => {
      const old = shown;
      shown = null;
      if (old) await ask('view.close', { view: old.id });
      if (mine !== turn) return;
      const { view } = await ask('view.open', { file: file.id, container, spec: null });
      if (mine !== turn) {
        await ask('view.close', { view: view.id });
        return;
      }
      shown = view;
      const facts = `${file.size} bytes in the file, ${view.records ?? 'not yet known'} records here`;
      place.replaceChildren(element('strong', 'name', file.name), element('span', 'facts', facts));
      if (container.length > 0) place.append(button('Back to the file', () => show(file, [])));
      records.replaceChildren();

      let last: ViewRecord | undefined;
      const addWindow = async () => {
        next.disabled = true;
        const from = last ? { id: last.id } : { fraction: 0 };
        const window = await ask('view.window', {
          view: view.id,
          from,
          dir: 1,
          count: WINDOW,
          inclusive: !last,
        });
        if (mine !== turn) return;
        // Only the members of the file itself lead further. That is enough here.
        const zoom = (record: ViewRecord) => () => show(file, [record.id]);
        for (const record of window.records) {
          records.append(recordLine(record, container.length === 0 ? zoom(record) : null));
        }
        last = window.records.at(-1) ?? last;
        next.disabled = window.end === 'end';
      };
      next.onclick = () => run(addWindow);
      await addWindow();
    });
  }

  function run(work: () => Promise<void>): void {
    note.textContent = '';
    work().catch((error: Error) => {
      note.textContent = error.message;
    });
  }
}

/** One record as one line. Its text becomes a text node, never HTML. */
function recordLine(record: ViewRecord, zoom: (() => void) | null): HTMLLIElement {
  const line = element('li', record.valid === false ? 'broken' : '');
  line.append(element('span', 'number', String(record.number ?? '')));
  if (record.reason !== undefined) line.append(`${record.reason}: `);
  if (record.key !== undefined) line.append(`${record.key}: `);
  // The button stands before the text, because a long line is cut on screen.
  if (zoom && record.key !== undefined && /^[[{]/.test(record.text))
    line.append(button('Zoom in', zoom), ' ');
  line.append(record.text);
  if (record.cut) line.append('…');
  return line;
}

/** Sends a request and waits for its answer. The product's client comes in phase 1. */
function asker(transport: Transport): <O extends Op>(op: O, fields: Fields<O>) => Promise<Answers[O]> {
  const waiting = new Map<number, { resolve: (answer: never) => void; reject: (error: Error) => void }>();
  let id = 0;
  transport.onMessage((message) => {
    const isAnswer = !('ev' in message);
    if (!isAnswer && message.ev !== 'error') return;
    if (message.re === undefined) return;
    const request = waiting.get(message.re);
    waiting.delete(message.re);
    if (isAnswer) request?.resolve(message as never);
    else request?.reject(new Error(message.message));
  });
  return (op, fields) =>
    new Promise((resolve, reject) => {
      id += 1;
      waiting.set(id, { resolve, reject });
      transport.send({ id, op, ...fields } as Parameters<Transport['send']>[0]);
    });
}

function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  text = '',
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  return node;
}

function button(label: string, onClick?: () => void): HTMLButtonElement {
  const node = element('button', '', label);
  node.type = 'button';
  if (onClick) node.onclick = onClick;
  return node;
}
```

**File: `web/src/demo/main.ts`**

```ts
import { runDemo } from './page.ts';
import { createDemoTransport } from './transport.ts';

runDemo(document.body, createDemoTransport());
```

**File: `web/src/demo/demo.css`**

```css
body {
  margin: 16px;
  font:
    14px / 1.5 system-ui,
    sans-serif;
}

.files,
.place {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  align-items: center;
}

.records {
  margin: 12px 0;
  padding: 0;
  list-style: none;
  font:
    12px / 20px ui-monospace,
    monospace;
}

.records li {
  overflow: hidden;
  white-space: pre;
  text-overflow: ellipsis;
}

.records .number {
  display: inline-block;
  min-width: 12ch;
  color: gray;
}

.records .broken {
  color: firebrick;
}

.records button {
  margin-left: 1ch;
}
```

**File: `web/demo.html`**

```html
<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>bigjson: demo transport</title>
    <link rel="stylesheet" href="/src/demo/demo.css">
    <script type="module" src="/src/demo/main.ts"></script>
  </head>
  <body></body>
</html>
```

- [ ] **Step 4: Run the test and see it pass**

```bash
npx vitest run test/page.test.ts
```

Expected: `Tests  5 passed (5)`.

- [ ] **Step 5: Write the test that the demo is not shipped**

It guards the build from now on, so it passes at once. The next step shows that it can fail.

**File: `web/test/shipped.test.ts`**

```ts
// The demo is for development and tests. It must not be in the shipped build
// (design spec, section 15).
import { expect, it } from 'vitest';
import { buildPages } from './build.ts';

it('the build holds no demo code', async () => {
  const { files, sources } = await buildPages();
  // First that the list of sources works at all.
  expect(sources.some((path) => path.endsWith('/web/src/main.ts'))).toBe(true);
  expect(sources.filter((path) => path.includes('/src/demo/'))).toEqual([]);

  const names = [...files.keys()];
  expect(names.filter((name) => name.includes('demo'))).toEqual([]);
  // Names of sample files stay in the code when a build shortens everything else.
  const withSamples = names.filter((name) =>
    /clickstream-2026|createDemoTransport/.test(files.get(name) ?? ''),
  );
  expect(withSamples).toEqual([]);
}, 60_000);
```

```bash
npx vitest run test/shipped.test.ts
```

Expected: `Tests  1 passed (1)`.

- [ ] **Step 6: See that it can fail**

Add the line `import './demo/main.ts';` to `web/src/main.ts` and run the test again. Expected: it fails and lists the files of the demo:

```text
 FAIL  test/shipped.test.ts > the build holds no demo code
AssertionError: expected [ …(13) ] to deeply equal []
```

Take the line out again.

- [ ] **Step 7: Run all checks**

```bash
npm run check && npm run typecheck && npm test && npm run build
```

Expected: no error, `Tests  130 passed (130)`. The build still lists two files, without `demo.html`.

- [ ] **Step 8: Look at the page**

```bash
npm run dev
```

Open `http://localhost:5173/demo.html`. Expected: four buttons with the names of the sample files. A click on one shows 50 records, one on each line, and "Next records" adds 50 more. `orders.json` shows three members; "Zoom in" beside `orders` shows its records, and "Back to the file" leads back. `http://localhost:5173/` shows the one line of the product page. Stop the server with Ctrl+C.

- [ ] **Step 9: Commit**

```bash
git add demo.html src/demo/page.ts src/demo/main.ts src/demo/demo.css test/page.test.ts test/shipped.test.ts
git commit -m "feat: show sample records on a demo page"
```

## Decisions made in this part

Tools:

- **happy-dom, not jsdom.** jsdom 31.3.0 needs Node 22.22.2 or later, and `web/` promises 22.12. The tests need only elements, text and clicks.
- **`@types/node` 24:** the version of Node that CI uses. Vitest 5 itself supports Node 22, 24 and 26, but not 23 and 25.
- **The tests build the page themselves,** because CI runs them before `npm run build`.

Transport:

- **A request before the connection is open** is kept and sent first. **After it is closed,** `send` throws, so that a client cannot wait for an answer that never comes.
- **A closed transport never opens again.** Connecting again means a new transport: the server gives a new connection no views.
- **Answers may come in another order than their requests.** Only `re` ties them together.

Where section 12 leaves the server's answer open, the demo does this, and the server should do the same:

- **`checked`** is 0 without a spec: no record is tested.
- **`end`** is `"end"` as soon as the last record that way is in the window, not only in the next, empty answer.
- **`count`** above 200 is lowered to 200 without an error. 0 is allowed and gives no records.
- **`{number}`** out of range takes the first or last record, as the UI reference says for "Go to" (section 9).
- **`{fraction}`** below 0 counts as 0, and above 1 as 1. The offset is rounded down to a whole byte, as `Extent::at` of part 1 does. So a fraction that the UI worked out from the `at` of a record leads back to that record.
- **`inclusive: false` with a fraction or a number** leaves out the record that they lead to.
- **The 4 MiB of a window** count the bytes of the texts. The record that would pass the limit is left out, but the first record is always sent. With `dir` -1 the records nearest to `from` are kept.
- **The one-line text of a broken record** keeps its white space, because nobody can say what is outside its strings.
- **The reason of the broken lines** is "the value is not complete", one of the seven texts of `JsonFault` in part 1. Every one of them is cut inside the string of `path`, and all before the cut is valid.
- **`cut`** is the only mark of a cut text. No `…` is added to `text`.
- **A record above 1 MiB** has `valid: null`. The spec says so for lines; the demo does the same for the member `orders`.
- **A container path that leads nowhere** is refused with `container_gone`, also when its first record id does not exist. `bad_id` is only for `from`.
- **`records` of an open document** is the number of members or items of its root: 3 for `orders.json`.
- **`file.open` of an open file** answers with that file, whatever `as` says, and sends no event.
- **`files.updated`** comes after the answer to the request that caused it. It also goes to the tab that asked.
- **Views belong to one tab.** In another tab they are `not_open`.
- **`cancel`** always has an empty answer, also when the request has already ended.
- **An `error` that answers a request** has `re`, and neither `view` nor `file`. One that answers no request has the one that it is about.

Only in the demo:

- All four files are open at the start, as if they stood on the command line, and they are indexed at once. So `number` is always known, and `estimate`, `index.progress` and `pending` do not occur.
- An `op` without a handler gets `internal`. The real server answers an `op` that is not in the protocol with `bad_request`.
- A sample file can be opened only as its own kind; anything else is refused with `internal`. So is a spec.
- `version` in `hello` is that of `web/package.json`.
- A container path can lead to any array or object, not only to `orders`: the spec allows it, and the breadcrumb of the product shows every level (design spec, section 15).
- The names of people in the sample records are made up. They come from the approved preview.

## Checked

All tasks were carried out in order, from this document, in an empty copy of the repository: each run step gave the result written here. Then, on the finished folder:

| Command, in `web/` | Result |
|---|---|
| `npm ci` | 49 packages, 0 vulnerabilities |
| `npm run check` | 35 files, no error, no warning |
| `npm run typecheck` | no error, for `web/` and for `crates/bigjson/tests/typescript/` |
| `npm test` | 130 tests pass in 10 files; the same in 12 runs beside 14 busy processes |
| `npm run build` | `dist/index.html` and one script under `dist/assets/` |
| `npm run dev`, then `curl` | status 200 for `/`, `/demo.html`, their scripts and the style sheet |

Also checked, once, with a script that is not part of the plan: every block of `events`, `orders` and `users`, and 20,000 blocks spread over `clickstream`, has room for its records.

Not checked:

- The pages in a real browser. The tests use happy-dom.
- Linux and Windows, and Node 22.
