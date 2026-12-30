// The whole page on the demo server with the popup of the filter: `npm run dev`, then
// `/test/filterpopup.html`. `popup.open()` in the console opens it, and so does the button. It
// stands here until the bar of v8 has the button.
import { startApp } from '../src/app.ts';
import { boot } from '../src/boot.ts';
import { demoBackend } from '../src/demo/backend.ts';
import { DemoServer } from '../src/demo/server.ts';
import { h } from '../src/doors.ts';
import { mountFilterPopup } from '../src/filterpopup.ts';
import * as viewBar from '../src/texts/view_bar.ts';

boot();
const session = startApp(document.body, demoBackend(new DemoServer()));
const popup = mountFilterPopup(session);
const button = h('button.btn', { type: 'button', id: 'filter-button' }, viewBar.filterButton);
button.onclick = () => (popup.isOpen ? popup.close() : popup.open());
document.querySelector('.filter-row')?.append(button);
Object.assign(window, { session, popup });
