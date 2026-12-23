// The port of the sample data against the module of the preview.
import { describe, expect, it } from 'vitest';
import { DATASETS } from '../../design/mockup/js/data.js';
import { SAMPLE_FILES, type SampleList } from '../src/demo/data.ts';

const COMPARED = 300; // records of each file

interface PreviewList {
  count: number;
  get: (index: number) => { text: string; valid: boolean };
}

function expectSameRecords(ours: SampleList, preview: PreviewList): void {
  expect(ours.count).toBe(preview.count);
  const last = ours.count - 1;
  for (const index of [...Array(COMPARED).keys(), Math.floor(last / 2), last]) {
    const { text, valid } = preview.get(index);
    expect(ours.make(index), `record ${index}`).toMatchObject({ text, valid });
  }
}

it('has the four files of the preview', () => {
  const facts = SAMPLE_FILES.map(({ dir, name, kind, sizeLabel }) => ({ dir, name, kind, sizeLabel }));
  expect(facts).toEqual(
    DATASETS.map(({ dir, name, format, sizeLabel }) => ({ dir, name, kind: format, sizeLabel })),
  );
});

describe.each(SAMPLE_FILES)('$name', ({ name, content }) => {
  const root = DATASETS.find((dataset) => dataset.name === name)?.root;
  if (!root) throw new Error(`${name} is not in the preview`);

  if (!Array.isArray(content)) {
    it('has the records of the preview', () => expectSameRecords(content, root));
    return;
  }

  it('has the members of the preview', () => {
    expect(content.map((member) => member.key)).toEqual(content.map((_, i) => root.get(i).key));
    content.forEach(({ key, value }, i) => {
      if (typeof value === 'string') expect(value).toBe(root.get(i).text);
      else {
        const list: PreviewList | null = root.child(key);
        if (!list) throw new Error(`${key} is not a list in the preview`);
        expectSameRecords(value, list);
      }
    });
  });
});

it('has broken lines, which end inside the string of `path`', () => {
  const events = SAMPLE_FILES[0]?.content as SampleList;
  const broken = Array.from({ length: 20_000 }, (_, i) => events.make(i)).filter((record) => !record.valid);
  expect(broken.length).toBeGreaterThan(0);
  for (const record of broken) {
    expect(record).toHaveProperty('reason', 'the value is not complete');
    expect(() => JSON.parse(record.text)).toThrow();
    // Nothing but the end is missing, so there is no earlier fault.
    expect(JSON.parse(`${record.text}"}`)).toHaveProperty('path');
  }
});
