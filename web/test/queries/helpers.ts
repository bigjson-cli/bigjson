// What conditions mean, in JavaScript: the small functions that the generated queries call when
// Node runs them (Queries reference, 17.2). They are written from the Conditions reference, whose
// sections the comments name, and not from the demo: only then is Node a judge.

/** The step `[*]` of a path. */
export type Step = string | number | '[*]';

/** Of the record of the file. */
export interface Facts {
  record: unknown;
  raw: string;
  line: number;
  bytes: number;
}

/** For the check of the generator. Node itself runs without them. */
export interface Hooks {
  /** A part of the language was worked out. */
  used?: (part: string) => void;
  /** What the reference leaves open, or the program does otherwise than JavaScript. */
  odd?: (reason: string) => void;
  number?: (value: number) => unknown;
  cased?: (text: string) => unknown;
  parsed?: (json: string) => unknown;
  /** In place of a plain search. */
  search?: (pattern: RegExp, text: string) => boolean;
}

/** "No number" (14.1). */
const NONE = Symbol('no number');

/** More than one value (7.3). */
class Fan {
  readonly values: unknown[];
  constructor(values: unknown[]) {
    this.values = values;
  }
}

/** A date without quotes (2.5). */
class Moment {
  readonly ms: number;
  constructor(ms: number) {
    this.ms = ms;
  }
}

type Items = (value: unknown, index: number, name?: string) => unknown;

const isList = (value: unknown): value is unknown[] => Array.isArray(value);
const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !isList(value) && !(value instanceof Moment);

