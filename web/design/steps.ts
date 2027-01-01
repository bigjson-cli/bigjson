// How the demo page gets to each screen of `design/screens/screens.json`.
import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';

const PARTS = new URL('../../design/parts/', import.meta.url);
const ERRORS = 'level == "error"';
const SLOW_ERRORS = 'level == "error" and latency_ms > 500';
/** The records are counted while the screen is taken … */
const COUNTING = '?filtering=60000,500';
/** The filter that the popup shows. */
const FILTER =
  'level == "error" and latency_ms > timeout_ms and (service == "api" or path startswith "/v1/orders")';
/** The filter and the fields that the export window shows. */
const EXPORTED = `$.filter(
  latency_ms > timeout_ms
  and (service == "api" or path startswith "/v1/orders")
).map(r => ({ts: r.ts, service: r.service, who: r.user.email}))`;
/** … or have been counted, in thirteen seconds: so long that an index is offered. */
const COUNTED = '?filtering=100000,1300';
const COUNTED_IN = 14_500;
const NOW = new Date('2026-12-08T09:00:00Z');
const SESSION = '?session=api errors';

const part = (name: string) => readFileSync(new URL(`${name}.html`, PARTS), 'utf8');

/** Until the browser has drawn twice: an observer hears of the first element that it gets with the next picture. */
async function drawn(): Promise<void> {
  for (let left = 2; left > 0; left -= 1) {
    await new Promise<void>((resolve) => {
      const observer = new ResizeObserver(() => {
        observer.disconnect();
        resolve();
      });
      observer.observe(document.body);
    });
    // Out of what the browser does for its observers: one that is made there is told of as an error.
    // The timers are those of the clock, which stands still.
    await new Promise<void>((resolve) => {
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = () => {
        port1.close();
        resolve();
      };
      port2.postMessage(null);
    });
  }
}

/** The demo page with a clock of its own: time passes only in `wait`, so each run sees the same page. */
class Demo {
  readonly page: Page;

  constructor(page: Page) {
    this.page = page;
  }

  async open(address: string): Promise<void> {
    await this.page.clock.install({ time: NOW });
    await this.page.addInitScript(() => localStorage.setItem('bigjson-theme', 'dark'));
    await this.page.clock.pauseAt(NOW);
    await this.page.goto(address);
    await this.wait(1500);
  }

  async wait(time: number): Promise<void> {
    for (let left = time; left > 0; left -= 500) {
      await this.page.clock.runFor(Math.min(left, 500));
      // The worker of the marks and the observers of the browser do not hear the clock.
      await this.page.waitForTimeout(20);
      await this.page.evaluate(drawn);
    }
  }

  async click(selector: string, time = 500): Promise<void> {
    await this.page.click(selector);
    await this.wait(time);
  }

  async type(text: string, time = 300): Promise<void> {
    await this.page.keyboard.type(text);
    await this.wait(time);
  }

  async press(key: string, time = 300): Promise<void> {
    await this.page.keyboard.press(key);
    await this.wait(time);
  }

  /** Makes a line the current one, and picks a value. With Alt a click expands nothing. */
  async pick(selector: string): Promise<void> {
    await this.page.click(selector, { modifiers: ['Alt'] });
    await this.wait(300);
  }

  /** The pointer rests where nothing is under it that answers. */
  async leave(x = 640, y = 790): Promise<void> {
    await this.page.mouse.move(x, y);
    await this.wait(400);
  }

  /** The filter as code, in its popup. */
  async code(): Promise<void> {
    await this.click('#filter-button');
    await this.click('#popup-code');
  }

  async filter(text: string, time: number): Promise<void> {
    await this.code();
    await this.page.fill('.code-area', text);
    await this.wait(500);
    await this.press('Control+Enter', time);
  }

  async search(text: string, time: number): Promise<void> {
    await this.page.fill('#search', text);
    await this.wait(time);
  }

  /** What is chosen in the menu with the three dots. */
  async more(name: string, time = 500): Promise<void> {
    await this.click('#view-menu');
    await this.item(name, time);
  }

  async item(name: string, time = 500): Promise<void> {
    await this.click(`.menu .item:has-text("${name}")`, time);
  }

  /** The menu of the line `n` of the data, and what is chosen in it. */
  async line(n: number, name?: string): Promise<void> {
    await this.page.hover(`#viewport .row:nth-child(${n}) .code`);
    await this.wait(400);
    await this.click('.row-actions button:last-child', 400);
    if (name) await this.item(name);
  }

