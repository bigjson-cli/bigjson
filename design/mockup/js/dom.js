// Small DOM helpers shared by the panels.

export const $ = (id) => document.getElementById(id);

/** h('button.btn', { onclick }, 'Text', child) -> element. */
export function h(spec, props = {}, ...children) {
  const [tag, ...classes] = spec.split('.');
  const el = document.createElement(tag || 'div');
  if (classes.length) el.className = classes.join(' ');
  for (const [name, value] of Object.entries(props)) {
    if (value === undefined || value === null) continue;
    if (name.startsWith('on') || (name in el && name !== 'list')) el[name] = value; // `list` is read-only
    else el.setAttribute(name, value);
  }
  el.append(...children.filter((child) => child !== null && child !== undefined));
  return el;
}

export function icon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', 'i');
  const use = svg.appendChild(document.createElementNS('http://www.w3.org/2000/svg', 'use'));
  use.setAttribute('href', `#i-${name}`);
  return svg;
}

export const isMac = /Mac|iP(hone|ad)/.test(navigator.platform);

/** "⌘S" on a Mac, "Ctrl S" elsewhere. */
export const keyLabel = (key, shift = false) => (isMac ? `${shift ? '⇧' : ''}⌘${key}` : `Ctrl ${shift ? 'Shift ' : ''}${key}`);
