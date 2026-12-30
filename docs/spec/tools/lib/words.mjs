// Words of the product in a flow: written as `@<area>.<id>`, shown as the catalogue has them.

/** Kinds of texts that are pieces of sentences, or are only read out: no flow quotes them. */
const NO_QUOTE = new Set(['reader', 'part', 'reason']);

export const idOf = (value) => (typeof value === 'string' && value.startsWith('@') ? value.slice(1) : null);

/** The words that are shown for a value of a flow. */
export function words(facts, value) {
  const id = idOf(value);
  return id === null ? value : (facts.texts.get(id)?.forms[0] ?? id);
}

/** A flow with the words of the catalogue in the places of their ids. */
export function worded(flow, facts) {
  const inPlace = (entry, keys) =>
    Object.fromEntries(Object.entries(entry).map(([key, value]) => [key, keys.includes(key) ? words(facts, value) : value]));
  return {
    ...inPlace(flow, ['name']),
    nodes: flow.nodes.map((node) => inPlace(node, ['name', 'detail'])),
    edges: flow.edges.map((edge) => inPlace(edge, ['label'])),
  };
}

/**
 * The ids under which a value that is written plain has to stand, or none. Two words or more
 * that are a text of the product; one word only as the label of an edge that is the word of a
 * button.
 */
export function quotes(facts, value, isEdge) {
  if (typeof value !== 'string') return [];
  const single = !/\s/.test(value.trim());
  if (single && !isEdge) return [];
  return [...facts.texts]
    .filter(([, text]) => text.forms.includes(value) && !NO_QUOTE.has(text.kind) && (!single || text.kind === 'action'))
    .map(([id]) => id);
}
