// The contrast of WCAG AA in both themes, read from the style sheets. No browser.
import { readdir, readFile } from 'node:fs/promises';
import { describe, expect, it } from 'vitest';

type Color = [number, number, number];
interface Rule {
  file: string;
  /** The condition of the `@media` around it, or nothing. */
  media: string;
  selectors: string[];
  declarations: Map<string, string>;
}

const FOLDER = 'src/styles';

/** Every rule of every style sheet with the `@media` around it; the steps of `@keyframes` too. */
function rulesOf(file: string, css: string, media = ''): Rule[] {
  const bare = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const found = bare.matchAll(/@media([^{]*)\{((?:[^{}]*\{[^{}]*\})*)\s*\}|([^{};]+)\{([^{}]*)\}/g);
  return [...found].flatMap(([, condition, inner = '', selector = '', body = '']) => {
    if (condition !== undefined) return rulesOf(file, inner, condition.trim());
    const rule: Rule = {
      file,
      media,
      // A comma inside `:is()` or `:has()` does not end a selector.
      selectors: selector
        .trim()
        .split(/,(?![^(]*\))/)
        .map((one) => one.trim().replace(/\s+/g, ' ')),
      declarations: new Map(
        body
          .split(';')
          .filter((one) => one.includes(':'))
          .map((one) => [one.slice(0, one.indexOf(':')).trim(), one.slice(one.indexOf(':') + 1).trim()]),
      ),
    };
    return [rule];
  });
}

const names = (await readdir(FOLDER)).filter((name) => name.endsWith('.css'));
const sheets = await Promise.all(
  names.map(async (name) => rulesOf(name, await readFile(`${FOLDER}/${name}`, 'utf8'))),
);
const rules = sheets.flat();

/** What a selector of one file declares outside `@media`; a later rule wins. */
function declared(file: string, selector: string): Map<string, string> {
  return new Map(
    rules
      .filter((rule) => rule.file === file && !rule.media && rule.selectors.includes(selector))
      .flatMap((rule) => [...rule.declarations]),
  );
}

const THEMES = ['dark', 'light'] as const;
type Theme = (typeof THEMES)[number];

function token(theme: Theme, name: string): string {
  const value = declared('tokens.css', `:root[data-theme="${theme}"]`).get(name);
  if (value === undefined) throw new Error(`${theme} has no ${name}`);
  return value;
}

/** A token over what lies below it: `rgba()` is mixed in sRGB, as browsers do. */
function over(value: string, below: Color): Color {
  const hex = /^#([0-9a-f]{6})$/i.exec(value)?.[1];
  if (hex) return [0, 2, 4].map((at) => Number.parseInt(hex.slice(at, at + 2), 16)) as Color;
  const parts = /^rgba\(([^)]*)\)$/.exec(value)?.[1]?.split(',').map(Number);
  if (parts?.length !== 4) throw new Error(`not a color: ${value}`);
  const alpha = parts[3] as number;
  return below.map((was, at) => (parts[at] as number) * alpha + was * (1 - alpha)) as Color;
}

/** A token that stands for itself, with nothing below it. */
const solid = (theme: Theme, name: string) => over(token(theme, name), [0, 0, 0]);

