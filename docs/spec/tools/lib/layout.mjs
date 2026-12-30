// A layered drawing, top to bottom, of the lines that lead on over one or two rows. Every edge has a column of its own through the layers that
// it passes, and its label is a box in one of them, so that no line crosses a box. Lines run
// down in the columns and sideways only in the gaps between layers.

const APART = 16;
const LANE = 9;
const MARGIN = 12;
const LOOP = 30;
/** A line over more rows than this is not drawn: it becomes a stub. */
const FAR = 2;
/** The count of what comes in by stubs, and the room around a stub, in a card. */
const COUNT = 20;
const INSET = 8;
const BETWEEN = 4;

/** The edges that close a circle, seen from the root. */
function backEdges(ids, edges, root) {
  const out = new Map(ids.map((id) => [id, []]));
  for (const edge of edges) if (edge.from !== edge.to) out.get(edge.from).push(edge);
  const back = new Set();
  const state = new Map();
  const visit = (id) => {
    state.set(id, 'open');
    for (const edge of out.get(id)) {
      if (state.get(edge.to) === 'open') back.add(edge);
      else if (!state.has(edge.to)) visit(edge.to);
    }
    state.set(id, 'done');
  };
  for (const id of [root, ...ids]) if (out.has(id) && !state.has(id)) visit(id);
  return back;
}

/** The longest way from above, so that every edge points down. */
function rank(items, chains) {
  const waits = new Map(items.map((item) => [item, 0]));
  for (const c of chains) if (c.upper !== c.lower) waits.set(c.lower, waits.get(c.lower) + 1);
  const ready = items.filter((item) => waits.get(item) === 0);
  for (const item of ready) {
    for (const c of chains) {
      if (c.upper !== item || c.upper === c.lower) continue;
      // Every other layer is one for labels.
      c.lower.rank = Math.max(c.lower.rank, item.rank + 2);
      waits.set(c.lower, waits.get(c.lower) - 1);
      if (waits.get(c.lower) === 0) ready.push(c.lower);
    }
  }
}

function crossings(layers) {
  let found = 0;
  for (const layer of layers.slice(0, -1)) {
    const ends = layer.flatMap((item) => item.down.map((other) => [item.order, other.order]));
    for (let i = 0; i < ends.length; i++) {
      for (let j = i + 1; j < ends.length; j++) if ((ends[i][0] - ends[j][0]) * (ends[i][1] - ends[j][1]) < 0) found++;
    }
  }
  return found;
}

const number = (layer) => layer.forEach((item, i) => { item.order = i; });
const mean = (values, otherwise) => (values.length ? values.reduce((a, b) => a + b, 0) / values.length : otherwise);

/** Orders each layer by where its neighbours stand, and keeps the best of the tries. */
function order(layers) {
  layers.forEach(number);
  let best = layers.map((layer) => [...layer]);
  let fewest = crossings(layers);
  for (let round = 0; round < 24 && fewest > 0; round++) {
    const down = round % 2 === 0;
    for (const layer of down ? layers : [...layers].reverse()) {
      for (const item of layer) item.wish = mean((down ? item.up : item.down).map((o) => o.order), item.order);
      layer.sort((a, b) => a.wish - b.wish || a.order - b.order);
      number(layer);
    }
    const now = crossings(layers);
    if (now < fewest) {
      fewest = now;
      best = layers.map((layer) => [...layer]);
    }
  }
  best.forEach((layer, i) => {
    layers[i] = layer;
    number(layer);
  });
}

/** Puts the items of a layer near their wished centres, without changing their order. */
function place(layer) {
  const left = [];
  const right = [];
  layer.forEach((item, i) => {
    const least = i ? left[i - 1] + layer[i - 1].room / 2 + APART + item.room / 2 : Number.NEGATIVE_INFINITY;
    left[i] = Math.max(item.wish, least);
  });
  for (let i = layer.length - 1; i >= 0; i--) {
    const most = i < layer.length - 1 ? right[i + 1] - layer[i + 1].room / 2 - APART - layer[i].room / 2 : Number.POSITIVE_INFINITY;
    right[i] = Math.min(layer[i].wish, most);
  }
  // Both keep the distances, so their middle does too.
  layer.forEach((item, i) => { item.x = (left[i] + right[i]) / 2; });
}

