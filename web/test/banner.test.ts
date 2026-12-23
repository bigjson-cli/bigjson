// @vitest-environment happy-dom
// The banners, and the message where there are no records.
import { afterEach, expect, it, vi } from 'vitest';
import { START_COMMAND } from '../src/banner.ts';
import { SAMPLE_FILES, type SampleFile } from '../src/demo/data.ts';
import { $ } from '../src/dom.ts';
import { until } from './backend.ts';
import { button, closePages, openPage } from './panels-page.ts';

const [events] = SAMPLE_FILES as [SampleFile];

afterEach(closePages);

const banner = (of: 'disk' | 'connection') =>
  document.querySelector(`.banner.${of}:not([hidden])`) as HTMLElement | null;

it('the banner of a changed file', async () => {
  const { backend, session } = await openPage({ samples: [events] });
  const reload = vi.spyOn(session, 'reload').mockResolvedValue();
  const changed = (what: string, more: object = {}) =>
    backend.push({ ev: 'file.changed', file: 1, what, canSaveAs: true, ...more });
  expect(banner('disk')).toBeNull();
  changed('changed');
  expect(banner('disk')?.textContent).toBe('This file changed on disk.Reload');
  button('Reload', banner('disk') as HTMLElement).click();
  expect(reload).toHaveBeenCalledExactlyOnceWith(session.files[0]);
  changed('gone');
  expect(banner('disk')?.textContent).toBe('This file was deleted. bigjson still shows what it had open.');
  changed('grown', { added: 5 });
  expect(banner('disk')).toBeNull();
  expect(session.notice).toBe('5 records were added.');
  expect(document.querySelector('.toast')?.textContent).toBe('5 records were added.');
  changed('grown', { added: 1 });
  expect(session.notice).toBe('1 record was added.');
  changed('grown');
  expect(session.notice).toBe('Records were added.');
});

it('the server stopped', async () => {
  const { backend, session } = await openPage({ samples: [events] });
  expect(banner('connection')).toBeNull();
  backend.reply = () => 'hold';
  backend.lose();
  expect(banner('connection')?.textContent).toBe('Connecting again…');
  session.client.close();
  const text = banner('connection')?.textContent;
  expect(text).toBe(`bigjson stopped.Start it again: ${START_COMMAND} ${events.dir}${events.name}`);
});

it('the start command quotes what a shell would read', async () => {
  const nasty: SampleFile = { ...events, dir: '/data/', name: "it's $(x).jsonl" };
  const { session } = await openPage({ samples: [events, nasty] });
  session.activate(session.files[1] as never);
  session.client.close();
  expect(banner('connection')?.querySelector('code')?.textContent).toBe(
    `${START_COMMAND} '/data/it'\\''s $(x).jsonl' ${events.dir}${events.name}`,
  );
});

it('why there are no records', async () => {
  let nothing: 'empty' | 'failed' | null = null;
  const { session } = await openPage({ samples: [events] });
  Object.defineProperty(session.view, 'nothing', { get: () => nothing });
  const message = () => document.querySelector('.nothing:not([hidden])')?.textContent ?? null;
  nothing = 'empty';
  session.emit('frame');
  expect(message()).toBe('This file has no records.');
  nothing = null;
  session.emit('frame');
  expect(message()).toBeNull();
  session.zoomTo(['nowhere'], 'x');
  await until(() => Boolean(session.place?.failed || session.place?.path.length === 0));
  nothing = 'failed';
  const place = session.place;
  if (place) place.failed = { code: 'read_failed', message: 'The file cannot be read.' } as never;
  session.emit('frame');
  expect(message()).toBe('The file cannot be read.');
  if (place) place.failed = { code: 'bad_request', message: 'A fault.' } as never;
  session.emit('frame');
  expect(message()).toBeNull();
  expect($('viewport').textContent).not.toContain('A fault.');
});
