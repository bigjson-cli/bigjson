// The bar above the records: the breadcrumb, how deep records open, colours and
// wrap.
import { $ } from './dom.ts';
import { h } from './doors.ts';
import type { Session } from './session.ts';
import { data } from './text.ts';

export function mountViewbar(session: Session): void {
  const crumbs = $('crumbs');
  const depth = $('depth');
  const colours = $('toggle-colours');
  const wrap = $('toggle-wrap');
  const viewport = $('viewport');
  const depthOf = (button: HTMLElement) =>
    button.dataset.depth === 'all' ? Number.POSITIVE_INFINITY : Number(button.dataset.depth);
  const depthButtons = [...depth.querySelectorAll<HTMLButtonElement>('button')];

  function showPlace(): void {
    const steps = session.place?.crumbs ?? [];
    const hadFocus = crumbs.contains(document.activeElement);
    crumbs.replaceChildren(
      ...steps.flatMap(({ label, path }, index) => {
        const isHere = index === steps.length - 1;
        const button = h(
          'button',
          { type: 'button', onclick: () => isHere || session.zoomTo(path) },
          data(label),
        );
        if (isHere) button.setAttribute('aria-current', 'true');
        // not a text: the sign between two steps of a path
        return index === 0 ? [button] : [h('span', {}, data('›')), button];
      }),
    );
    if (hadFocus) crumbs.querySelector<HTMLElement>('[aria-current]')?.focus();
    showLook();
  }

  function showLook(): void {
    const { look, place } = session;
    viewport.classList.toggle('wrap', look.wrap);
    viewport.classList.toggle('plain', !look.colours);
    wrap.setAttribute('aria-pressed', String(look.wrap));
    colours.setAttribute('aria-pressed', String(look.colours));
    for (const button of depthButtons) {
      button.setAttribute('aria-pressed', String(depthOf(button) === place?.folds.depth));
    }
  }

  $('collapse-all').onclick = () => session.foldAll(false);
  $('expand-all').onclick = () => {
    if (session.place) session.foldAll(true, session.place.folds.depth);
  };
  for (const button of depthButtons) button.onclick = () => session.foldAll(true, depthOf(button));
  colours.onclick = () => session.toggleLook('colours');
  wrap.onclick = () => session.toggleLook('wrap');
  session.on('place files', showPlace);
  session.on('look', showLook);
}