  /** The pointer on a vertical line of the row `n`: the line of the record is `0`. */
  async pointAtLine(n: number, level: number): Promise<void> {
    const guide = this.page.locator(`#viewport .row:nth-child(${n}) .guide`).nth(level);
    const box = await guide.boundingBox();
    if (!box) throw new Error('The row has no such line');
    await this.page.mouse.move(box.x, box.y + box.height / 2);
    await this.wait(400);
  }

  async unfold(): Promise<void> {
    await this.click('#viewport .row:nth-child(2) .fold');
  }

  async editValue(): Promise<void> {
    await this.unfold();
    await this.page.dblclick('#viewport .row:nth-child(4) .code .s');
    await this.wait(500);
  }

  async makeChanges(): Promise<void> {
    await this.pick('#viewport .row:nth-child(2) .code .s >> nth=1');
    await this.press('Enter', 400);
    await this.type('"warn"');
    await this.press('Enter', 700);
    await this.line(5, 'Delete record');
    await this.line(7, 'Duplicate record');
    await this.leave();
  }

  /** Changes, after the messages about them have gone. */
  async change(): Promise<void> {
    await this.makeChanges();
    await this.wait(9000);
  }

  async session(name: string): Promise<void> {
    await this.click('#session-button');
    await this.item(name, 900);
  }

  async openDocument(): Promise<void> {
    await this.click('#files li:has-text("orders.json") .open', 1500);
  }

  /** A part that is designed and not built yet takes the place of the elements at `selector`. */
  async put(name: string, selector: string, how: 'instead' | 'inside' | 'after'): Promise<void> {
    await this.page.evaluate(
      ([html, at, place]) => {
        const target = document.querySelector(at) as HTMLElement;
        if (place === 'instead') target.outerHTML = html;
        else if (place === 'inside') target.innerHTML = html;
        else target.insertAdjacentHTML('beforeend', html);
      },
      [part(name), selector, how] as const,
    );
  }

  async schema(drawer?: string): Promise<void> {
    if (drawer) {
      await this.pick('#viewport .row:nth-child(1) .code');
      await this.press('i', 700);
      await this.put(drawer, '#drawer', 'instead');
    }
    await this.leave();
    await this.put('SchemaBar', '#search-bar', 'instead');
    await this.page.evaluate(() => {
      for (const element of document.querySelectorAll('#lines, .row-actions')) element.remove();
    });
    await this.wait(700);
    await this.put('SchemaRows', '#viewport .rows:not(.measure)', 'inside');
  }

  /** The working preview of the simple view, with nothing on. */
  async simpleView(): Promise<void> {
    await this.page.goto(new URL('SimpleView.html', PARTS).href);
    await this.page.evaluate(() => {
      document.documentElement.dataset.theme = 'dark';
    });
    await this.wait(500);
  }

  async simpleFilter(filter: string): Promise<void> {
    await this.simpleView();
    await this.click('#open');
    await this.click('#t-code');
    await this.page.fill('#area', filter);
    await this.click('#apply');
  }

  async filterPopup(view: 'code' | 'tree', tab = 'Suggested'): Promise<void> {
    await this.filter(FILTER, 1500);
    await this.click('#filter-button');
    await this.click(`.filter-popup [role=tab]:has-text("${tab}")`);
    await this.click(`#popup-${view}`);
    await this.leave();
  }

  async exportFilter(view: 'code' | 'tree'): Promise<void> {
    await this.simpleFilter(ERRORS);
    await this.click('#dots');
    await this.click('[data-m=export]');
    await this.click('#t-code');
    await this.page.fill('#area', EXPORTED);
    await this.click('#tidy');
    await this.click(`#t-${view}`);
    await this.leave();
  }
}

type Steps = [address: string, steps: (demo: Demo) => Promise<void>];

