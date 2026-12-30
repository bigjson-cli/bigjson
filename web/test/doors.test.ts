// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import { RequestError } from '../src/client.ts';
import { Refusal } from '../src/demo/handler.ts';
import { QueryError } from '../src/demo/queries/lexer.ts';
import { QueryError as FilterError } from '../src/demo/query.ts';
import { around, h, say, sayAs } from '../src/dom.ts';
import { openDialog, openMenu, openPopover, toast } from '../src/layers.ts';
import type { Session } from '../src/session.ts';
import { data, joined, type Text, told } from '../src/text.ts';
import * as banners from '../src/texts/banners.ts';
import * as dropping from '../src/texts/dropping.ts';
import * as files from '../src/texts/files.ts';

it('a text of the catalogue goes through the doors', () => {
  const name = 'a.json';
  const line = h('p.note', { title: banners.reload }, banners.recordsAdded(1), data(name));
  expect(line.textContent).toBe('1 record was addeda.json');
  expect(line.title).toBe('Reload');
  say(line, told('The server says so'));
  sayAs(line, 'aria-label', banners.recordsAdded(1_204));
  expect(line.getAttribute('aria-label')).toBe('1,204 records were added');
});

it('an element stands inside of a whole sentence', () => {
  const show = (sentence: (value: string) => Text) =>
    h('p', {}, ...around(sentence, h('code', {}, data('/a.json')))).innerHTML;
  expect(show(dropping.found)).toBe('Found: <code>/a.json</code>');
  expect(show(files.isFolder)).toBe('<code>/a.json</code> is a folder');
  expect(show(files.notFound)).toBe(files.notFound('<code>/a.json</code>'));
});

it('other words do not compile', () => {
  const never = () => {
    // @ts-expect-error a literal
    h('p', {}, 'Hello');
    // @ts-expect-error a template
    h('p', {}, `${banners.reload}.`);
    // @ts-expect-error a tooltip
    h('p', { title: 'Hello' });
    // @ts-expect-error a label
    h('p', { 'aria-label': 'Hello' });
    // @ts-expect-error a text as a property
    h('p', { textContent: 'Hello' });
    // @ts-expect-error the same by another name
    h('p', { innerText: 'Hello' });
    // @ts-expect-error a label as a property
    h('p', { ariaLabel: 'Hello' });
    // @ts-expect-error a description
    h('p', { 'aria-description': 'Hello' });
    // @ts-expect-error what stands in a field
    h('input', { value: 'Hello' });
    // @ts-expect-error another name that a user reads or hears
    h('p', { ariaValueText: 'Hello' });
    // @ts-expect-error another name that a user reads or hears
    h('p', { ariaRoleDescription: 'Hello' });
    // @ts-expect-error another name that a user reads or hears
    h('p', { ariaPlaceholder: 'Hello' });
    // @ts-expect-error another name that a user reads or hears
    h('p', { 'aria-placeholder': 'Hello' });
    // @ts-expect-error another name that a user reads or hears
    h('p', { label: 'Hello' });
    // @ts-expect-error another name that a user reads or hears
    h('p', { text: 'Hello' });
    // @ts-expect-error another name that a user reads or hears
    h('p', { defaultValue: 'Hello' });
    // @ts-expect-error another name that a user reads or hears
    h('p', { nodeValue: 'Hello' });
    // @ts-expect-error another name that a user reads or hears
    h('p', { outerText: 'Hello' });
    // @ts-expect-error a text with something behind it
    toast(`${banners.reload}!`);
    // @ts-expect-error a title
    openDialog({ title: 'Hello', body: h('p'), actions: [] });
    // @ts-expect-error a button
    openDialog({ title: banners.reload, body: h('p'), actions: [{ label: 'OK' }] });
    // @ts-expect-error a line of a menu
    openMenu(h('p'), [{ label: 'Hello', run: () => {} }]);
    // @ts-expect-error the name of a popover
    openPopover(h('p'), h('p'), { label: 'Hello' });
    // @ts-expect-error why a request failed
    new RequestError('internal', 'Hello');
    // @ts-expect-error what the demo refuses
    new Refusal('internal', 'Hello');
    // @ts-expect-error what is wrong with a filter
    new FilterError('Hello', 0, 1);
    // @ts-expect-error what is wrong with a query
    new QueryError('Hello');
    // @ts-expect-error a sign between texts that is a word
    joined([banners.reload], ' and ');
    // @ts-expect-error what an element says
    say(h('p'), 'Hello');
    // @ts-expect-error what an attribute says
    sayAs(h('p'), 'title', 'Hello');
    // @ts-expect-error a notice
    (({}) as Session).tell('Hello');
    // @ts-expect-error a part of a line
    joined(['Hello'], '');
    // @ts-expect-error a number as a text
    banners.recordsAdded('3');
    // @ts-expect-error no value
    banners.recordsAdded();
  };
  expect(never).toBeTypeOf('function');
});
