// A stub: it shows the one-line texts of the first window, so that the page can
// be looked at. Package 1f-2 replaces this file.
import { h } from './dom.ts';
import type { Place } from './files.ts';
import type { ViewRecord } from './protocol/index.ts';
// biome-ignore lint/suspicious/noShadowRestrictedNames: the plan of phase 1 fixes this name.
import type { DataView, GoTarget, Session } from './session.ts';
import type { Windows } from './windows.ts';

const ROWS = 50;

/** The host is the element `#viewport`. */
export function mountDataView(host: HTMLElement, _session: Session): DataView {
  let windows: Windows | null = null;

  function show(record: ViewRecord | null): void {
    const rows: HTMLElement[] = [];
    for (let next = record; next && rows.length < ROWS; ) {
      const row = h('div', {}, next.text);
      row.style.whiteSpace = 'pre';
      rows.push(row);
      const after = windows?.next(next.id, 1);
      next = typeof after === 'object' ? after : null;
    }
    host.replaceChildren(...rows);
  }

  return {
    show(place: Place) {
      windows = place.windows;
      host.replaceChildren();
      windows?.seek({ fraction: place.fraction }, 1, show);
    },
    update: (change) => change(),
    goTo(target: GoTarget) {
      if (typeof target === 'object') windows?.seek(target, 1, show);
      else windows?.seek({ fraction: target === 'first' ? 0 : 1 }, 1, show);
    },
    focus: () => host.focus(),
    top: null,
    waiting: false,
    nothing: null,
    lineAt: () => null,
    elementOf: () => null,
  };
}
