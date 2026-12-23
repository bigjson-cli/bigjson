// What the page says about its state: that a list is empty or cannot be opened,
// that the file changed on disk, or that the server is gone.
import { $, h } from './dom.ts';
import type { Session } from './session.ts';

/** How the program is started. The empty screen and the banner name it. */
export const START_COMMAND = 'npx bigjson';

export function mountBanners(session: Session): void {
  const viewport = $('viewport');
  const message = h('div.nothing', { hidden: true });

  /** The message stands where the records would be, when there are none. */
  function showNothing(): void {
    const { place } = session;
    const reason = place ? session.view.nothing : null;
    const text = place && reason ? reasonText(session, reason) : '';
    message.textContent = text;
    message.hidden = text === '';
    // The data view may have replaced all that was in the viewport.
    if (text !== '' && !message.isConnected) viewport.append(message);
  }

  session.on('frame place files', showNothing);
}

function reasonText(session: Session, reason: 'empty' | 'failed'): string {
  const { place } = session;
  if (!place) return '';
  if (reason === 'failed') {
    // A fault of the page is not told to the user.
    return place.failed && place.failed.code !== 'bad_request' ? place.failed.message : '';
  }
  if (place.windows?.view.kind === 'object') return 'This object has no members.';
  return place.path.length === 0 ? 'This file has no records.' : 'This list is empty.';
}