const DAYS = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
/** Whether a day is in its month (14.7). */
function isDay(date: string): boolean {
  const [year = 0, month = 0, day = 0] = date.split('-').map(Number);
  const isLeap = (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
  return day >= 1 && day <= (month === 2 && isLeap ? 29 : (DAYS[month - 1] ?? 0));
}

const ISO = /^(\d{4}-\d{2}-\d{2})(?:T(\d{2}:\d{2})(:\d{2}(?:\.\d+)?)?(Z|[+-]\d{2}:\d{2})?)?$/;
/** The moment that a text means, in milliseconds, or nothing (5.3). No generated text has 24:00. */
function momentOf(text: string): number | undefined {
  const [, day = '', time = '00:00', seconds = ':00', zone = 'Z'] = ISO.exec(text) ?? [];
  if (day === '' || !isDay(day)) return undefined;
  const ms = Date.parse(`${day}T${time}${seconds}${zone}`);
  return Number.isNaN(ms) ? undefined : ms;
}

/** 6.2 */
const FORMATS: Record<string, (text: string) => boolean> = {
  email: (text) => /^[^\s@"(),:;<>[\]\\]+@[A-Za-z0-9]+(?:-+[A-Za-z0-9]+)*(?:\.[A-Za-z0-9-]+)+$/.test(text),
  uuid: (text) => /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(text),
  'date-time': (text) =>
    /^\d{4}-\d\d-\d\d[Tt](?:[01]\d|2[0-3]):[0-5]\d:(?:[0-5]\d|60)(?:\.\d+)?(?:[Zz]|[+-](?:[01]\d|2[0-3]):[0-5]\d)$/.test(
      text,
    ) && isDay(text.slice(0, 10)),
  date: (text) => /^\d{4}-\d\d-\d\d$/.test(text) && isDay(text),
  ipv4: (text) =>
    /^(?:(?:0|[1-9]\d{0,2})(?:\.(?=\d)|$)){4}$/.test(text) && text.split('.').every((n) => +n < 256),
  url: (text) => /^[a-z][a-z0-9+.-]*:\/\/[^\s/?#]\S*$/i.test(text),
  int: (text) => /^[+-]?\d+$/.test(text),
  numeric: (text) => /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(text),
  json: (text) => jsonIn(text) !== undefined,
};

function jsonIn(text: string): unknown {
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return undefined;
  }
}

function typeOf(value: unknown): string {
  if (value === undefined) return 'missing';
  if (value === null) return 'null';
  if (isList(value)) return 'array';
  return typeof value;
}

/** The same type and the same value (4). */
function isSame(a: unknown, b: unknown): boolean {
  if (isList(a)) return isList(b) && a.length === b.length && a.every((item, at) => isSame(item, b[at]));
  if (isObject(a)) {
    const names = Object.keys(a);
    return (
      isObject(b) &&
      names.length === Object.keys(b).length &&
      names.every((name) => Object.hasOwn(b, name) && isSame(a[name], b[name]))
    );
  }
  return a === b;
}

const some = (value: unknown, test: (one: unknown) => boolean): boolean =>
  value instanceof Fan ? value.values.some(test) : test(value);
const each = (value: unknown, change: (one: unknown) => unknown): unknown =>
  value instanceof Fan ? new Fan(value.values.map(change)) : change(value);

/** The functions. A value that is missing is `undefined`. */
export function helpers(facts: Facts, hooks: Hooks = {}) {
  const used = (part: string) => hooks.used?.(`c ${part}`);
  const odd = (reason: string) => hooks.odd?.(reason);

  const msOf = (value: unknown): number | undefined => {
    if (value instanceof Moment) return value.ms;
    return typeof value === 'string' ? momentOf(value) : undefined;
  };
  /** 5.1 and 5.3 */
  const isEqual = (a: unknown, b: unknown): boolean => {
    if (a === undefined || b === undefined) return false;
    if (!(a instanceof Moment) && !(b instanceof Moment)) return isSame(a, b);
    const ms = msOf(a);
    return ms !== undefined && ms === msOf(b);
  };
  /** 5.2: below, at or above zero. */
  const order = (a: unknown, b: unknown): number | undefined => {
    if (a instanceof Moment || b instanceof Moment) {
      const [one, other] = [msOf(a), msOf(b)];
      return one === undefined || other === undefined ? undefined : one - other;
    }
    const areTexts = typeof a === 'string' && typeof b === 'string';
    const areNumbers = typeof a === 'number' && typeof b === 'number';
    if (!areTexts && !areNumbers) return undefined;
    return a < b ? -1 : a > b ? 1 : 0;
  };
  const COMPARE: Record<string, (a: unknown, b: unknown) => boolean> = {
    '==': isEqual,
    '!=': (a, b) => !isEqual(a, b),
    '<': (a, b) => (order(a, b) ?? 1) < 0,
    '<=': (a, b) => (order(a, b) ?? 1) <= 0,
    '>': (a, b) => (order(a, b) ?? -1) > 0,
    '>=': (a, b) => (order(a, b) ?? -1) >= 0,
  };

  const cased = (text: string) => {
    hooks.cased?.(text);
    return text;
  };
  /** 5.5 and 5.6 */
  const TEXTS: Record<string, (a: string, b: string) => boolean> = {
    contains: (a, b) => a.includes(b),
    icontains: (a, b) => cased(a).toLowerCase().includes(cased(b).toLowerCase()),
    startswith: (a, b) => a.startsWith(b),
    endswith: (a, b) => a.endsWith(b),
  };
  const finds = (pattern: RegExp, text: string) =>
    hooks.search ? hooks.search(pattern, text) : pattern.test(text);

  /** Each pair (7.3). A test on "no number" is false. */
  const pairs = (a: unknown, b: unknown, test: (one: unknown, other: unknown) => boolean): boolean =>
    some(a, (one) => some(b, (other) => note(one) && note(other) && test(one, other)));
  const note = (value: unknown): boolean => {
    if (value === NONE) used('no number');
    if (value === undefined) used('missing side');
    return value !== NONE;
  };

  /** 6 */
  const isKind = (value: unknown, kind: string): boolean => {
    if (value === undefined) return false;
    if (kind === 'integer') return Number.isInteger(value);
    if (kind === 'empty')
      return value === '' || (typeof value === 'object' && value !== null && size(value) === 0);
    if (kind === 'unique') {
      return isList(value) && value.every((a, at) => value.slice(at + 1).every((b) => !isSame(a, b)));
    }
    const format = FORMATS[kind];
    return format ? typeof value === 'string' && format(value) : typeOf(value) === kind;
  };
  const size = (value: object): number => (isList(value) ? value.length : Object.keys(value).length);

  /** 2.2 and 7.3 */
  const walk = (start: unknown, steps: readonly Step[]): unknown => {
    const [step, ...rest] = steps;
    if (step === undefined || start === NONE) return start;
    if (step === '[*]') {
      if (!isList(start)) return undefined;
      const found = start.map((item) => walk(item, rest));
      return new Fan(found.flatMap((one) => (one instanceof Fan ? one.values : [one])));
    }
    if (typeof step === 'number') return isList(start) ? walk(start.at(step), rest) : undefined;
    return isObject(start) && Object.hasOwn(start, step) ? walk(start[step], rest) : undefined;
  };
  const steps = (value: unknown, those: readonly Step[]): unknown => {
    if (those.includes('[*]')) used('[*]');
    if (those.some((step) => typeof step === 'number' && step < 0)) used('[-1]');
    if (!(value instanceof Fan)) return walk(value, those);
    const found = value.values.map((one) => walk(one, those));
    return new Fan(found.flatMap((one) => (one instanceof Fan ? one.values : [one])));
  };
  /** A value of the query, as the JSON that JavaScript writes of it. */
  const look = (value: unknown): unknown => {
    if (value === undefined || value === facts.record) return value;
    return JSON.parse(JSON.stringify(value)) as unknown;
  };

  const calculated = (value: number): unknown => {
    if (!Number.isFinite(value)) return NONE;
    hooks.number?.(value);
    return value;
  };
  /** 14.1 */
  const calculate = (sign: string, a: unknown, b: unknown): unknown => {
    if (typeof a !== 'number' || typeof b !== 'number') return NONE;
    if (sign === '+') return calculated(a + b);
    if (sign === '-') return calculated(a - b);
    if (sign === '*') return calculated(a * b);
    return calculated(sign === '/' ? a / b : a % b);
  };

  /** A function of one value: "no number" goes through it, and each value of a fan has its own. */
  const ofValue = (part: string, change: (value: unknown) => unknown) => (value: unknown) => {
    used(part);
    return each(value, (one) => (one === NONE || one instanceof Moment ? oddValue(one) : change(one)));
  };
  const oddValue = (value: unknown) => (value === NONE ? NONE : undefined);

  /** What `any`, `all`, `count` and `sum` go over (7.2 and 14.11). */
  const itemsOf = (value: unknown): { value: unknown; name?: string }[] | undefined => {
    if (value === NONE) odd('the items of no number');
    if (value instanceof Fan) return value.values.map((one) => ({ value: one }));
    if (isList(value)) return value.map((one) => ({ value: one }));
    if (!isObject(value)) return undefined;
    used('items of an object');
    return Object.entries(value).map(([name, one]) => ({ value: one, name }));
  };
  const tested = (part: string, value: unknown, test: Items) => {
    used(part);
    return itemsOf(value)?.map((item, at) => test(item.value, at, item.name) === true);
  };

  const isThere = (value: unknown): boolean => {
    if (value === NONE) odd('whether no number is there');
    return some(value, (one) => one !== undefined);
  };

  /** The text of an item in which a text alone is looked for (9). */
  const textOf = (value: unknown): string | undefined => {
    if (value === NONE) odd('the text of no number');
    return typeof value === 'string' ? value : JSON.stringify(value);
  };

  return {
    look,
    /** What a condition says. The check wants to see both answers. */
    says: (answer: boolean): boolean => {
      used(String(answer));
      return answer;
    },

    // Where a value comes from.
    item: (value: unknown, those: readonly Step[]) => {
      if (typeof those[0] === 'number' || those[0] === '[*]') used('.[0]');
      return steps(value, those);
    },
    /** `.r`, where the name `r` holds. */
    hidden: (value: unknown, those: readonly Step[]) => {
      used('.r');
      return steps(value, those);
    },
    named: (value: unknown, those: readonly Step[]) => {
      used('r.a');
      return steps(look(value), those);
    },
    record: (those: readonly Step[]) => {
      used('$record');
      return steps(facts.record, those);
    },
    inJson: (value: unknown, those: readonly Step[]) => {
      used('json().a');
      return steps(value, those);
    },
    index: (at: number) => {
      used('$index');
      return at;
    },
    /** `$index` outside of the four functions. */
    place: (at: number) => {
      used('$index of a method');
      return at;
    },
    name: (name: string | undefined) => {
      used('$name');
      return name;
    },
    line: () => {
      used('$line');
      return facts.line;
    },
    bytes: () => {
      used('$bytes');
      return facts.bytes;
    },
    raw: () => {
      used('$raw');
      return facts.raw;
    },
    valid: () => {
      used('$valid');
      return true;
    },
    /** No record of the file is a member of an object. */
    key: () => {
      used('$key');
      return undefined;
    },
    date: (text: string) => {
      used('date');
      return new Moment(momentOf(text) ?? Number.NaN);
    },

    // Tests.
    /** 10 */
    yes: (value: unknown): boolean => {
      used('a value alone');
      return some(value, (one) => one !== undefined && one !== null && one !== false && one !== NONE);
    },
    compare: (op: string, a: unknown, b: unknown): boolean => {
      used(op);
      return pairs(a, b, COMPARE[op] as (a: unknown, b: unknown) => boolean);
    },
    /** 5.4 */
    isIn: (value: unknown, list: readonly unknown[]): boolean => {
      used('in');
      return some(value, (one) => note(one) && list.some((item) => isEqual(one, item)));
    },
    isNotIn: (value: unknown, list: readonly unknown[]): boolean => {
      used('not in');
      if (value instanceof Fan && value.values.includes(NONE)) odd('no number in a fan before "not in"');
      return value !== NONE && !some(value, (one) => list.some((item) => isEqual(one, item)));
    },
    is: (value: unknown, kind: string): boolean => {
      used('is');
      return some(value, (one) => note(one) && isKind(one, kind));
    },
    isNot: (value: unknown, kind: string): boolean => {
      used('is not');
      return some(value, (one) => note(one) && !isKind(one, kind));
    },
    word: (op: string, a: unknown, b: unknown): boolean => {
      used(op);
      return pairs(a, b, (one, other) => {
        if (op === 'contains' && isList(one)) return one.some((item) => isEqual(item, other));
        return typeof one === 'string' && typeof other === 'string' && (TEXTS[op]?.(one, other) ?? false);
      });
    },
    matches: (value: unknown, pattern: RegExp): boolean => {
      used('matches');
      return some(value, (one) => note(one) && typeof one === 'string' && finds(pattern, one));
    },
    /** A text or a pattern alone, in the record. */
    inRecord: (wanted: string | RegExp): boolean => {
      used(typeof wanted === 'string' ? '"text"' : '/pattern/');
      return typeof wanted === 'string' ? facts.raw.includes(wanted) : finds(wanted, facts.raw);
    },
    /** The same in an item. */
    inItem: (value: unknown, wanted: string | RegExp): boolean => {
      used(typeof wanted === 'string' ? '"text" in an item' : '/pattern/');
      const text = textOf(value);
      if (text === undefined) return false;
      return typeof wanted === 'string' ? text.includes(wanted) : finds(wanted, text);
    },
    not: (value: boolean): boolean => {
      used('not');
      return !value;
    },
    and: (...tests: (() => boolean)[]): boolean => {
      used('and');
      return tests.every((test) => test());
    },
    or: (...tests: (() => boolean)[]): boolean => {
      used('or');
      return tests.some((test) => test());
    },

    // Functions (7.2, 14.12 and 14.13).
    exists: (value: unknown): boolean => {
      used('exists');
      return isThere(value);
    },
    missing: (value: unknown): boolean => {
      used('missing');
      return !isThere(value);
    },
    len: ofValue('len', (value) => {
      if (typeof value === 'string') return Array.from(value).length;
      return typeof value === 'object' && value !== null ? size(value) : undefined;
    }),
    type: ofValue('type', typeOf),
    lower: ofValue('lower', (value) => (typeof value === 'string' ? cased(value).toLowerCase() : undefined)),
    upper: ofValue('upper', (value) => (typeof value === 'string' ? cased(value).toUpperCase() : undefined)),
    any: (value: unknown, test: Items) => tested('any', value, test)?.includes(true) ?? false,
    all: (value: unknown, test: Items) => !(tested('all', value, test)?.includes(false) ?? true),
    count: (value: unknown, test: Items) => tested('count', value, test)?.filter((passes) => passes).length,
    sum: (value: unknown, of: Items) => {
      used('sum');
      if (value === NONE) return NONE;
      return itemsOf(value)
        ?.map((item, at) => of(item.value, at, item.name))
        .flatMap((one) => (one instanceof Fan ? one.values : [one]))
        .reduce((total, one) => (total === NONE ? NONE : calculate('+', total, one)), 0);
    },
    number: ofValue('number', (value) => {
      if (typeof value === 'number') return value;
      if (typeof value === 'boolean') return value ? 1 : 0;
      const digits = typeof value === 'string' ? value.trim() : '';
      if (!FORMATS.numeric?.(digits) || !Number.isFinite(Number(digits))) return undefined;
      return calculated(Number(digits));
    }),
    text: ofValue('text', (value) => {
      if (value === undefined || typeof value === 'string') return value;
      return typeof value === 'object' ? JSON.stringify(value) : String(value);
    }),
    json: ofValue('json', (value) => {
      if (typeof value !== 'string') return undefined;
      const found = jsonIn(value);
      if (found !== undefined) hooks.parsed?.(value);
      return found;
    }),

    // Calculations.
    calculate: (sign: string, a: unknown, b: unknown): unknown => {
      used(sign);
      if (a instanceof Fan && b instanceof Fan) odd('the order of the pairs of two fans');
      return each(a, (one) => each(b, (other) => calculate(sign, one, other)));
    },
    minus: (value: unknown): unknown => {
      used('-x');
      return each(value, (one) => (typeof one === 'number' ? -one : NONE));
    },
  };
}
