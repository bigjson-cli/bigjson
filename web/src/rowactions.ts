// The one floating group of actions. It follows the line under the pointer, else
// the current line. The data view handles everything else in a row.
import { $, h, icon } from './dom.ts';
import type { LineKind, LineRef } from './files.ts';
import { keyOf } from './folds.ts';
import { type MenuItem, openMenu } from './layers.ts';
import { pathText } from './paths.ts';
import type { ValuePath } from './protocol/index.ts';
import type { Session } from './session.ts';
import type { Windows } from './windows.ts';

/** So long without scrolling before the actions come back. */
const SETTLE = 140;

/** Lines that stand for no value. */
const NO_VALUE: ReadonlySet<LineKind> = new Set(['waiting', 'more', 'gone', 'syntax-error']);
/** Lines that only an array or object with something in it has. */
const FILLED: ReadonlySet<LineKind> = new Set(['open', 'close', 'folded', 'lazy']);

const TOKEN = /\s*("(?:[^"\\]|\\.)*"?|[{}[\]:,]|[^\s{}[\]:,"]+)/y;

/**
 * Whether the value at a path in the text of a record is an array or object that
 * is not empty. The text may be cut: what is not in it gives `false`.
 */
export function isFilled(text: string, path: ValuePath): boolean {
  let at = 0;
  const next = (): string => {
    TOKEN.lastIndex = at;
    const token = TOKEN.exec(text)?.[1] ?? '';
    at = token === '' ? text.length : TOKEN.lastIndex;
    return token;
  };
  /** Reads over the rest of the value that begins with `token`. */
  const skip = (token: string): void => {
    let depth = token === '{' || token === '[' ? 1 : 0;
    while (depth > 0) {
      const inner = next();
      if (inner === '') return;
      if (inner === '{' || inner === '[') depth += 1;
      if (inner === '}' || inner === ']') depth -= 1;
    }
  };

  let token = next();
  for (const step of path) {
    const isObject = token === '{';
    if (!isObject && token !== '[') return false;
    token = next();
    for (let position = 0; ; position++) {
      if (token === '' || token === '}' || token === ']') return false;
      let name: unknown = position;
      if (isObject) {
        try {
          name = JSON.parse(token);
        } catch {
          return false;
        }
        next(); // the colon
        token = next();
      }
      if (name === step) break;
      skip(token);
      if (next() !== ',') return false;
      token = next();
    }
  }
  if (token !== '{' && token !== '[') return false;
  const first = next();
  return first !== '' && first !== '}' && first !== ']';
}