function across(layers) {
  for (const layer of layers) {
    let at = 0;
    for (const item of layer) {
      item.x = at + item.room / 2;
      at += item.room + APART;
    }
    for (const item of layer) item.x -= at / 2;
  }
  for (let round = 0; round < 40; round++) {
    const down = round % 2 === 0;
    for (const layer of down ? layers : [...layers].reverse()) {
      for (const item of layer) item.wish = mean((down ? item.up : item.down).map((o) => o.x), item.x);
      place(layer);
    }
  }
  const lowest = Math.min(...layers.flat().map((item) => item.x - item.room / 2));
  for (const item of layers.flat()) item.x = Math.round(item.x - lowest + MARGIN);
}

/** A port stands where its column is, when the node is wide enough there, so that the line is straight. */
function portsOf(item, columns) {
  const inset = 16;
  const gap = Math.min(18, (item.w - 2 * inset) / Math.max(1, columns.length - 1));
  const [first, last] = [item.x - item.w / 2 + inset, item.x + item.w / 2 - inset];
  const ports = columns.map((x) => Math.min(last, Math.max(first, x)));
  for (let i = 1; i < ports.length; i++) ports[i] = Math.max(ports[i], ports[i - 1] + gap);
  for (let i = ports.length - 1; i >= 0; i--) ports[i] = Math.min(ports[i], last - (ports.length - 1 - i) * gap);
  return ports.map(Math.round);
}

/**
 * `nodes`: {id, w, h}; `edges`: {from, to, w, h, stubH} with the size of the label and the
 * height of its stub; `root`: an id. Gives places {x, y, w, h}: of the cards of the nodes, of
 * the drawn edges with their `points` and labels, and of the stubs. `index` is the place of
 * an edge in `edges`.
 */
