// Builds docs/flows/index.html from the flows and the maps: one page that opens from the disk.
// node docs/spec/tools/page.mjs [--single <file>] [--ref <commit>] [--root <folder>]
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { main, readArgs, sourceOf } from './lib/args.mjs';
import { flowsOf, mapsOf } from './lib/data.mjs';
import { factsOf } from './lib/facts.mjs';
import { layout } from './lib/layout.mjs';
import { list } from './lib/map.mjs';
import { SCRIPT, STYLE, tokensStyle } from './lib/style.mjs';
import { worded } from './lib/words.mjs';

export const PAGE = 'docs/flows/index.html';
const NODE_WIDTH = 210;

const escape = (value) => String(value).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** A sentence of a map without its backticks; what stood between them looks like a label. */
const rich = (value) => escape(value).replace(/`([^`]+)`/g, '<span class="ui">$1</span>').replaceAll('`', '');
const bare = (value) => String(value ?? '').replaceAll('`', '');

/** A text in lines of at most `most` letters, broken between words. */
function wrap(value, most) {
  const lines = [];
  for (const word of bare(value).split(/\s+/).filter(Boolean)) {
    for (const piece of word.match(new RegExp(`.{1,${most}}`, 'gu'))) {
      if (lines.length && lines.at(-1).length + piece.length < most) lines[lines.length - 1] += ` ${piece}`;
      else lines.push(piece);
    }
  }
  return lines;
}

const written = (lines, x, y, step, kind) =>
  lines.map((line, i) => `<text class="${kind}" x="${x}" y="${y + i * step}">${escape(line)}</text>`).join('');

/** What a node of the flow needs from the maps. */
function statusNames(maps) {
  return (ref, feature) => {
    if (ref === 'none') return 'nothing';
    const row = maps.find((m) => m.feature === feature)?.sections.statuses?.find((r) => r.cells[0] === ref);
    return row?.cells[1] ?? ref;
  };
}

function message(facts, id) {
  const found = facts.texts.get(id);
  return found ? found.forms.map((form) => `“${escape(form)}”`).join(' / ') : escape(id);
}

/** What the user reads when a guard fails: the page's words; before them a title, the server's. */
function seen(facts, { texts, pages }) {
  const said = (ids) => ids.map((id) => message(facts, id)).join(' / ');
  if (!pages.length) return texts.length ? said(texts) : 'nothing is shown';
  const titled = pages.some((id) => facts.texts.get(id)?.kind === 'title');
  return titled && texts.length ? `${said(pages)} — ${said(texts)}` : said(pages);
}

const row = (name, value) => (value ? `<dt>${name}</dt><dd>${value}</dd>` : '');
const lines = (items) => (items.length ? `<ul>${items.map((item) => `<li>${rich(item)}</li>`).join('')}</ul>` : '');

function blockOf(ref, maps, facts) {
  const [feature, id] = ref.split(':');
  const block = maps.find((m) => m.feature === feature)?.blocks.find((b) => b.id === id);
  if (!block) return '';
  const names = statusNames(maps);
  const { props, guards } = block;
  const said = (key) => rich(props[key]?.value ?? '');
  const option = props.actor?.value === 'command line' ? props.api?.value : undefined;
  const title = block.label ?? option ?? (props.when ? `By itself: ${props.when.value}` : id);
  const from = block.from.map((s) => names(s, feature)).join(', ');
  const way = block.to ? `${from} → ${names(block.to, feature)}` : from === 'nothing' ? '' : `in: ${from}`;
  const who = [props.actor?.value, props.who?.value, props.perm && props.perm.value !== 'any' ? props.perm.value : ''].filter(Boolean).join('; ');
  const required = guards.map((guard) => {
    const only = guard.kinds.length ? `<em>${rich(guard.kinds.join(', '))} only:</em> ` : '';
    return `<li>${only}${rich(guard.must)}<span class="if-not">If not: ${seen(facts, guard)}</span></li>`;
  });
  return [
    `<section><h3>${rich(title)}</h3>`,
    `<p class="way">${escape(way)}${way ? ' · ' : ''}${escape(ref)}</p><dl>`,
    row('Who', rich(who)),
    row('Where', said('screen')),
    row('When', said('when')),
    row('Required', required.length ? `<ol>${required.join('')}</ol>` : 'Nothing'),
    row('Changes', lines(list(props.w?.value ?? ''))),
    row('Also', lines([...list(props.fx?.value ?? ''), ...list(props.ev?.value ?? '').map((e) => `sends ${e}`)])),
    '</dl></section>',
  ].join('');
}

