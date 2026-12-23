// The status bar, the match density on the scrollbar, and "Go to".
import { $, h } from './dom.js';
import { formatCount, formatMatches, formatPercent, formatSeconds, plural } from './format.js';
import { openPopover, togglePopover } from './layers.js';

export function setupStatusBar(session) {
  const { scroller } = session;

  function showFile() {
    const { active, place } = session;
    if (!active) return;
    const { dataset, indexed } = active;
    $('st-format').textContent = dataset.format.toUpperCase();
    $('st-records').textContent = place.isList ? plural(Math.floor(place.view.total * indexed), 'record') : plural(place.view.total, 'member');
    $('st-size').textContent = dataset.sizeLabel;
    $('st-index').textContent = indexed < 1 ? `indexing ${Math.floor(indexed * 100)}%` : 'indexed';
  }

  function showCount() {
    const count = session.place?.count ?? null;
    scroller.bar.setDensity(count?.ticks ?? null);
    $('st-filter').hidden = !count;
    $('st-cancel').hidden = !count?.running;
    if (!count) return;
    $('st-count').textContent = describe(count, session.place);
  }

  function showPosition() {
    if (!session.active) return;
    $('st-position').textContent = `${session.nameOf(scroller.anchor.id)} · ${formatPercent(scroller.bar.fraction)}`;
  }

  function openGoTo() {
    const input = h('input.text-input', { placeholder: '1204331, 60%, first or last', 'aria-label': 'Go to record', autocomplete: 'off', spellcheck: false });
    const note = h('p.form-note', {}, `A record number up to ${formatCount(session.place.view.total)}, a percentage, first or last`);
    const form = h('form.goto', { onsubmit: (event) => {
      event.preventDefault();
      const id = parsePlace(input.value, session.place.view.total);
      if (id === null) {
        note.textContent = 'Enter a number, a percentage, first or last';
        note.classList.add('bad');
        return;
      }
      popover.close(false);
      $('viewport').focus({ preventScroll: true });
      if (id === Infinity) scroller.goToEnd();
      else scroller.goTo(id, { select: true });
    } }, input, note);
    const popover = openPopover($('st-position'), form, { align: 'right', width: 280, label: 'Go to' });
  }

  const goTo = () => session.active && togglePopover($('st-position'), openGoTo);
  $('st-position').onclick = goTo;
  $('st-cancel').onclick = () => session.cancelCount();
  session.on('place index', showFile);
  session.on('count', showCount);
  session.on('look', () => scroller.bar.drawDensity());
  session.on('frame', showPosition);
  return { goTo };
}

function describe(count, place) {
  if (count.cancelled) return `counting stopped at ${formatPercent(count.visited / count.target, 0)}`;
  if (count.running) return `counting… ${Math.floor((100 * count.visited) / count.target)}%`;
  const verb = place.mode === 'schema' && place.show === 'violations' ? 'with violations' : 'match';
  const scope = count.limited ? `counted first ${formatCount(count.visited)} (preview limit)` : `counted in ${formatSeconds(count.elapsed)}`;
  return `${formatMatches(count, verb)} · ${scope}`;
}

/** Record id for what was typed, Infinity for the end, null when it makes no sense. */
function parsePlace(text, total) {
  const clean = text.trim().toLowerCase().replace(/[,\s_]/g, '');
  if (clean === 'first') return 0;
  if (clean === 'last' || clean === '100%') return Infinity;
  const [, number, percent] = /^(\d+(?:\.\d+)?)(%?)$/.exec(clean) ?? [];
  if (number === undefined || (percent && number > 100) || (!percent && number.includes('.'))) return null;
  const id = percent ? Math.floor((total * number) / 100) : number - 1;
  return Math.min(total - 1, Math.max(0, id));
}
