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