function picture(node, root, inline) {
  if (!node.picture) return node.no_shot ? `<p class="no-shot">No picture: ${escape(node.no_shot)}</p>` : '';
  let from = `pictures/${encodeURIComponent(node.picture)}`;
  const path = join(root, 'docs/flows/pictures', node.picture);
  if (inline && existsSync(path)) {
    const type = node.picture.endsWith('.svg') ? 'svg+xml' : node.picture.endsWith('.jpg') ? 'jpeg' : 'png';
    from = `data:image/${type};base64,${readFileSync(path).toString('base64')}`;
  }
  return `<img src="${from}" alt="${escape(`${node.name}: how it looks`)}" loading="lazy">`;
}

/** A rectangle of the drawing. */
const rect = ({ x, y, w, h }, radius, kind = '') => `<rect${kind ? ` class="${kind}"` : ''} x="${x}" y="${y}" width="${w}" height="${h}" rx="${radius}"/>`;
const button = (kind, data, name) => `<g class="${kind}" role="button" tabindex="0" ${data} aria-label="${escape(bare(name))}">`;

function drawing(flow, at) {
  const nodes = flow.nodes.map((node) => {
    const name = wrap(node.name, 24);
    const detail = wrap(node.detail, 32);
    return { id: node.id, node, name, detail, w: NODE_WIDTH, h: 20 + name.length * 18 + detail.length * 16 };
  });
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const edges = flow.edges
    .filter((edge) => byId.has(edge.from) && byId.has(edge.to))
    .map((edge) => {
      const label = wrap(edge.label, 20);
      const stub = wrap(`${edge.label} → ${byId.get(edge.to).node.name}`, 30);
      return { from: edge.from, to: edge.to, text: edge.label, label, stub, stubH: stub.length * 14 + 8, w: Math.ceil(Math.max(2, ...label.map((l) => l.length)) * 7) + 12, h: label.length * 15 + 6 };
    });
  const made = layout({ nodes, edges, root: flow.root });
  const types = (id) => escape((byId.get(id).node.types ?? []).join(' '));
  const between = (e) => `data-from="${escape(e.from)}" data-to="${escape(e.to)}"`;
  const paths = made.edges.map((drawn) => {
    const way = drawn.points.map(([x, y], k) => `${k ? 'L' : 'M'}${x} ${y}`).join('');
    return `<path class="edge" ${between(drawn)} d="${way}" marker-end="url(#tip-${at})"/>`;
  });
  const labels = made.edges.map((drawn) => {
    const { x, y, w } = drawn.label;
    return `<g class="label" ${between(drawn)}>${rect(drawn.label, 3)}${written(edges[drawn.index].label, x + w / 2, y + 14, 15, 'on-edge')}</g>`;
  });
  const steps = made.nodes.map((box) => {
    const { node, name, detail } = byId.get(box.id);
    const x = box.x + box.w / 2;
    const id = `data-node="${escape(node.id)}"`;
    const body = { x: box.x, y: box.body.y, w: box.w, h: box.body.h };
    const radius = node.decision ? 18 : 5;
    const parts = [
      `<g class="step${node.decision ? ' decision' : ''}" ${id} data-types="${types(node.id)}">`,
      rect(box, radius, 'card'),
      `${button('node', id, node.name)}${rect(body, radius, 'hit')}`,
      written(name, x, body.y + 22, 18, 'name'),
      written(detail, x, body.y + 22 + name.length * 18, 16, 'detail'),
      '</g>',
    ];
    if (box.incoming) {
      const said = `${box.incoming.count} more ${box.incoming.count === 1 ? 'comes' : 'come'} here`;
      parts.push(`${button('come', id, `${said}: ${node.name}`)}${rect(box.incoming, 3)}${written([said], x, box.incoming.y + 13, 14, 'count')}</g>`);
    }
    for (const stub of made.stubs.filter((s) => s.from === box.id)) {
      const edge = edges[stub.index];
      parts.push(`${button('stub', between(stub), `${edge.text} → ${byId.get(stub.to).node.name}`)}${rect(stub, 3)}${written(edge.stub, x, stub.y + 15, 14, 'on-edge')}</g>`);
    }
    parts.push('</g>');
    return parts.join('');
  });
  const root = made.nodes.find((box) => box.id === flow.root);
  return [
    `<svg width="${made.width}" height="${made.height}" viewBox="0 0 ${made.width} ${made.height}" data-root="${root ? Math.round(root.x + root.w / 2) : 0}" role="group" aria-label="${escape(bare(flow.name))}">`,
    `<defs><marker id="tip-${at}" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path class="tip" d="M0 0L8 4L0 8z"/></marker></defs>`,
    ...paths,
    ...labels,
    ...steps,
    '</svg>',
  ].join('\n');
}