export function mountRowActions(session: Session): void {
  const viewport = $('viewport');
  let target: LineRef | null = null;
  /** A value picked inside a record that is shown on one line. */
  let picked: { line: LineRef; path: ValuePath; element: Element } | null = null;
  let settling: ReturnType<typeof setTimeout> | undefined;

  const copy = h(
    'button.icon-btn',
    { type: 'button', 'aria-label': 'Copy value', title: 'Copy value' },
    icon('copy'),
  );
  const more = h(
    'button.icon-btn',
    { type: 'button', 'aria-label': 'More', title: 'More', 'aria-haspopup': 'menu' },
    icon('more'),
  );
  const group = h(
    'div.row-actions',
    { role: 'group', 'aria-label': 'Actions for this line', hidden: true },
    copy,
    more,
  );

  // `Space` and `Enter` press the button. For the records below they would be a page down.
  group.addEventListener('keydown', (event) => {
    if (event.key === ' ' || event.key === 'Enter') event.stopPropagation();
  });

  const windows = (): Windows | null => session.place?.windows ?? null;

  /** The value the actions are about: the picked one, else that of the line. */
  const pathOf = (line: LineRef): ValuePath =>
    line.kind === 'compact' && picked?.line.id === line.id ? picked.path : line.path;

  function place(): void {
    const element = target && !settling && !session.view.waiting ? session.view.elementOf(target) : null;
    group.hidden = !element;
    if (!element) return;
    // Put in when first needed, and again when the data view has replaced the content.
    if (!group.isConnected) viewport.append(group);
    const top = element.getBoundingClientRect().top - viewport.getBoundingClientRect().top;
    group.style.top = `${Math.max(0, top) - 2}px`;
  }

  function setTarget(line: LineRef | null): void {
    target = line && !NO_VALUE.has(line.kind) ? line : null;
    place();
  }

  const current = () => session.place?.current ?? null;

  copy.onclick = () => {
    if (!target) return;
    if (target.kind === 'lazy') session.tell('Zoom in to copy from this list');
    // Inside the click: the write to the clipboard has to start here.
    else session.copyValue(target.id, pathOf(target), 'value');
  };

  /** Whether "Zoom in" leads somewhere from this value. */
  function canZoom(line: LineRef, path: ValuePath): boolean {
    if (FILLED.has(line.kind)) return true;
    if (line.kind === 'raw' || line.kind === 'value') return false;
    if (line.kind === 'stub') {
      const opened = windows()?.opened(line.id);
      return (
        opened?.state === 'outline' &&
        opened.outline.parts.some(
          (part) => typeof part !== 'string' && part.kind !== 'string' && keyOf(part.path) === keyOf(path),
        )
      );
    }
    // A closed record is not empty, or it would not fold.
    if (path.length === 0) return true;
    return isFilled(windows()?.record(line.id)?.text ?? '', path);
  }

  more.onclick = () => {
    const line = target;
    const view = windows()?.view;
    if (!line || !view) return;
    const path = pathOf(line);
    // A member of an object is itself a field; a record of a list has no path.
    const key = view.kind === 'object' ? windows()?.record(line.id)?.key : undefined;
    const steps = key === undefined ? path : [key, ...path];
    const text = steps.length > 0 ? pathText(steps) : '';
    const items: (MenuItem | '-')[] = [
      { label: 'Copy path', hint: text, disabled: text === '', run: () => session.copyText(text) },
      {
        label: 'Copy record as JSON',
        disabled: line.kind === 'lazy' && line.path.length === 0,
        run: () => session.copyValue(line.id, [], 'json'),
      },
    ];
    if (canZoom(line, path)) {
      const zoomed: LineRef = {
        id: line.id,
        key: path === line.path ? line.key : keyOf(path),
        path,
        kind: line.kind,
      };
      items.push('-', { label: 'Zoom in', run: () => session.zoomIn(zoomed) });
    }
    openMenu(more, items, { align: 'right', label: 'More' });
  };

  function pick(line: LineRef, element: Element | null): void {
    picked?.element.classList.remove('picked');
    const json = element?.getAttribute('data-path');
    picked = json && element ? { line, path: JSON.parse(json) as ValuePath, element } : null;
    element?.classList.add('picked');
  }

  viewport.addEventListener('pointermove', (event) => {
    const element = event.target as Element;
    if (element.closest('.row-actions') || (event as PointerEvent).buttons) return;
    const line = session.view.lineAt(element);
    if (line && (line.id !== target?.id || line.key !== target.key)) setTarget(line);
  });
  viewport.addEventListener('pointerleave', () => {
    if (!group.contains(document.activeElement)) setTarget(current());
  });
  viewport.addEventListener(
    'wheel',
    () => {
      clearTimeout(settling);
      settling = setTimeout(() => {
        settling = undefined;
        setTarget(current());
      }, SETTLE);
      place();
    },
    { passive: true },
  );
  viewport.addEventListener('click', (event) => {
    const element = event.target as Element;
    // The data view handles the parts that act.
    if (element.closest('.row-actions, [data-act]')) return;
    const line = session.view.lineAt(element);
    if (!line) return;
    pick(line, line.kind === 'compact' ? element.closest('[data-path]') : null);
    setTarget(line);
  });

  session.on('current', () => setTarget(current()));
  session.on('frame', place); // rows move and are drawn after the target is set
  session.on('place', () => {
    picked = null;
    setTarget(null);
  });
}
