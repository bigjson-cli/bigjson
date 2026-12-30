// @vitest-environment happy-dom
// The breadcrumb, the depth buttons and the toggles.
import { afterEach, expect, it, vi } from 'vitest';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import * as layout from '../src/texts/layout.ts';
import { until } from './backend.ts';
import { button, closePages, openPage } from './panels-page.ts';

const [events, orders] = SAMPLE_FILES as [SampleFile, SampleFile];

afterEach(closePages);

const pressed = () => [...$('depth').querySelectorAll('[aria-pressed="true"]')].map((b) => b.textContent);

it('depth buttons', async () => {
  const { session } = await openPage({ samples: [events] });
  expect(pressed()).toEqual(['2']);
  const foldAll = vi.spyOn(session, 'foldAll');
  button('3', $('depth')).click();
  expect(pressed()).toEqual(['3']);
  $('expand-all').click();
  $('collapse-all').click();
  expect(foldAll.mock.calls).toEqual([[true, 3], [true, 3], [false]]);
  button(layout.allLevels, $('depth')).click();
  expect(pressed()).toEqual([layout.allLevels]);
  expect(foldAll).toHaveBeenLastCalledWith(true, Number.POSITIVE_INFINITY);
});

it('colours and wrap', async () => {
  const { session } = await openPage({ samples: [events] });
  $('toggle-wrap').click();
  $('toggle-colours').click();
  expect(session.look).toEqual({ wrap: true, colours: false });
  expect($('toggle-wrap').getAttribute('aria-pressed')).toBe('true');
  expect($('toggle-colours').getAttribute('aria-pressed')).toBe('false');
  expect([...$('viewport').classList]).toEqual(expect.arrayContaining(['wrap', 'plain']));
});

it('the breadcrumb has every level', async () => {
  const { session } = await openPage({ samples: [orders] });
  const zoom = async (fraction: number, steps: (string | number)[]) => {
    let id = '';
    session.place?.windows?.seek({ fraction }, 1, (record) => {
      id = record?.id ?? '';
    });
    await until(() => id !== '', 'a record');
    const kind = steps.length > 0 ? 'folded' : 'compact';
    session.zoomIn({ id, key: JSON.stringify(steps), path: steps, kind });
    await until(() => Boolean(session.place?.windows), 'the view');
    return id;
  };
  const id = await zoom(1, []);
  await zoom(0, ['lines']);
  const crumbs = () => [...$('crumbs').querySelectorAll('button')];
  expect(crumbs().map((c) => c.textContent)).toEqual(['orders.json', 'orders', 'Record 1', 'lines']);
  expect(crumbs().map((c) => c.getAttribute('aria-current'))).toEqual([null, null, null, 'true']);
  const zoomTo = vi.spyOn(session, 'zoomTo');
  crumbs()[3]?.click();
  expect(zoomTo).not.toHaveBeenCalled();
  crumbs()[1]?.click();
  expect(zoomTo).toHaveBeenCalledExactlyOnceWith([id]);
});

it('the focus stays in the breadcrumb after a step', async () => {
  const { session } = await openPage({ samples: [orders] });
  let id = '';
  session.place?.windows?.seek({ fraction: 1 }, 1, (record) => {
    id = record?.id ?? '';
  });
  await until(() => id !== '', 'a record');
  session.zoomTo([id], 'orders');
  await until(() => Boolean(session.place?.windows), 'the view');
  const first = $('crumbs').querySelector('button') as HTMLButtonElement;
  first.focus();
  first.click();
  const here = () => $('crumbs').querySelector('[aria-current]');
  expect(here()?.textContent).toBe('orders.json');
  expect(document.activeElement).toBe(here());
});
