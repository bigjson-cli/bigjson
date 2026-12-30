// Small helpers for elements, shared by the panels. `h`, `say` and `sayAs` are the doors to the
// user, as those of `layers.ts` are: they take a `Text` and nothing else, so a text that is not in
// the catalogue does not compile.
import type { Text } from './text.ts';

/** An element of the page, which `buildLayout` has made. */
export function $(id: string): HTMLElement {
  const element = document.getElementById(id);
  if (!element) throw new Error(`The page has no element #${id}.`);
  return element;
}

/** The attributes that a user can read or hear. */
type Seen =
  | 'title'
  | 'placeholder'
  | 'alt'
  | 'aria-label'
  | 'aria-description'
  | 'aria-valuetext'
  | 'aria-roledescription'
  | 'aria-placeholder'
  | 'label'
  | 'value'
  | 'ariaDescription';
/** What would put words into an element past its children, or HTML. */
type Never =
  | 'textContent'
  | 'innerText'
  | 'outerText'
  | 'innerHTML'
  | 'outerHTML'
  | 'nodeValue'
  | 'text'
  | 'defaultValue'
  | 'ariaLabel'
  | 'ariaPlaceholder'
  | 'ariaRoleDescription'
  | 'ariaValueText';
type Props = { [name in Seen]?: Text | null | undefined } & { [name in Never]?: never } & {
  [name: string]: unknown;
};
type Child = Node | Text | null | undefined;
type Tag = keyof HTMLElementTagNameMap;

/** Stands for a value until the element is there. No message has this sign. */
const PLACE = '\0';

/**
 * h('button.btn', { onclick }, 'Text', child) makes an element. A name that is a
 * property of the element is set as one, any other as an attribute. `null` and
 * `undefined` are left out. Texts become text nodes, never HTML.
 */
export function h<T extends Tag>(
  spec: T | `${T}.${string}`,
  props: Props = {},
  ...children: Child[]
): HTMLElementTagNameMap[T] {
  const [tag, ...classes] = spec.split('.');
  const element = document.createElement(tag as T);
  if (classes.length > 0) element.className = classes.join(' ');
  for (const [name, value] of Object.entries(props)) {
    if (value === undefined || value === null) continue;
    // The property `list` can only be read.
    if (name.startsWith('on') || (name in element && name !== 'list'))
      Object.assign(element, { [name]: value });
    else element.setAttribute(name, String(value));
  }
  element.append(...children.filter((child) => child !== null && child !== undefined));
  return element;
}

/** Puts a text in the place of what an element holds. */
export function say(element: Element, text: Text | ''): void {
  element.textContent = text;
}

/** The same for an attribute. */
export function sayAs(element: Element, name: Seen, text: Text): void {
  element.setAttribute(name, text);
}

/**
 * A whole sentence with an element in the place of a value, such as a path in `code`. `sentence`
 * is the message, so its words can stand on both sides of the value.
 */
export function around(sentence: (value: string) => Text, element: Node): Child[] {
  const [before = '', after = ''] = sentence(PLACE).split(PLACE) as Text[];
  return [before || null, element, after || null];
}

/** An icon of the sprite that `buildLayout` puts into the page. */
export function icon(name: string): SVGSVGElement {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', 'i');
  const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
  use.setAttribute('href', `#i-${name}`);
  svg.append(use);
  return svg;
}

export const isMac: boolean = /Mac|iP(hone|ad)/.test(navigator.platform);

/** "⌘S" on a Mac, "Ctrl S" elsewhere. */
export const keyLabel = (key: string, shift = false): string =>
  // not a text: the names of keys
  isMac ? `${shift ? '⇧' : ''}⌘${key}` : `Ctrl ${shift ? 'Shift ' : ''}${key}`;
