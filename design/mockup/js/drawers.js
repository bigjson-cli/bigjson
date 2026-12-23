// The one drawer at the right. Panels fill it; this opens, closes and labels it.
import { $, h, icon } from './dom.js';

export function setupDrawers() {
  const el = $('drawer');
  const builders = new Map();
  let name = null;
  let before = null; // what had the focus when the drawer opened

  const drawers = {
    isOpen: (which) => name === which,
    onOpen: (which, build) => builders.set(which, build),
    open(which) {
      if (name === null) before = document.activeElement;
      name = which;
      el.hidden = false;
      builders.get(which)();
      el.querySelector('button, textarea')?.focus();
    },
    close() {
      if (name === null) return;
      name = null;
      el.hidden = true;
      if (before?.isConnected) before.focus();
    },
    toggle: (which) => (name === which ? drawers.close() : drawers.open(which)),
    /** @param parts  { tabs, footer } optional elements; `tabs` takes the title's place */
    fill(title, content, { tabs = null, footer = null } = {}) {
      el.setAttribute('aria-label', title);
      el.replaceChildren(
        h('header', {}, tabs ?? h('h2', {}, title), h('span.grow'),
          h('button.icon-btn', { 'aria-label': 'Close', title: 'Close', onclick: drawers.close }, icon('close'))),
        h('div.drawer-body', {}, content),
        ...(footer ? [footer] : []),
      );
    },
  };
  el.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape') return;
    event.stopPropagation();
    drawers.close();
  });
  return drawers;
}
