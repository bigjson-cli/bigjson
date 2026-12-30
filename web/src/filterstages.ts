// `Stages of before`, under `Recent` in the filter popup: what a session has kept of a list. The
// way to a stage goes into the draft as one filter. Nothing here changes a stage, or applies one.
import type { RequestError } from './client.ts';
import { h } from './doors.ts';
import type { Place } from './files.ts';
import { blocked, type Host, seen } from './filterhelp.ts';
import type { ContainerPath, Stage, StageId } from './protocol/index.ts';
import { chainOf, rowsOf, shownLabel } from './stages.ts';
import * as viewBar from './texts/view_bar.ts';

/** So much of a name or a filter is shown. */
const SHOWN = 300;

export interface StagesBefore {
  /**
   * The group for the list on the screen. `null`: it has no stages, or they are not known yet.
   * Then they are asked for, and `changed` is called when they are there.
   */
  section(): HTMLElement | null;
  /** They are asked for again after it, and no click counts any more. */
  close(): void;
}

export function stagesBefore(popup: Host, changed: () => void, refused: () => void): StagesBefore {
  const { session, draft } = popup;
  /** The list that was asked about, and its stages. */
  let of: Place | null = null;
  let stages: readonly Stage[] = [];
  /** The newest click. */
  let clicked: symbol | null = null;

  async function ask(place: Place): Promise<void> {
    const file = place.file.info.id;
    const ofStages = (container: ContainerPath) => session.client.request('stages.get', { file, container });
    // Without an answer there is no group. What is wrong with the list, its view tells.
    const answer = await session.ofList(place, ofStages).catch(() => null);
    if (of !== place || !answer?.stages.length) return;
    ({ stages } = answer);
    changed();
  }

  async function use(id: StageId, isAdded: boolean): Promise<void> {
    const click = Symbol('click');
    clicked = click;
    const place = of;
    const within = chainOf(stages, id);
    try {
      const { text } = await session.client.request('stages.text', { within });
      if (clicked !== click || session.place !== place) return;
      if (!isAdded) await draft.replace(text);
      else if (blocked(popup)) refused();
      else await draft.add(text);
    } catch (error) {
      if (clicked === click) session.tell((error as RequestError).message);
    }
  }

  return {
    section() {
      const { place } = session;
      if (place !== of) {
        of = place;
        stages = [];
        if (place) void ask(place);
      }
      if (stages.length === 0) return null;
      const rows = rowsOf(stages).map(({ stage }) => {
        const button = h(
          'button.use',
          { type: 'button', onclick: (event: MouseEvent) => void use(stage.id, event.shiftKey) },
          h('code', {}, seen(shownLabel(stages, stage, SHOWN), SHOWN)),
        );
        // not a text: by this the list finds the button again that had the focus. It is no filter.
        button.dataset.text = `stage ${stage.id}`;
        return h('div.entry', {}, button);
      });
      return h('section', {}, h('h2', {}, viewBar.recentStages), ...rows);
    },
    close() {
      of = null;
      stages = [];
      clicked = null;
    },
  };
}
