// The pending bar under the data, and the Changes drawer that lists every
// pending change with its before and after.
import { describeChange } from './changes.js';
import { $, h, icon, keyLabel } from './dom.js';
import { plural } from './format.js';
import { confirmDialog, toast } from './layers.js';

const LONGEST = 400; // characters of a value shown in the drawer

const clip = (text) => (text.length > LONGEST ? `${text.slice(0, LONGEST)}…` : text);

export function setupPending(session, drawers) {
  const save = () => session.save(() => toast('Saved (preview: nothing was written)'));

  $('pending-save').append(' ', h('kbd', {}, keyLabel('S')));
  $('pending-review').onclick = () => drawers.toggle('changes');
  $('pending-undo').onclick = () => session.undo();
  $('pending-redo').onclick = () => session.redo();
  $('pending-save').onclick = save;
  $('pending-discard').onclick = discardAll;

  function discardAll() {
    const count = session.active.changes.pending.length;
    confirmDialog({
      title: 'Discard all changes?', text: `This drops ${plural(count, 'pending change')} to ${session.active.dataset.name}. The file on disk stays as it is.`,
      action: 'Discard all', run: () => session.discardAll(),
    });
  }

  // The drawer may cover the bar, so it carries the two main actions as well.
  const footer = {
    text: h('span.form-note'),
    discard: h('button.btn', { onclick: discardAll }, 'Discard all'),
    save: h('button.btn.primary', { onclick: save }, 'Save'),
  };
  const footerBar = h('footer', {}, footer.text, h('span.grow'), footer.discard, footer.save);

  function showFooter() {
    const saving = session.active?.saving ?? null;
    footer.text.textContent = saving === null ? '' : `Writing a new copy… ${Math.floor(saving * 100)}%`;
    footer.discard.disabled = footer.save.disabled = saving !== null || !session.active?.changes.pending.length;
  }

  function showBar() {
    const file = session.active;
    const count = file?.changes.pending.length ?? 0;
    const saving = file?.saving ?? null;
    $('pending').hidden = !count;
    if (!count) return;
    $('pending-text').textContent = saving === null ? plural(count, 'pending change') : `Writing a new copy… ${Math.floor(saving * 100)}%`;
    $('pending-progress').style.width = `${(saving ?? 0) * 100}%`;
    for (const button of $('pending').querySelectorAll('button')) button.disabled = saving !== null;
    if (saving !== null) return;
    $('pending-undo').disabled = !file.changes.undoStack.length;
    $('pending-redo').disabled = !file.changes.redoStack.length;
  }

  function entry(change) {
    const { title, where, before, after } = describeChange(change);
    const canGo = change.type !== 'bulk' && change.scope === session.place.path;
    const go = () => session.scroller.goTo(change.id, { y: session.scroller.height / 3, select: true });
    return h('li.change', {},
      h('div.change-head', {},
        canGo ? h('button.change-title', { onclick: go, title: 'Go to this record' }, title) : h('span.change-title', {}, title),
        h('button.icon-btn', { 'aria-label': 'Revert this change', title: 'Revert', onclick: () => session.revert(change) }, icon('revert'))),
      where ? h('code.where', {}, where) : null,
      before === undefined ? null : h('code.before', {}, clip(before)),
      after === undefined ? null : h('code.after', {}, clip(after)));
  }

  function showDrawer() {
    if (!drawers.isOpen('changes')) return;
    const pending = session.active?.changes.pending ?? [];
    drawers.fill('Changes', pending.length
      ? h('ul.changes', {}, ...pending.toReversed().map(entry))
      : h('p.empty-note', {}, 'No pending changes. Double-click a value to edit it.'), { footer: footerBar });
  }

  const show = () => {
    showBar();
    showFooter();
    // While saving, "changes" fires on every step; the list has not changed then.
    if ((session.active?.saving ?? null) === null) showDrawer();
  };
  session.on('changes place files', show);
  drawers.onOpen('changes', showDrawer);
  return { save };
}
