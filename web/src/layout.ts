// The elements of the page that are always there. The panels fill them; they find
// them by id. The markup is that of the approved preview, `design/mockup/index.html`,
// without the parts of later phases.
import type { Text } from './text.ts';
import * as bulkEdit from './texts/bulk_edit.ts';
import * as pending from './texts/pending.ts';

/**
 * Makes the page in `root`, the empty `<body>`. Of its two `main` elements one is hidden:
 * the records, or what stands there without a file.
 */
export function buildLayout(root: HTMLElement): void {
  // Nothing from outside is in this text, and `text` escapes the messages: it is safe as HTML.
  const template = document.createElement('template');
  template.innerHTML = MARKUP;
  root.replaceChildren(template.content);
}

const SIGNS: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' };

/** A message for the markup: between tags, or in an attribute with `"`. */
export function text(message: Text): string {
  return message.replace(/[&<>"]/g, (sign) => SIGNS[sign] ?? sign);
}

const MARKUP = `
<svg class="sprite" aria-hidden="true">
  <symbol id="i-sidebar" viewBox="0 0 16 16"><rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M6 3v10"/></symbol>
  <symbol id="i-help" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6"/><path d="M6.2 6.3a1.8 1.8 0 1 1 2.6 1.6c-.5.3-.8.6-.8 1.2M8 11.3v.01"/></symbol>
  <symbol id="i-sun" viewBox="0 0 16 16"><circle cx="8" cy="8" r="2.75"/><path d="M8 1.75v1M8 13.25v1M1.75 8h1M13.25 8h1M3.6 3.6l.7.7M11.7 11.7l.7.7M3.6 12.4l.7-.7M11.7 4.3l.7-.7"/></symbol>
  <symbol id="i-moon" viewBox="0 0 16 16"><path d="M13.2 9.6A5.6 5.6 0 0 1 6.4 2.8a5.6 5.6 0 1 0 6.8 6.8z"/></symbol>
  <symbol id="i-plus" viewBox="0 0 16 16"><path d="M8 3.5v9M3.5 8h9"/></symbol>
  <symbol id="i-close" viewBox="0 0 16 16"><path d="M4.5 4.5l7 7M11.5 4.5l-7 7"/></symbol>
  <symbol id="i-check" viewBox="0 0 16 16"><path d="M3.5 8.5l3 3 6-7"/></symbol>
  <symbol id="i-clock" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6"/><path d="M8 4.8V8l2.2 1.4"/></symbol>
  <symbol id="i-star" viewBox="0 0 16 16"><path d="M8 2.5l1.7 3.4 3.8.6-2.7 2.7.6 3.8L8 11.2 4.6 13l.6-3.8L2.500 6.500l3.8-.6z"/></symbol>
  <symbol id="i-chevron" viewBox="0 0 16 16"><path d="M6 3.500L10.500 8 6 12.500"/></symbol>
  <symbol id="i-down" viewBox="0 0 16 16"><path d="M4 6l4 4 4-4"/></symbol>
  <symbol id="i-up" viewBox="0 0 16 16"><path d="M4 10l4-4 4 4"/></symbol>
  <symbol id="i-collapse" viewBox="0 0 16 16"><path d="M5 2.500l3 3 3-3M5 13.500l3-3 3 3M3 8h10"/></symbol>
  <symbol id="i-expand" viewBox="0 0 16 16"><path d="M5 5l3-3 3 3M5 11l3 3 3-3M3 8h10"/></symbol>
  <symbol id="i-filter" viewBox="0 0 16 16"><path d="M2.500 4h11M4.500 8h7M6.500 12h3"/></symbol>
  <symbol id="i-copy" viewBox="0 0 16 16"><rect x="5.500" y="5.500" width="8" height="8" rx="1.500"/><path d="M10.500 5.500V4A1.500 1.500 0 0 0 9 2.500H4A1.500 1.500 0 0 0 2.500 4v5A1.500 1.500 0 0 0 4 10.500h1.500"/></symbol>
  <symbol id="i-edit" viewBox="0 0 16 16"><path d="M3 13l.6-2.900 7-7 2.300 2.300-7 7zM9.300 4.400l2.300 2.300"/></symbol>
  <symbol id="i-more" viewBox="0 0 16 16"><path d="M3.500 8v.01M8 8v.01M12.500 8v.01" stroke-width="2"/></symbol>
  <symbol id="i-revert" viewBox="0 0 16 16"><path d="M5.500 3L2.500 6l3 3M2.500 6H10a3.500 3.500 0 0 1 0 7H6"/></symbol>
  <symbol id="i-folder" viewBox="0 0 16 16"><path d="M2 4.500A1 1 0 0 1 3 3.500h3l1.500 1.500H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/></symbol>
  <symbol id="i-file" viewBox="0 0 16 16"><path d="M4 2.500h5L12.500 6v7.500H4zM9 2.500V6h3.500"/></symbol>
  <symbol id="i-layers" viewBox="0 0 16 16"><path d="M8 2.500l5.500 3L8 8.500l-5.500-3zM2.500 8.250L8 11.250l5.500-3M2.500 11L8 14l5.500-3"/></symbol>
</svg>

<header class="topbar">
  <button class="icon-btn" id="toggle-side" aria-label="Toggle sidebar" title="Toggle sidebar" aria-expanded="true"><svg class="i"><use href="#i-sidebar"/></svg></button>
  <h1 class="said">bigjson</h1>
  <span class="wordmark" aria-hidden="true"><b>b</b>igjson</span>
  <button class="btn" id="session-button" type="button" aria-haspopup="menu" aria-expanded="false" hidden><svg class="i"><use href="#i-layers"/></svg><span class="session-name"></span><svg class="i"><use href="#i-down"/></svg></button>
  <i class="vr"></i>
  <span class="top-file">
    <span class="top-path"><span class="dir" id="file-dir"></span><strong id="file-name"></strong></span>
    <span class="badge" id="file-format"></span>
  </span>
  <span class="grow"></span>
  <button class="btn" id="open-files">Open… <kbd id="open-key"></kbd></button>
  <button class="icon-btn" id="show-help" aria-label="Keyboard shortcuts" title="Keyboard shortcuts"><svg class="i"><use href="#i-help"/></svg></button>
  <button class="icon-btn" id="toggle-theme" aria-label="Switch theme" title="Switch theme"><svg class="i for-dark"><use href="#i-sun"/></svg><svg class="i for-light"><use href="#i-moon"/></svg></button>
</header>

<div class="main" id="main">
  <aside class="sidebar" aria-label="Files and fields">
    <div class="side-head"><h2>Files</h2><span class="count" id="file-count"></span><span class="grow"></span><button class="icon-btn" id="add-file" aria-label="Open files" title="Open files"><svg class="i"><use href="#i-plus"/></svg></button></div>
    <input class="field-search" id="file-search" type="search" placeholder="Find a file" aria-label="Find a file" autocomplete="off" spellcheck="false" hidden>
    <ul class="files" id="files"></ul>
    <button class="btn close-listed" id="close-listed" type="button" hidden></button>
    <div class="drop-hint">Drop files anywhere to open</div>
    <section class="stages-panel" id="stages-panel" hidden>
      <div class="side-head"><h2 id="stages-title">Stages</h2><span class="count" id="stage-count"></span></div>
      <ul class="stage-tree" id="stage-tree" role="tree" aria-labelledby="stages-title"></ul>
    </section>
    <div class="side-head fields-head"><h2>Fields</h2><span class="count" id="field-count"></span></div>
    <input class="field-search" id="field-search" type="search" placeholder="Find a field" aria-label="Find a field" autocomplete="off" spellcheck="false">
    <ul class="fields" id="fields"></ul>
  </aside>

  <main class="content" id="content">
    <div class="filterbar">
      <nav class="stage-chain" id="stage-chain" aria-label="Stages" hidden></nav>
      <div class="filter-row">
        <div class="query" id="query-box">
          <div class="query-field">
            <div class="query-mirror" id="query-mirror" aria-hidden="true"></div>
            <input class="query-input" id="query" aria-label="Filter" aria-describedby="filter-error" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false">
          </div>
          <span class="summary" id="filter-summary"></span>
          <button class="icon-btn" id="filter-clear" aria-label="Clear the filter" title="Clear" hidden><svg class="i"><use href="#i-close"/></svg></button>
          <button class="icon-btn" id="filter-history" aria-label="Recent filters" title="Recent filters"><svg class="i"><use href="#i-clock"/></svg></button>
          <button class="icon-btn" id="filter-help" aria-label="Filter syntax" title="Filter syntax"><svg class="i"><use href="#i-help"/></svg></button>
        </div>
        <button class="btn" id="next-stage" type="button" disabled>Next stage</button>
        <button class="btn" id="bulk-edit" disabled>Export…</button>
        <button class="btn" id="bulk-menu" type="button" aria-haspopup="menu" aria-expanded="false" hidden>${text(bulkEdit.bulkEdit)} <svg class="i"><use href="#i-down"/></svg></button>
      </div>
      <div class="filter-error" id="filter-error" role="alert" hidden></div>
      <i class="count-progress" id="count-progress" hidden></i>
    </div>
    <div class="suggest" id="suggest">
      <span class="label">Suggested</span>
      <div class="chips" id="chips"></div>
      <button class="icon-btn" id="fold-strip" aria-label="Show or hide suggestions" aria-expanded="true" title="Hide suggestions"><svg class="i"><use href="#i-up"/></svg></button>
    </div>
    <div class="toolbar">
      <nav class="crumbs" id="crumbs" aria-label="Place in the file"></nav>
      <span class="grow"></span>
      <button class="icon-btn" id="collapse-all" aria-label="Collapse all" title="Collapse all"><svg class="i"><use href="#i-collapse"/></svg></button>
      <button class="icon-btn" id="expand-all" aria-label="Expand all" title="Expand all"><svg class="i"><use href="#i-expand"/></svg></button>
      <div class="seg stepper" id="depth" role="group" aria-label="How deep records open">
        <button data-depth="1">1</button><button data-depth="2">2</button><button data-depth="3">3</button><button data-depth="all">All</button>
      </div>
      <i class="vr"></i>
      <button class="toggle" id="toggle-colours" aria-pressed="true">Colours</button>
      <button class="toggle" id="toggle-wrap" aria-pressed="false">Wrap</button>
    </div>
    <div class="viewport" id="viewport" tabindex="0" role="region" aria-label="Records"></div>
    <div class="pending" id="pending" role="group" aria-label="${text(pending.bar)}" hidden>
      <i class="progress" id="pending-progress" hidden></i>
      <span id="pending-text" role="status"></span>
      <span class="grow"></span>
      <button class="btn" id="pending-review" type="button">${text(pending.changes)}</button>
      <button class="btn" id="pending-undo" type="button">${text(pending.undo)}</button>
      <button class="btn" id="pending-redo" type="button">${text(pending.redo)}</button>
      <button class="btn" id="pending-discard" type="button">${text(pending.discardAll)}</button>
      <button class="btn" id="pending-stop" type="button" hidden>${text(pending.stopSaving)}</button>
      <button class="btn primary" id="pending-save" type="button">${text(pending.save)} <kbd></kbd></button>
    </div>
  </main>
  <main class="empty" id="empty" aria-label="No open files" hidden>
    <div class="empty-target">
      <p class="big">Drop JSON or JSONL files here</p>
      <button class="btn" id="empty-open">Open files…</button>
      <p class="muted">or run: <code id="empty-command"></code></p>
      <div class="go-on" id="go-on" hidden></div>
    </div>
  </main>
  <aside class="drawer" id="drawer" hidden></aside>
</div>

<footer class="statusbar">
  <span class="st-group"><span id="st-format"></span><i class="vr"></i><span id="st-records"></span><i class="vr"></i><span id="st-size"></span><i class="vr"></i><span id="st-index"></span></span>
  <span class="st-group st-filter" id="st-filter" hidden><i class="vr"></i><span id="st-count"></span><button id="st-cancel">Cancel</button><span id="st-from-index" hidden></span><button id="st-index-hint" type="button" hidden></button></span>
  <span class="grow"></span>
  <span class="st-group"><button id="st-position" title="Go to a record"></button></span>
</footer>

<div class="drop-overlay" id="drop-overlay" hidden><strong>Drop to open</strong><span class="muted">JSON, JSONL, NDJSON · any size</span></div>
`;