function luminance(color: Color): number {
  const [r, g, b] = color.map((part) => {
    const share = part / 255;
    return share <= 0.04045 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4;
  }) as Color;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(one: Color, other: Color): number {
  const [high, low] = [luminance(one), luminance(other)].sort((a, b) => b - a) as [number, number];
  return (high + 0.05) / (low + 0.05);
}

const PLAIN = ['--bg', '--bg-raised', '--bg-float', '--bg-hover', '--bg-active', '--bg-input'];
const TEXTS = [
  ...['--text', '--text-muted', '--text-faint', '--accent', '--accent-hover', '--focus'],
  ...['--syn-key', '--syn-string', '--syn-number', '--syn-bool', '--syn-null', '--syn-punct'],
  ...['--added', '--modified', '--deleted', '--danger', '--warn'],
];

/** The pairs below `least`, as sentences: an empty list says that all pass. */
function short(least: number, pairs: [string, Color, Color][]): string[] {
  return pairs
    .filter(([, one, other]) => contrast(one, other) < least)
    .map(([what, one, other]) => `${what}: ${contrast(one, other).toFixed(2)}`);
}

it('text reaches 4.5 on every background', () => {
  const pairs = THEMES.flatMap((theme) => {
    const backgrounds: [string, Color][] = [
      ...PLAIN.map((name): [string, Color] => [name, solid(theme, name)]),
      ['a found row', over(token(theme, '--accent-soft'), solid(theme, '--bg'))],
    ];
    return [
      ...TEXTS.flatMap((text) =>
        backgrounds.map(([name, color]): [string, Color, Color] => [
          `${theme} ${text} on ${name}`,
          solid(theme, text),
          color,
        ]),
      ),
      // The words of a primary button stand on the accent.
      ...['--accent', '--accent-hover'].map((name): [string, Color, Color] => [
        `${theme} --accent-fg on ${name}`,
        solid(theme, '--accent-fg'),
        solid(theme, name),
      ]),
    ];
  });
  expect(short(4.5, pairs)).toEqual([]);
});

describe('a chosen row in a dialog has no faint text', () => {
  it('muted text passes on it', () => {
    const pairs = THEMES.flatMap((theme) =>
      ['--bg-raised', '--bg-float'].map((name): [string, Color, Color] => [
        `${theme} --text-muted on --accent-soft over ${name}`,
        solid(theme, '--text-muted'),
        over(token(theme, '--accent-soft'), solid(theme, name)),
      ]),
    );
    expect(short(4.5, pairs)).toEqual([]);
  });

  it('every row that is chosen with --accent-soft turns faint into muted', () => {
    const chosen = rules
      .filter(
        (rule) =>
          rule.declarations.get('background') === 'var(--accent-soft)' &&
          rule.selectors.some((one) => one.includes('aria-selected')),
      )
      .flatMap((rule) => rule.selectors);
    expect(chosen.length).toBeGreaterThanOrEqual(2);
    const muted = rules
      .filter((rule) => rule.declarations.get('--text-faint') === 'var(--text-muted)')
      .flatMap((rule) => rule.selectors);
    expect(chosen.filter((one) => !muted.includes(one))).toEqual([]);
  });
});

it('marked text is readable', () => {
  const pairs = THEMES.flatMap((theme) =>
    ['--bg', '--bg-hover'].map((name): [string, Color, Color] => [
      `${theme} --text on --mark-bg over ${name}`,
      solid(theme, '--text'),
      over(token(theme, '--mark-bg'), solid(theme, name)),
    ]),
  );
  expect(short(4.5, pairs)).toEqual([]);
  expect(declared('data.css', 'mark').get('color')).toBe('var(--text)');
});

it('the order of brightness stays', () => {
  for (const theme of THEMES) {
    const [text, muted, faint] = ['--text', '--text-muted', '--text-faint'].map((name) =>
      contrast(solid(theme, name), solid(theme, '--bg')),
    ) as Color;
    expect([theme, text > muted, muted > faint]).toEqual([theme, true, true]);
  }
});

it('a key in a primary button is as strong as its words', () => {
  expect(declared('layout.css', '.btn.primary kbd').get('opacity')).toBeUndefined();
});

describe('rows of a refused filter have one color', () => {
  const ROWS = ['.viewport.stale .flow', '.viewport.stale .flow :not(mark)'];

  it('every part of them is muted, but for marked text', () => {
    for (const row of ROWS)
      expect([row, declared('data.css', row).get('color')]).toEqual([row, 'var(--text-muted)']);
  });

  it('the rule stands behind the colors that it must win over', () => {
    const at = (selector: string) =>
      rules.findIndex((rule) => rule.file === 'data.css' && rule.selectors.includes(selector));
    expect(at('.viewport.stale .flow :not(mark)')).toBeGreaterThan(at('.row.current .num'));
  });

  it('neither they nor an old preview are made transparent', () => {
    const stale = rules.filter((rule) => rule.selectors.some((one) => one.includes('.stale')));
    expect(stale.filter((rule) => rule.declarations.has('opacity'))).toEqual([]);
    expect(declared('export.css', '.preview.stale').get('color')).toBe('var(--text-muted)');
  });
});
it('edges of fields and the thumb reach 3', () => {
  const pairs = THEMES.flatMap((theme) =>
    ['--border-field', '--scroll-thumb', '--scroll-thumb-hover'].flatMap((edge) =>
      ['--bg', '--bg-raised', '--bg-float'].map((name): [string, Color, Color] => {
        const below = solid(theme, name);
        return [`${theme} ${edge} on ${name}`, over(token(theme, edge), below), below];
      }),
    ),
  );
  expect(short(3, pairs)).toEqual([]);
});

it('the outline of what has the focus reaches 3', () => {
  const outlines = rules.flatMap(({ selectors, declarations }) => {
    const color = /var\((--[\w-]+)\)/.exec(declarations.get('outline') ?? '')?.[1];
    return color && selectors.some((one) => one.includes(':focus')) ? [{ selectors, color }] : [];
  });
  // That of everything, of the records and of the fields.
  expect(outlines.length).toBeGreaterThan(3);
  const pairs = outlines.flatMap(({ selectors, color }) =>
    THEMES.flatMap((theme) =>
      // Rows, the current one with it, and what lies above them.
      ['--bg', '--bg-hover', '--bg-raised', '--bg-float'].map((name): [string, Color, Color] => [
        `${theme} ${selectors} on ${name}`,
        solid(theme, color),
        solid(theme, name),
      ]),
    ),
  );
  expect(short(3, pairs)).toEqual([]);
});

it('every field has the edge that can be seen', () => {
  // What holds or is an `input` or a `textarea` with an edge of its own.
  const fields = [
    ['layers.css', '.text-input'],
    ['layout.css', '.field-search'],
    ['bar.css', '.search-field'],
    ['popup.css', '.code-lines'],
    ['export.css', '.query-lines'],
    // The JSON editor, whose box is the edge of its text area, and the field for a new name.
    ['recordeditor.css', '.editor-box'],
    ['recordeditor.css', '.new-key'],
  ] as const;
  for (const [file, selector] of fields) {
    const edge = declared(file, selector).get('border');
    expect([selector, edge]).toEqual([selector, '1px solid var(--border-field)']);
  }
});

it('a sentence for screen readers takes no room and is not seen', () => {
  expect(Object.fromEntries(declared('layout.css', '.said'))).toEqual({
    position: 'absolute',
    width: '1px',
    height: '1px',
    overflow: 'hidden',
    'clip-path': 'inset(50%)',
    'white-space': 'nowrap',
  });
});

describe('small targets are 24 pixels large', () => {
  const size = (file: string, selector: string, name: string) =>
    Number.parseFloat(declared(file, selector).get(name) ?? '0');

  it('the buttons for the depth', () => {
    // The group less its two borders is the height of a button, when it has no padding.
    expect(declared('bar.css', '.levels .seg').get('padding')).toBe('0');
    expect(size('bar.css', '.levels .seg', 'height') - 2).toBeGreaterThanOrEqual(24);
    expect(size('bar.css', '.levels .seg button', 'min-width')).toBeGreaterThanOrEqual(24);
  });

  it('the buttons of the bar and its lines', () => {
    for (const selector of ['.search-field .icon-btn', '.filter-line .icon-btn']) {
      expect(size('bar.css', selector, 'width'), selector).toBeGreaterThanOrEqual(24);
      expect(size('bar.css', selector, 'height'), selector).toBeGreaterThanOrEqual(24);
    }
    expect(size('bar.css', '.filter-text', 'height')).toBeGreaterThanOrEqual(24);
  });

  it('the parts of the folder path', () => {
    // A least width of its own lets a flex item shrink below its words, so it must not shrink.
    expect(declared('layers.css', '.browser-bar .crumbs button').get('flex')).toBe('none');
    for (const name of ['min-width', 'min-height']) {
      expect(size('layers.css', '.browser-bar .crumbs button', name)).toBeGreaterThanOrEqual(24);
    }
  });
});

/** What may be below 1, and why: nothing of it is text that is there to be read. */
const FADED: Record<string, string> = {
  'filelist.css .listed .row-button': 'hidden until hovered or focused',
  'data.css .viewport .flow.waiting': 'placeholder: rows that the next frame replaces',
  'editing.css .value-input.away': 'its row is off the screen, and it keeps the focus',
  'editing.css .edit-note.away': 'the same',
  'export.css .query-lines:has(.query-area:disabled)': 'disabled',
  'layout.css button:disabled': 'disabled',
  'layers.css from': 'the first moment of a box that fades in',
  'stages.css .stage .more': 'hidden until hovered or focused',
};

it('no text is made transparent', () => {
  const faded = rules
    .filter((rule) => {
      const opacity = rule.declarations.get('opacity');
      // What is no number, such as `var()`, counts too, and so does the filter that fades.
      const filtered = rule.declarations.get('filter')?.includes('opacity(') ?? false;
      return filtered || (opacity !== undefined && !(Number(opacity) >= 1));
    })
    .flatMap((rule) => rule.selectors.map((selector) => `${rule.file} ${selector}`));
  expect(faded.sort()).toEqual(Object.keys(FADED).sort());
});

/** Colors that are written out on purpose. */
const WRITTEN_OUT = [
  // The shade over the page behind a dialog: no text stands on it.
  'layers.css .dialog::backdrop background: rgba(0, 0, 0, 0.4)',
];

it('every colour is a token', () => {
  const written =
    /^(var\(--[\w-]+\)|color-mix\(in srgb, var\(--[\w-]+\) \d+%, transparent\)|none|transparent|inherit|currentColor)( !important)?$/;
  // Words take a color that is measured above: an edge or a line is too faint for them.
  const words = new RegExp(
    `^(var\\((${[...TEXTS, '--accent-fg'].join('|')})\\)|inherit|transparent)( !important)?$`,
  );
  const other = rules
    .filter((rule) => rule.file !== 'tokens.css')
    .flatMap((rule) =>
      ['color', 'background', 'background-color'].flatMap((name) => {
        const value = rule.declarations.get(name);
        const allowed = name === 'color' ? words : written;
        // Where the system sets the colors, its own words are the ones to use.
        const isSystem = rule.media === '(forced-colors: active)' && value === 'GrayText';
        return value === undefined || isSystem || allowed.test(value)
          ? []
          : [`${rule.file} ${rule.selectors.join(', ')} ${name}: ${value}`];
      }),
    );
  expect(other).toEqual(WRITTEN_OUT);
});

it('no later rule weakens the edge of a field', () => {
  // The last part of the selector is the element that the rule is about.
  const field =
    /(^|[\s>+~])((input|textarea|select)(?![\w-])[^\s>+~]*|[^\s>+~]*\.(text-input|field-search|query|query-lines|editor-box|new-key|value-input)(?![\w-])[^\s>+~]*)$/;
  const edge = /^border(-(top|right|bottom|left|block|inline)(-(start|end))?)?(-(color|width|style))?$/;
  // The field of a value is there only with the focus, and has its edge from the start.
  const own = ['border: 1px solid var(--focus)'];
  const allowed = ['border: 1px solid var(--border-field)', ...own].concat(
    ['--border-field', '--focus', '--danger'].map((name) => `border-color: var(${name})`),
  );
  const weak = rules.flatMap((rule) =>
    rule.selectors
      .filter((selector) => field.test(selector))
      .flatMap((selector) =>
        [...rule.declarations]
          .filter(([name, value]) => edge.test(name) && !allowed.includes(`${name}: ${value}`))
          .map(([name, value]) => `${rule.file} ${selector} ${name}: ${value}`),
      ),
  );
  expect(weak).toEqual([]);
});

it('selected text in the filter and the query is readable', () => {
  // The words of the colored copy, and `--text` of a field that shows its own.
  const colored = rules
    .filter((rule) => rule.selectors.some((one) => /\.t-[a-z]+/.test(one)))
    .flatMap((rule) => /^var\((--[\w-]+)\)$/.exec(rule.declarations.get('color') ?? '')?.[1] ?? []);
  expect(colored.length).toBeGreaterThanOrEqual(8);
  const words = [...new Set(['--text', ...colored])];
  const pairs = (['popup.css .code-area', 'export.css .query-area'] as const).flatMap((field) => {
    const [file, selector] = field.split(' ') as [string, string];
    const paint = declared(file, `${selector}::selection`).get('background') ?? '';
    const share = /^color-mix\(in srgb, var\(--accent\) (\d+)%, transparent\)$/.exec(paint)?.[1];
    if (share === undefined) throw new Error(`${field} has no selection of the accent`);
    return THEMES.flatMap((theme) => {
      // The selection is painted over the copy: it tints the words as it does what is behind them.
      const [r, g, b] = solid(theme, '--accent');
      const tint = `rgba(${r}, ${g}, ${b}, ${Number(share) / 100})`;
      const behind = over(tint, solid(theme, '--bg-input'));
      return words.map((name): [string, Color, Color] => [
        `${theme} ${name} selected in ${selector}`,
        over(tint, solid(theme, name)),
        behind,
      ]);
    });
  });
  expect(short(4.5, pairs)).toEqual([]);
});

describe('what has been changed is told by its color and by something else', () => {
  /** The rule that wins for one selector, as `color` or `background` of a token. */
  const tokenOf = (file: string, selector: string, name: string) =>
    /var\((--[\w-]+)\)/.exec(declared(file, selector).get(name) ?? '')?.[1];

  /** What is seen of a change, besides its text. */
  const SIGNS = [
    ['editing.css', '.bar.edited', 'background', '--modified'],
    ['editing.css', '.bar.inserted', 'background', '--added'],
    ['editing.css', '.bar.deleted', 'background', '--deleted'],
    ['filelist.css', '.pick .changed', 'border', '--modified'],
    ['pending.css', 'code.before', 'border-left-color', '--deleted'],
    ['pending.css', 'code.after', 'border-left-color', '--added'],
    ['bulkedit.css', '.bulk-sample code.before', 'border-left-color', '--deleted'],
    ['bulkedit.css', '.bulk-sample code.after', 'border-left-color', '--added'],
    ['editing.css', '.value-input', 'border', '--focus'],
    ['editing.css', '.value-input.invalid', 'border-color', '--danger'],
    ['editing.css', '.edit-note', 'border', '--danger'],
  ] as const;

  it('each sign reaches 3 on what is behind it', () => {
    for (const [file, selector, name, color] of SIGNS)
      expect([selector, tokenOf(file, selector, name)]).toEqual([selector, color]);
    const behind = (theme: Theme): [string, Color][] => [
      // A row, one under the pointer or that is current, the drawer, a dialog, a value in it.
      ...['--bg', '--bg-hover', '--bg-raised', '--bg-float', '--bg-input'].map((name): [string, Color] => [
        name,
        solid(theme, name),
      ]),
      ['a found row', over(token(theme, '--accent-soft'), solid(theme, '--bg'))],
    ];
    const pairs = THEMES.flatMap((theme) =>
      [...new Set(SIGNS.map(([, , , color]) => color))].flatMap((color) =>
        behind(theme).map(([name, below]): [string, Color, Color] => [
          `${theme} ${color} on ${name}`,
          solid(theme, color),
          below,
        ]),
      ),
    );
    expect(short(3, pairs)).toEqual([]);
  });

  it('what goes is struck through, in a color that can be read', () => {
    for (const [file, selector] of [
      ['editing.css', '.row.deleted .code'],
      ['pending.css', 'code.before'],
      ['bulkedit.css', '.bulk-sample code.before'],
    ] as const)
      expect([selector, declared(file, selector).get('text-decoration')]).toEqual([selector, 'line-through']);
    // The colors of the values would be other ones: every part of a deleted record has this one,
    // which reaches 4.5 on each row. Marked text keeps its own.
    for (const selector of ['.row.deleted .code', '.row.deleted .code :not(mark)'])
      expect([selector, tokenOf('editing.css', selector, 'color')]).toEqual([selector, '--text-muted']);
    expect(tokenOf('pending.css', 'code.before', 'color')).toBe('--text-muted');
  });

  it('the bars stay where the system sets the colors', () => {
    expect(declared('editing.css', '.bar').get('forced-color-adjust')).toBe('none');
    // The dot is all border, which stays by itself.
    const dot = declared('filelist.css', '.pick .changed');
    expect([dot.get('width'), dot.get('border')]).toEqual(['6px', '3px solid var(--modified)']);
    expect(dot.has('background')).toBe(false);
  });

  it('an old preview has another edge', () => {
    expect(declared('bulkedit.css', '.bulk-preview.stale code').get('border-left-style')).toBe('dashed');
  });
});

it('a button that destroys has no ground of its own', () => {
  // Red on the accent could not be read, so it is never a primary one.
  const button = declared('layout.css', '.btn.destructive');
  expect([button.get('color'), button.has('background')]).toEqual(['var(--danger)', false]);
});

it('where the system sets the colors, old rows and an old preview are still told apart', () => {
  const gray = rules
    .filter(
      (rule) => rule.media === '(forced-colors: active)' && rule.declarations.get('color') === 'GrayText',
    )
    .flatMap((rule) => rule.selectors.map((selector) => `${rule.file} ${selector}`));
  expect(gray.sort()).toEqual([
    'data.css .viewport.stale .flow',
    'data.css .viewport.stale .flow :not(mark)',
    'export.css .preview.stale',
  ]);
});

it('a choice of a dialog is 24 pixels high', () => {
  const height = declared('sessions.css', '.form .choices label').get('min-height') ?? '0';
  expect(Number.parseFloat(height)).toBeGreaterThanOrEqual(24);
});
