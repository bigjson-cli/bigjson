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
  for (let i = 1; i < size; i++) edges.push({ from: `n${next(i)}`, to: `n${i}`, w: 60 + next(80), h: 18 });
  for (let i = 0; i < extra; i++) edges.push({ from: `n${next(size)}`, to: `n${next(size)}`, w: 60 + next(80), h: 18 });
  return { nodes, edges, root: 'n0' };
}

const overlap = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/** Whether a straight piece of a line runs through the inside of a box. */
function through([x1, y1], [x2, y2], box) {
  const inner = { x: box.x + 0.5, y: box.y + 0.5, w: box.w - 1, h: box.h - 1 };
  const piece = { x: Math.min(x1, x2), y: Math.min(y1, y2), w: Math.abs(x2 - x1) || 0.001, h: Math.abs(y2 - y1) || 0.001 };
  return overlap(inner, piece);
}

for (const [size, extra, seed] of [[5, 3, 1], [30, 0, 2], [30, 14, 3], [30, 25, 4], [18, 30, 5]]) {
  test(`no line runs through a box, no label lies on another: ${size} nodes, ${extra} more edges`, () => {
    const made = graph(size, extra, seed);
    const drawn = layout(made);
    assert.equal(drawn.nodes.length, size);
    assert.equal(drawn.edges.length, made.edges.length);
    const labels = drawn.edges.map((e) => e.label);
    const boxes = [...drawn.nodes, ...labels];
    boxes.forEach((one, i) => {
      assert.ok(one.x >= 0 && one.y >= 0 && one.x + one.w <= drawn.width && one.y + one.h <= drawn.height, 'inside of the drawing');
      for (const other of boxes.slice(i + 1)) assert.ok(!overlap(one, other), 'two boxes overlap');
    });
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
      const at = (id) => drawn.nodes.find((n) => n.id === id);
      for (const [point, node] of [[edge.points[0], at(edge.from)], [edge.points.at(-1), at(edge.to)]]) {
        assert.ok(point[0] >= node.x && point[0] <= node.x + node.w, 'ends beside its node');
        assert.ok(point[1] >= node.y - 0.5 && point[1] <= node.y + node.h + 0.5, 'ends above or below its node');
      }
    }
  });
}

test('the root stands at the top, and the same data gives the same drawing', () => {
  const made = graph(30, 20, 7);
  const drawn = layout(made);
  assert.equal(drawn.nodes.find((n) => n.id === 'n0').y, Math.min(...drawn.nodes.map((n) => n.y)));
  assert.deepEqual(layout(made), drawn);
});