/** Every line of a step, each as a button that opens the step at its other end. */
function ways(flow, node) {
  const names = new Map(flow.nodes.map((n) => [n.id, n.name]));
  const listed = (title, end, other) => {
    const found = flow.edges.filter((edge) => edge[end] === node.id && names.has(edge[other]));
    // Read in the direction of the flow: the step it comes from first, the step it goes to last.
    const parts = (edge) => (end === 'to' ? [names.get(edge.from), edge.label] : [edge.label, names.get(edge.to)]);
    const items = found.map((edge) => `<li><button type="button" class="goto" data-goto="${escape(edge[other])}">${parts(edge).map(rich).join(' → ')}</button></li>`);
    return `<h3>${title}</h3>${items.length ? `<ul>${items.join('')}</ul>` : '<p class="facts">Nothing</p>'}`;
  };
  return `<nav class="ways">${listed('Comes from', 'to', 'from')}${listed('Goes on to', 'from', 'to')}</nav>`;
}

function flowPart(flow, at, { root, maps, facts, inline }) {
  const names = statusNames(maps);
  const featureOf = (type) => maps.find((m) => m.feature === `${type}s` || m.feature === `${type}es` || m.feature === type)?.feature;
  const statusName = (value) => {
    const [type, status] = String(value).split(':');
    return names(status, featureOf(type));
  };
  const details = flow.nodes.map((node) => {
    const about = [node.actor, node.status && `status ${statusName(node.status)}`, ...(node.types ?? [])].filter(Boolean);
    return [
      `<template data-for="${escape(node.id)}">`,
      `<h2 tabindex="-1">${rich(node.name)}</h2>`,
      `<p class="facts">${escape(about.join(' · '))}</p>`,
      node.detail ? `<p>${rich(node.detail)}</p>` : '',
      ways(flow, node),
      ...(node.transitions ?? []).map((ref) => blockOf(ref, maps, facts)),
      picture(node, root, inline),
      '</template>',
    ].join('\n');
  });
  const without = (flow.not_shown ?? []).map(({ value, reason }) => `<li>${escape(statusName(value))} <span>(${escape(value)})</span>: ${rich(reason)}</li>`);
  const size = (value, label, on) => `<button type="button" class="size" data-size="${value}" aria-pressed="${on}">${label}</button>`;
  return [
    `<section class="flow" id="flow-${escape(flow.id)}">`,
    `<div class="head"><h2>${rich(flow.name)}</h2><div class="sizes">${size('whole', 'Whole flow', false)}${size('readable', 'Readable size', true)}</div></div>`,
    '<div class="both">',
    `<div class="chart">\n${drawing(flow, at)}\n</div>`,
    '<aside class="details" hidden><button type="button" class="close">Close</button><div class="body" aria-live="polite"></div></aside>',
    '</div>',
    without.length ? `<div class="not-shown"><h3>Not shown here</h3><ul>${without.join('')}</ul></div>` : '',
    ...details,
    '</section>',
  ].join('\n');
}

export function build({ root, source, facts, maps, flows, inline = false }) {
  const shown = flows.filter((flow) => flow.data).map((flow) => worded(flow.data, facts));
  const types = [...new Set(shown.flatMap((flow) => flow.nodes.flatMap((node) => node.types ?? [])))].sort();
  const filters = types.map((type) => `<label><input type="checkbox" value="${escape(type)}" checked> ${escape(type)}</label>`);
  return [
    '<!doctype html>',
    '<html lang="en">',
    '<head>',
    '<meta charset="utf-8">',
    '<meta name="viewport" content="width=device-width, initial-scale=1">',
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; script-src \'unsafe-inline\'; img-src \'self\' data: file:; font-src data:">',
    '<title>bigjson flows</title>',
    `<style>\n${tokensStyle(source)}\n${STYLE}</style>`,
    '</head>',
    '<body>',
    '<header><h1>bigjson flows</h1>',
    `<fieldset class="filters"><legend>Show</legend>${filters.join('')}</fieldset></header>`,
    '<main>',
    ...shown.map((flow, at) => flowPart(flow, at, { root, maps, facts, inline })),
    '</main>',
    `<script>\n${SCRIPT}</script>`,
    '</body>',
    '</html>',
    '',
  ].join('\n');
}

function run(words) {
  const options = readArgs(words, ['--root', '--ref', '--single']);
  const source = sourceOf(options);
  const flows = flowsOf(options.root);
  const broken = flows.flatMap((flow) => flow.errors.map(({ line, msg }) => `${flow.path}:${line}: ${msg}`));
  if (broken.length) throw new Error(broken.join('\n'));
  if (!flows.length) {
    process.stdout.write('page: there is no flow yet\n');
    return 0;
  }
  const single = options.single;
  const made = build({ root: options.root, source, facts: factsOf(source), maps: mapsOf(options.root), flows, inline: single !== undefined });
  writeFileSync(single === undefined ? join(options.root, PAGE) : resolve(single), made);
  process.stdout.write(`page: ${single ?? PAGE} written from ${flows.length} flow${flows.length === 1 ? '' : 's'}\n`);
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) main(run);
