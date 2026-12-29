// Small helpers for elements, shared by the panels.

/** An element of the page, which `buildLayout` has made. */
export function $(id: string): HTMLElement {
  const element = document.getElementById(id);
  if (!element) throw new Error(`The page has no element #${id}.`);
  return element;
}

type Tag = keyof HTMLElementTagNameMap;

/**
 * h('button.btn', { onclick }, 'Text', child) makes an element. A name that is a
 * property of the element is set as one, any other as an attribute. `null` and
 * `undefined` are left out. Texts become text nodes, never HTML.
 */
export function h<T extends Tag>(
  spec: T | `${T}.${string}`,
  props: Record<string, unknown> = {},
  ...children: (Node | string | null | undefined)[]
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
