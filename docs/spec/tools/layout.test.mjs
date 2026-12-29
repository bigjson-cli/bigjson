import assert from 'node:assert/strict';
import test from 'node:test';
import { layout } from './lib/layout.mjs';

/** A repeatable made-up graph: a tree from node 0, with edges across and back. */
function graph(size, extra, seed) {
  let state = seed;
  const next = (n) => {
    state = (state * 48271) % 2147483647;
    return state % n;
  };
  const nodes = Array.from({ length: size }, (_, i) => ({ id: `n${i}`, w: 180, h: 50 + (i % 3) * 14 }));
  const edges = [];
  for (let i = 1; i < size; i++) edges.push({ from: `n${next(i)}`, to: `n${i}`, w: 60 + next(80), h: 18, stubH: 20 + 14 * next(2) });
  for (let i = 0; i < extra; i++) edges.push({ from: `n${next(size)}`, to: `n${next(size)}`, w: 60 + next(80), h: 18, stubH: 20 + 14 * next(2) });
  return { nodes, edges, root: 'n0' };
}

const overlap = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/** Whether a straight piece of a line runs through the inside of a box. */
function through([x1, y1], [x2, y2], box) {
  const inner = { x: box.x + 0.5, y: box.y + 0.5, w: box.w - 1, h: box.h - 1 };
  const piece = { x: Math.min(x1, x2), y: Math.min(y1, y2), w: Math.abs(x2 - x1) || 0.001, h: Math.abs(y2 - y1) || 0.001 };
  return overlap(inner, piece);
}

for (const [size, extra, seed] of [[5, 3, 1], [30, 0, 2], [30, 14, 3], [30, 25, 4], [18, 30, 5], [25, 46, 6]]) {
  test(`no line runs through a box, no box lies on another, every edge is there: ${size} nodes, ${extra} more edges`, () => {
    const made = graph(size, extra, seed);
    const drawn = layout(made);
    assert.equal(drawn.nodes.length, size);
    assert.equal(drawn.edges.length + drawn.stubs.length, made.edges.length, 'drawn lines and stubs are the edges');
    assert.deepEqual(
      [...drawn.edges, ...drawn.stubs].map((e) => e.index).sort((a, b) => a - b),
      made.edges.map((_, i) => i),
    );
    const labels = drawn.edges.map((e) => e.label);
    const boxes = [...drawn.nodes, ...labels];
    boxes.forEach((one, i) => {
      assert.ok(one.x >= 0 && one.y >= 0 && one.x + one.w <= drawn.width && one.y + one.h <= drawn.height, 'inside of the drawing');
      for (const other of boxes.slice(i + 1)) assert.ok(!overlap(one, other), 'two boxes overlap');
    });
    const at = (id) => drawn.nodes.find((n) => n.id === id);
    for (const edge of drawn.edges) {
      for (let i = 1; i < edge.points.length; i++) {
        const [a, b] = [edge.points[i - 1], edge.points[i]];
        assert.ok(a[0] === b[0] || a[1] === b[1], 'only straight pieces');
        for (const node of drawn.nodes) assert.ok(!through(a, b, node), `${edge.from}>${edge.to} runs through ${node.id}`);
        for (const label of labels) {
          if (label !== edge.label) assert.ok(!through(a, b, label), `${edge.from}>${edge.to} runs through a label`);
        }
      }
      // It begins at its node and ends at its node.
      for (const [point, node] of [[edge.points[0], at(edge.from)], [edge.points.at(-1), at(edge.to)]]) {
        assert.ok(point[0] >= node.x && point[0] <= node.x + node.w, 'ends beside its node');
        assert.ok(point[1] >= node.y - 0.5 && point[1] <= node.y + node.h + 0.5, 'ends above or below its node');
      }
      // Only a line that goes on, over two rows at most, is drawn.
      if (edge.from !== edge.to) {
        const rows = at(edge.to).row - at(edge.from).row;
        assert.ok(rows >= 1 && rows <= 2, `${edge.from}>${edge.to} goes over ${rows} rows`);
      }
    }
    // A stub stands in the card of its node, below its words; the count of what comes in stands above them.
    const inside = (part, node) => part.x >= node.x && part.x + part.w <= node.x + node.w && part.y >= node.y && part.y + part.h <= node.y + node.h;
    const parts = [];
    for (const stub of drawn.stubs) {
      const node = at(stub.from);
      const rows = at(stub.to).row - node.row;
      assert.ok(rows < 1 || rows > 2, 'a short line forward is no stub');
      assert.ok(inside(stub, node) && stub.y >= node.body.y + node.body.h, 'the stub is in its card');
      parts.push(stub);
    }
    for (const node of drawn.nodes) {
      const coming = drawn.stubs.filter((s) => s.to === node.id).length;
      assert.equal(node.incoming?.count ?? 0, coming);
      if (node.incoming) {
        assert.ok(inside(node.incoming, node) && node.incoming.y + node.incoming.h <= node.body.y, 'the count is in its card');
        parts.push(node.incoming);
      }
    }
    parts.forEach((one, i) => {
      for (const other of parts.slice(i + 1)) assert.ok(!overlap(one, other), 'two parts of cards overlap');
    });
  });
}

test('the root stands at the top, and the same data gives the same drawing', () => {
  const made = graph(30, 20, 7);
  const drawn = layout(made);
  assert.equal(drawn.nodes.find((n) => n.id === 'n0').y, Math.min(...drawn.nodes.map((n) => n.y)));
  assert.deepEqual(layout(made), drawn);
});

test('a line that goes back or over three rows is a stub, one over two rows is drawn', () => {
  const nodes = ['a', 'b', 'c', 'd', 'e'].map((id) => ({ id, w: 180, h: 50 }));
  const edge = (from, to) => ({ from, to, w: 60, h: 18, stubH: 20 });
  const edges = [edge('a', 'b'), edge('b', 'c'), edge('c', 'd'), edge('d', 'e'), edge('a', 'c'), edge('a', 'd'), edge('e', 'a')];
  const drawn = layout({ nodes, edges, root: 'a' });
  assert.deepEqual(drawn.stubs.map((s) => `${s.from}>${s.to}`), ['a>d', 'e>a']);
  assert.equal(drawn.nodes.find((n) => n.id === 'a').incoming.count, 1);
});