export function layout({ nodes, edges, root }) {
  const items = nodes.map((node) => ({ node, rank: 0, up: [], down: [], w: node.w, h: node.h, room: node.w }));
  const byId = new Map(items.map((item) => [item.node.id, item]));
  const back = backEdges([...byId.keys()], edges, root);
  const chains = edges.map((edge) => {
    const [upper, lower] = back.has(edge) ? [edge.to, edge.from] : [edge.from, edge.to];
    return { edge, upper: byId.get(upper), lower: byId.get(lower), reversed: back.has(edge) };
  });
  rank(items, chains);
  // What goes back, or over more than two rows, is not drawn: a stub in the card of its node.
  for (const c of chains) c.stub = c.upper !== c.lower && (c.reversed || (c.lower.rank - c.upper.rank) / 2 > FAR);
  const stubsOf = new Map(items.map((item) => [item, []]));
  const coming = new Map(items.map((item) => [item, 0]));
  for (const c of chains) {
    if (!c.stub) continue;
    stubsOf.get(byId.get(c.edge.from)).push(c);
    const to = byId.get(c.edge.to);
    coming.set(to, coming.get(to) + 1);
  }
  for (const item of items) {
    const stubs = stubsOf.get(item);
    item.above = coming.get(item) ? COUNT : 0;
    item.h = item.above + item.node.h + stubs.reduce((sum, c) => sum + c.edge.stubH + BETWEEN, 0) + (stubs.length ? INSET - BETWEEN : 0);
  }

  const layers = [];
  const enter = (item) => {
    while (layers.length <= item.rank) layers.push([]);
    layers[item.rank].push(item);
  };
  // The order of the first try: as the edges lead on from the root.
  const seen = new Set();
  const visit = (item) => {
    if (seen.has(item)) return;
    seen.add(item);
    enter(item);
    for (const c of chains) {
      if (c.upper !== item || c.upper === c.lower || c.stub) continue;
      const label = c.upper.rank + 2 * Math.floor((c.lower.rank - c.upper.rank) / 4) + 1;
      c.way = [c.upper];
      for (let r = c.upper.rank + 1; r < c.lower.rank; r++) {
        const isLabel = r === label;
        const between = { rank: r, up: [], down: [], w: isLabel ? c.edge.w : 0, h: isLabel ? c.edge.h : 0, room: isLabel ? c.edge.w : 0 };
        if (isLabel) c.label = between;
        c.way.push(between);
        enter(between);
      }
      c.way.push(c.lower);
      for (let i = 1; i < c.way.length; i++) {
        c.way[i - 1].down.push(c.way[i]);
        c.way[i].up.push(c.way[i - 1]);
      }
      visit(c.lower);
    }
  };
  for (const c of chains) {
    if (c.upper !== c.lower) continue;
    // A loop stands at the right side of its node, with its label.
    c.upper.loops = [...(c.upper.loops ?? []), c];
    c.upper.room = c.upper.w + 2 * Math.max(...c.upper.loops.map((l) => LOOP + l.edge.w));
  }
  if (byId.has(root)) visit(byId.get(root));
  for (const item of items) visit(item);
  order(layers);
  across(layers);

  // Where the lines leave and reach a node: side by side, in the order of their other ends.
  const port = new Map();
  for (const item of items) {
    for (const [side, mine, towards] of [['bottom', 'upper', 1], ['top', 'lower', -2]]) {
      const here = chains.filter((c) => c.way && c[mine] === item).sort((a, b) => a.way.at(towards).x - b.way.at(towards).x);
      portsOf(item, here.map((c) => c.way.at(towards).x)).forEach((x, i) => port.set(`${side} ${chains.indexOf(here[i])}`, x));
    }
  }

  // Each gap between two layers has as many lanes as sideways pieces that would meet.
  const gaps = layers.map(() => []);
  chains.forEach((c, k) => {
    if (!c.way) return;
    c.xs = c.way.map((item, i) => (i === 0 ? port.get(`bottom ${k}`) : i === c.way.length - 1 ? port.get(`top ${k}`) : item.x));
    c.lanes = [];
    for (let i = 1; i < c.way.length; i++) {
      const [from, to] = [c.xs[i - 1], c.xs[i]];
      if (from === to) continue;
      const lanes = gaps[c.way[i - 1].rank];
      const span = [Math.min(from, to) - 4, Math.max(from, to) + 4];
      let lane = lanes.findIndex((taken) => taken.every(([a, b]) => span[1] < a || span[0] > b));
      if (lane < 0) lane = lanes.push([]) - 1;
      lanes[lane].push(span);
      c.lanes[i] = lane;
    }
  });
  const tops = [];
  const heights = layers.map((layer) => Math.max(0, ...layer.flatMap((item) => [item.h, ...(item.loops ?? []).map((l) => l.edge.h * item.loops.length)])));
  let y = MARGIN;
  layers.forEach((_, i) => {
    tops[i] = y;
    y += heights[i] + 2 * LANE + gaps[i].length * LANE;
  });
  const top = (item) => tops[item.rank];
  const boxOf = (item) => ({ x: item.x - item.w / 2, y: top(item), w: item.w, h: item.h });

  const drawn = chains.flatMap((c, index) => {
    if (c.stub) return [];
    const { from, to } = c.edge;
    if (!c.way) {
      const item = c.upper;
      const at = item.loops.indexOf(c);
      const [right, above, step] = [item.x + item.w / 2, top(item), item.h / (item.loops.length * 2 + 1)];
      const out = right + LOOP / 2 + at * 4;
      const points = [[right, above + step * (2 * at + 1)], [out, above + step * (2 * at + 1)], [out, above + step * (2 * at + 2)], [right, above + step * (2 * at + 2)]];
      return { index, from, to, points, label: { x: right + LOOP, y: above + at * c.edge.h, w: c.edge.w, h: c.edge.h } };
    }
    const points = [[c.xs[0], top(c.way[0]) + c.way[0].h]];
    for (let i = 1; i < c.way.length; i++) {
      const before = c.way[i - 1];
      const item = c.way[i];
      if (c.xs[i] !== c.xs[i - 1]) {
        const lane = tops[before.rank] + heights[before.rank] + LANE * (c.lanes[i] + 1);
        points.push([c.xs[i - 1], lane], [c.xs[i], lane]);
      }
      // A column goes through its whole layer; the last piece ends at the node.
      points.push([c.xs[i], top(item)]);
      if (i < c.way.length - 1) points.push([c.xs[i], top(item) + heights[item.rank]]);
    }
    return { index, from, to, points, label: boxOf(c.label) };
  });

  const stubs = [];
  const boxes = items.map((item) => {
    const card = boxOf(item);
    let below = card.y + item.above + item.node.h;
    for (const c of stubsOf.get(item)) {
      stubs.push({ index: chains.indexOf(c), from: c.edge.from, to: c.edge.to, x: card.x + INSET, y: below, w: card.w - 2 * INSET, h: c.edge.stubH });
      below += c.edge.stubH + BETWEEN;
    }
    const incoming = item.above ? { count: coming.get(item), x: card.x + INSET, y: card.y + BETWEEN / 2, w: card.w - 2 * INSET, h: COUNT - BETWEEN / 2 } : null;
    return { id: item.node.id, row: item.rank / 2, ...card, body: { y: card.y + item.above, h: item.node.h }, incoming };
  });
  stubs.sort((a, b) => a.index - b.index);
  const all = [...boxes, ...drawn.map((e) => e.label)];
  const width = Math.ceil(Math.max(0, ...all.map((b) => b.x + b.w), ...drawn.flatMap((e) => e.points.map((p) => p[0]))) + MARGIN);
  return { width, height: Math.ceil(y), nodes: boxes, edges: drawn, stubs };
}
