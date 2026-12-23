// The strip of suggested conditions, and the popover with all of them.
import { $, h } from './dom.js';
import { formatCount, formatEstimate } from './format.js';
import { arrowKeys, closePopover, openPopover, togglePopover } from './layers.js';
import { GROUPS, pickForStrip, suggest } from './profile.js';

export function setupSuggestBar(session) {
  let suggestions = [];

  /** Click replaces the filter, Shift-click adds to it. */
  const use = (text, event) => {
    closePopover();
    if (event.shiftKey) session.addCondition(text);
    else session.setFilter(text);
  };
  const estimate = ({ share }) => formatEstimate(share, session.place.view.total);

  function render() {
    const { place } = session;
    if (!place) return;
    $('suggest').hidden = place.mode === 'schema';
    const chips = place.isList ? conditionChips(place) : zoomChips(place);
    $('chips').replaceChildren(...chips);
    $('chips').scrollLeft = 0;
  }

  function conditionChips({ profile }) {
    if (!profile) return [h('span.side-note', {}, 'Reading a sample…')];
    suggestions = suggest(profile);
    const chips = pickForStrip(suggestions).map((item) => h('button.chip', {
      onclick: (event) => use(item.text, event), title: 'Click to use, Shift-click to add with "and"',
    }, item.text, h('span.est', {}, estimate(item))));
    return [...chips, h('button.chip.more', { id: 'more-suggestions', onclick: () => togglePopover($('more-suggestions'), openAll) }, 'More…')];
  }

  /** An object has no records to filter, but it may hold a list worth opening. */
  function zoomChips({ profile }) {
    return profile.fields.filter((field) => field.lazy).map((field) => h('button.chip', { onclick: () => session.zoomTo(field.lazy.childKey) },
      field.path, h('span.est', {}, `${formatCount(field.lazy.count)} items · Zoom in`)));
  }

  function openAll() {
    const groups = GROUPS.map((group) => [group, suggestions.filter((item) => item.group === group)]).filter(([, items]) => items.length);
    const list = h('div.all-suggestions', {}, ...groups.map(([group, items]) => h('section', {}, h('h3', {}, group),
      ...items.map((item) => h('button.example', { onclick: (event) => use(item.text, event) }, h('code', {}, item.text), h('span', {}, estimate(item)))))));
    arrowKeys(list);
    openPopover($('more-suggestions'), list, { align: 'right', width: 640, label: 'All suggestions' });
  }

  $('fold-strip').onclick = () => {
    const closed = $('suggest').classList.toggle('closed');
    $('fold-strip').setAttribute('aria-expanded', String(!closed));
    $('fold-strip').title = closed ? 'Show suggestions' : 'Hide suggestions';
  };
  session.on('place profile', render);
  session.on('filter', () => ($('suggest').hidden = session.place.mode === 'schema'));
}