const STEPS: Record<string, Steps> = {
  Main: ['', (demo) => demo.pick('#viewport .row:nth-child(3) .code')],
  Unfolded: [
    '',
    async (demo) => {
      await demo.unfold();
      await demo.click('#viewport .row:nth-child(6) .code');
    },
  ],
  CollapseLine: [
    '',
    async (demo) => {
      await demo.unfold();
      await demo.pointAtLine(13, 1);
    },
  ],
  Wrap: [
    COUNTING,
    async (demo) => {
      await demo.filter('path icontains "orders"', 1500);
      await demo.more('Wrap long lines');
      await demo.press('Escape');
      await demo.leave();
    },
  ],
  RowMenu: [
    '',
    async (demo) => {
      await demo.unfold();
      await demo.line(5);
    },
  ],
  FieldCard: [
    '',
    async (demo) => {
      await demo.page.hover('#fields li:nth-child(7)');
      await demo.wait(1300);
    },
  ],
  GoTo: [
    '',
    async (demo) => {
      await demo.pick('#viewport .row:nth-child(4) .code');
      await demo.press('g');
      await demo.type('420000');
    },
  ],
  Document: ['', (demo) => demo.openDocument()],
  InsideList: [
    '',
    async (demo) => {
      await demo.openDocument();
      await demo.click('#viewport [data-act=zoom]', 900);
    },
  ],
  Indexing: ['?indexing=20,700&filtering=20000,300', (demo) => demo.filter(ERRORS, 1500)],

  Completion: [
    '',
    async (demo) => {
      await demo.code();
      await demo.type('level == "error" and user.', 800);
    },
  ],
  Filtered: [
    COUNTED,
    async (demo) => {
      await demo.filter(SLOW_ERRORS, COUNTED_IN);
      await demo.click('#view-menu');
      await demo.click('.levels button:nth-child(2)', 700);
      await demo.press('Escape');
      await demo.leave(700, 600);
    },
  ],
  QueryError: [
    COUNTING,
    async (demo) => {
      await demo.code();
      await demo.type('level == "error" and latency_ms >', 1500);
      await demo.press('Control+Enter', 1000);
    },
  ],
  History: [
    COUNTING,
    async (demo) => {
      await demo.filter('status >= 500', 1500);
      await demo.filter('service == "checkout"', 1500);
      await demo.filter(ERRORS, 1500);
      await demo.click('#filter-button');
      await demo.click('.filter-popup [role=tab]:has-text("Recent")');
      await demo.leave();
    },
  ],
  // A small file: the large one takes the machine half a minute before it is certain.
  NoMatch: [
    COUNTED,
    async (demo) => {
      await demo.click('#files .file:has-text("users.jsonl") .open');
      await demo.filter('plan == "nothing"', 2_000);
    },
  ],

  // The files are small, or are still counted: a large one takes the machine half a minute.
  SimpleFiles: [
    COUNTING,
    async (demo) => {
      await demo.click('#files .file:has-text("users.jsonl") .open');
      await demo.click('#files .file:has-text("clickstream") .tickbox');
      await demo.filter('id <= 5 or user_id < 500', 2_000);
      await demo.page.hover('#viewport .row:nth-child(8) .code');
      await demo.wait(400);
    },
  ],
  ObjectFiles: [
    '',
    async (demo) => {
      await demo.openDocument();
      await demo.click('#files .file:has-text("users.jsonl") .tickbox', 800);
      await demo.page.hover('#viewport .row:nth-child(2) .code');
      await demo.wait(400);
    },
  ],
  SimpleNone: [
    COUNTING,
    async (demo) => {
      await demo.click('#files .file:has-text("users.jsonl") .open');
      await demo.filter(ERRORS, 2_000);
      await demo.leave();
    },
  ],

  EditValue: ['', (demo) => demo.editValue()],
  EditWrong: [
    '',
    async (demo) => {
      await demo.editValue();
      await demo.type('"warn');
      await demo.press('Enter', 400);
    },
  ],
  EditRecord: ['', (demo) => demo.line(3, 'Edit record as JSON')],
  InsertRecord: [
    '',
    async (demo) => {
      await demo.line(3, 'Insert record below');
      await demo.leave();
      await demo.press('Control+a');
      await demo.type(
        '{\n"ts": "2026-12-01T00:00:07.000Z",\n"level": "warn",\n"service": "api",\n"msg": "added by hand"\n}',
        500,
      );
    },
  ],
  Pending: ['', (demo) => demo.makeChanges()],
  Changes: [
    '',
    async (demo) => {
      await demo.change();
      await demo.click('#pending-review', 700);
      await demo.leave();
    },
  ],
  ChangesFiles: [
    COUNTING,
    async (demo) => {
      // The one that goes out of view.
      await demo.line(2, 'Delete record');
      await demo.click('#files .file:has-text("users.jsonl") .open', 900);
      await demo.click('#files .file:has-text("clickstream") .tickbox', 900);
      await demo.filter('id <= 5 or user_id < 500', 2_000);
      await demo.pick('#viewport .row:nth-child(2) .code .s >> nth=1');
      await demo.press('Enter', 400);
      await demo.type('"renamed"');
      await demo.press('Enter', 700);
      await demo.line(8, 'Delete record');
      await demo.line(3, 'Delete record');
      await demo.leave();
      await demo.wait(9000);
      await demo.click('#pending-review', 700);
      await demo.leave();
    },
  ],
  Discard: [
    '',
    async (demo) => {
      await demo.change();
      await demo.click('#pending-discard');
    },
  ],
  BulkMenu: [
    COUNTING,
    async (demo) => {
      await demo.filter(ERRORS, 1500);
      await demo.more('Bulk edit');
    },
  ],
  BulkEdit: [
    COUNTED,
    async (demo) => {
      await demo.filter(ERRORS, COUNTED_IN);
      await demo.more('Bulk edit');
      await demo.item('Set a field');
      const fields = demo.page.locator('dialog input');
      await fields.nth(0).fill('level');
      await fields.nth(1).fill('"critical"');
      await demo.wait(1500);
    },
  ],
  RenameKey: [
    '',
    async (demo) => {
      await demo.unfold();
      await demo.line(5, 'Rename key');
      await demo.press('End');
      await demo.type('_name');
      await demo.leave(700);
    },
  ],

  SaveAs: [
    '',
    async (demo) => {
      await demo.change();
      await demo.page.evaluate(async () => {
        const [{ mountSaveAs }, files] = await Promise.all(
          ['saveas.ts', 'texts/files.ts'].map((file) => import(/* @vite-ignore */ `/src/${file}`)),
        );
        const name = 'events-2026-12.jsonl';
        const path = `/var/log/shop/${name}`;
        const quiet = { on: () => () => {} };
        mountSaveAs({ ...quiet, client: quiet }).open({ info: { path, name } }, files.noSpace(path));
      });
      await demo.wait(500);
    },
  ],
  Saving: [
    '?saving=20,900',
    async (demo) => {
      await demo.change();
      await demo.press('Control+s', 5200);
    },
  ],
  Export: [
    COUNTED,
    async (demo) => {
      await demo.filter(ERRORS, COUNTED_IN);
      await demo.more('Export', 1500);
    },
  ],
  ChangedOnDisk: [
    '',
    async (demo) => {
      await demo.change();
      await demo.page.evaluate(async () => {
        const [{ h }, banners, pending] = await Promise.all(
          ['dom.ts', 'texts/banners.ts', 'texts/pending.ts'].map(
            (file) => import(/* @vite-ignore */ `/src/${file}`),
          ),
        );
        const banner = document.querySelector('.banner.disk') as HTMLElement;
        const button = (label: string) => h('button.btn', { type: 'button' }, label);
        banner.replaceChildren(
          h('span', {}, pending.cannotBeApplied),
          button(pending.exportChanges),
          button(banners.reload),
        );
        banner.hidden = false;
      });
      await demo.wait(300);
    },
  ],

  Shortcuts: ['', (demo) => demo.click('#show-help')],
  Stopped: [
    '',
    async (demo) => {
      await demo.page.evaluate(async () => {
        const [{ h }, { data }, { START_COMMAND }, banners, terminal] = await Promise.all(
          ['dom.ts', 'text.ts', 'banner.ts', 'texts/banners.ts', 'texts/terminal.ts'].map(
            (file) => import(/* @vite-ignore */ `/src/${file}`),
          ),
        );
        const banner = document.querySelector('.banner.connection') as HTMLElement;
        const command = h('code', {}, data(`${START_COMMAND} events-2026-12.jsonl`));
        banner.replaceChildren(
          h('strong', {}, terminal.serverStopped),
          h('span', {}, banners.startAgain, command),
        );
        banner.hidden = false;
      });
      await demo.wait(300);
    },
  ],
  Narrow: [COUNTING, (demo) => demo.filter(ERRORS, 1500)],
  Phone: [COUNTING, (demo) => demo.filter(ERRORS, 1500)],
  PhoneFiles: ['', (demo) => demo.click('#toggle-side')],
  PhoneOpenFiles: ['', (demo) => demo.click('#open-files', 1000)],

  Empty: [
    '',
    async (demo) => {
      while (await demo.page.locator('#files li .close').count()) {
        await demo.page.hover('#files li:nth-child(1)');
        await demo.click('#files li:nth-child(1) .close');
      }
    },
  ],
  OpenFiles: [
    '',
    async (demo) => {
      await demo.click('#open-files', 1000);
      await demo.click('dialog .browser-row:has-text("events-2026-11")');
      await demo.click('dialog .browser-row:has-text("events-2026-10")');
    },
  ],
  CloseFile: [
    '',
    async (demo) => {
      await demo.change();
      await demo.page.hover('#files li:nth-child(1)');
      await demo.click('#files li:nth-child(1) .close');
    },
  ],
  Drop: [
    '',
    async (demo) => {
      await demo.page.evaluate(() => {
        const dataTransfer = new DataTransfer();
        dataTransfer.items.add(new File(['{}'], 'a.json'));
        for (const type of ['dragenter', 'dragover']) {
          document.body.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer }));
        }
      });
      await demo.wait(500);
    },
  ],
  FileMenu: [
    '',
    async (demo) => {
      await demo.page.hover('#files li:nth-child(2)');
      await demo.click('#files li:nth-child(2) .more');
    },
  ],
  SessionMenu: [SESSION, (demo) => demo.click('#session-button')],
  NewSession: [
    '',
    async (demo) => {
      await demo.session('New session');
      await demo.type('api errors december');
    },
  ],
  Missing: [
    '?session=old audit',
    async (demo) => {
      await demo.click('#files li .icon-btn');
    },
  ],
  Sessions: [SESSION, (demo) => demo.session('All sessions')],
  Storage: [SESSION, (demo) => demo.session('Storage')],
  Indexes: [
    SESSION,
    async (demo) => {
      await demo.page.hover('#files li:nth-child(1)');
      await demo.click('#files li:nth-child(1) .more');
      await demo.item('Indexes', 900);
      for (const field of ['level', 'service', 'ts']) {
        await demo.page.fill('#drawer input.mono', field);
        await demo.press('Enter', 1100);
      }
      await demo.leave();
    },
  ],

  SimpleView: ['', (demo) => demo.leave()],
  SimpleSearch: [
    COUNTING,
    async (demo) => {
      await demo.search('timed out', 800);
      await demo.filter('service == "api"', 1500);
      await demo.leave();
    },
  ],
  FieldSearch: [
    COUNTING,
    async (demo) => {
      await demo.pick('#viewport .row:nth-child(2) [data-path=\'["service"]\']');
      await demo.click('.row-actions button:first-child');
      await demo.type('BILL', 1100);
    },
  ],
  SimpleSchema: [
    '',
    async (demo) => {
      await demo.simpleView();
      // It comes with Release 3, and the preview does not show it before.
      await demo.page.evaluate(() => document.querySelector('#schema')?.removeAttribute('hidden'));
      await demo.click('#schema');
      await demo.click('[data-do=rules]');
      await demo.leave();
    },
  ],
  SimpleMenu: [
    COUNTED,
    async (demo) => {
      await demo.search('deadlock', COUNTED_IN);
      await demo.more('Bulk edit');
      await demo.leave();
    },
  ],
  FilterTree: [COUNTING, (demo) => demo.filterPopup('tree')],
  FilterCode: [COUNTING, (demo) => demo.filterPopup('code')],
  FilterHelp: [
    COUNTING,
    async (demo) => {
      await demo.filterPopup('tree', 'Syntax');
      await demo.page.hover('.help .items button:nth-of-type(8)');
      await demo.wait(700);
    },
  ],
  ExportFilterTree: ['', (demo) => demo.exportFilter('tree')],
  ExportFilterCode: ['', (demo) => demo.exportFilter('code')],
  GenerateMenu: [
    '',
    async (demo) => {
      await demo.page.hover('#files li:nth-child(2)');
      await demo.click('#files li:nth-child(2) .more');
      const indexes = demo.page.locator('.menu .item', { hasText: 'Indexes' });
      await indexes.evaluate((item) => {
        const added = item.cloneNode(true) as HTMLElement;
        (added.querySelector('.text') as HTMLElement).textContent = 'Generate records…';
        item.after(added);
      });
      await demo.page.hover('.menu .item:has-text("Generate records")');
    },
  ],
  Generate: [
    '',
    async (demo) => {
      await demo.leave();
      await demo.put('Generate', 'body', 'after');
    },
  ],
  GenerateSome: [
    '',
    async (demo) => {
      await demo.leave();
      await demo.put('GenerateSome', 'body', 'after');
    },
  ],
  SchemaRows: ['', (demo) => demo.schema()],
  SchemaEdit: ['', (demo) => demo.schema('SchemaEdit')],
  SchemaReasons: ['', (demo) => demo.schema('SchemaReasons')],
};

/** Takes the page to the screen `name`. */
export async function show(page: Page, name: string): Promise<void> {
  const known = STEPS[name];
  if (!known) throw new Error(`design/steps.ts does not say how to get to the screen ${name}`);
  const demo = new Demo(page);
  await demo.open(`/demo.html${known[0]}`);
  await known[1](demo);
}
