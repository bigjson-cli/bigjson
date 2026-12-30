// The help of the filter popup, under `Syntax`: every operator with a usage, a record that
// matches it and one that does not.

export interface HelpLine {
  readonly op: string;
  readonly usage: string;
  readonly yes: readonly string[];
  readonly no: readonly string[];
  /** More words by which the search finds the line. */
  readonly other: string;
}

export interface HelpGroup {
  readonly lines: readonly HelpLine[];
}

// not a text: the syntax of the filter language, records, and words of the search
export const SYNTAX: readonly HelpGroup[] = [
  {
    lines: [
      {
        op: '==',
        usage: 'level == "error"',
        yes: ['{"level": "error"}'],
        no: ['{"level": "Error"}'],
        other: 'equal same = is',
      },
      {
        op: '!=',
        usage: 'status != 200',
        yes: ['{"status": 404}', '{"level": "info"}'],
        no: ['{"status": 200}'],
        other: 'unequal different not',
      },
      {
        op: '>',
        usage: 'latency_ms > 500',
        yes: ['{"latency_ms": 812}'],
        no: ['{"latency_ms": 500}', '{"latency_ms": "812"}'],
        other: 'greater more above',
      },
      {
        op: '>=',
        usage: 'status >= 500',
        yes: ['{"status": 500}'],
        no: ['{"status": 499}'],
        other: 'greater more least',
      },
      {
        op: '<',
        usage: 'latency_ms < 100',
        yes: ['{"latency_ms": 12}'],
        no: ['{"latency_ms": 100}'],
        other: 'less below under',
      },
      { op: '<=', usage: 'qty <= 3', yes: ['{"qty": 3}'], no: ['{"qty": 4}'], other: 'less most' },
      {
        op: 'in',
        usage: 'status in [500, 502, 503]',
        yes: ['{"status": 502}'],
        no: ['{"status": 404}'],
        other: 'list set any of',
      },
      {
        op: 'not in',
        usage: 'service not in ["auth", "search"]',
        yes: ['{"service": "billing"}', '{"level": "info"}'],
        no: ['{"service": "auth"}'],
        other: 'list set exclude',
      },
    ],
  },
  {
    lines: [
      {
        op: 'contains',
        usage: 'msg contains "timed out"',
        yes: ['{"msg": "request timed out"}'],
        no: ['{"msg": "request Timed Out"}'],
        other: 'includes substring search part',
      },
      {
        op: 'icontains',
        usage: 'msg icontains "timed out"',
        yes: ['{"msg": "request Timed Out"}'],
        no: ['{"msg": "request completed"}'],
        other: 'ignore case insensitive contains',
      },
      {
        op: 'startswith',
        usage: 'path startswith "/v1/orders"',
        yes: ['{"path": "/v1/orders/10592"}'],
        no: ['{"path": "/v2/orders"}'],
        other: 'prefix start',
      },
      {
        op: 'endswith',
        usage: 'file endswith ".json"',
        yes: ['{"file": "orders.json"}'],
        no: ['{"file": "orders.csv"}'],
        other: 'suffix end',
      },
      {
        op: 'matches',
        usage: 'msg matches /time(d)? ?out/i',
        yes: ['{"msg": "Timeout after 30 s"}'],
        no: ['{"msg": "out of time"}'],
        other: 'regex regular expression',
      },
      {
        op: '"…"',
        usage: '"connection reset"',
        yes: ['{"error": {"message": "connection reset"}}'],
        no: ['{"error": {"message": "refused"}}'],
        other: 'full text search everywhere quotes',
      },
      {
        op: 'lower()',
        usage: 'lower(name) == "ann"',
        yes: ['{"name": "Ann"}', '{"name": "ANN"}'],
        no: ['{"name": "Anna"}'],
        other: 'case',
      },
      {
        op: 'upper()',
        usage: 'upper(code) == "EU"',
        yes: ['{"code": "eu"}'],
        no: ['{"code": "us"}'],
        other: 'case',
      },
    ],
  },
  {
    lines: [
      {
        op: '2026-12-15',
        usage: 'ts >= 2026-12-15 and ts < 2026-12-16',
        yes: ['{"ts": "2026-12-15T21:10:00Z"}'],
        no: ['{"ts": "2026-12-16T00:00:00Z"}'],
        other: 'date time today between range since after before',
      },
      {
        op: '2026-12-15T09:00Z',
        usage: 'ts < 2026-12-15T09:00Z',
        yes: ['{"ts": "2026-12-15T08:59:59Z"}'],
        no: ['{"ts": "2026-12-15T09:00:00Z"}'],
        other: 'date hour minute until before after zone',
      },
    ],
  },
  {
    lines: [
      {
        op: 'missing()',
        usage: 'missing(trace_id)',
        yes: ['{"level": "info"}'],
        no: ['{"trace_id": "a229"}', '{"trace_id": null}'],
        other: 'absent undefined without empty',
      },
      {
        op: 'exists()',
        usage: 'exists(trace_id)',
        yes: ['{"trace_id": "a229"}', '{"trace_id": null}'],
        no: ['{"level": "info"}'],
        other: 'present has',
      },
      {
        op: 'null',
        usage: 'user.plan == null',
        yes: ['{"user": {"plan": null}}'],
        no: ['{"user": {}}'],
        other: 'empty nothing none',
      },
      {
        op: 'is',
        usage: 'user.email is email',
        yes: ['{"user": {"email": "mai@example.com"}}'],
        no: ['{"user": {"email": "mai"}}'],
        other: 'type kind format valid string number uuid url',
      },
      {
        op: 'is not',
        usage: 'latency_ms is not number',
        yes: ['{"latency_ms": "812"}', '{"level": "info"}'],
        no: ['{"latency_ms": 812}'],
        other: 'type kind format invalid wrong',
      },
      {
        op: 'type()',
        usage: 'type(tags) == "array"',
        yes: ['{"tags": ["eu"]}'],
        no: ['{"tags": "eu"}'],
        other: 'kind',
      },
    ],
  },
  {
    lines: [
      {
        op: 'contains',
        usage: 'tags contains "beta"',
        yes: ['{"tags": ["beta", "eu"]}'],
        no: ['{"tags": ["eu"]}'],
        other: 'array includes item element',
      },
      {
        op: '[*]',
        usage: 'items[*].price > 100',
        yes: ['{"items": [{"price": 20}, {"price": 349}]}'],
        no: ['{"items": [{"price": 20}]}'],
        other: 'array any some every element each',
      },
      {
        op: '[0]',
        usage: 'tags[0] == "beta"',
        yes: ['{"tags": ["beta", "eu"]}'],
        no: ['{"tags": ["eu", "beta"]}'],
        other: 'array first last index position element',
      },
      {
        op: 'any()',
        usage: 'any(items, price > 100 and qty >= 2)',
        yes: ['{"items": [{"price": 349, "qty": 2}]}'],
        no: ['{"items": [{"price": 349, "qty": 1}, {"price": 5, "qty": 2}]}'],
        other: 'array some element both',
      },
      {
        op: 'all()',
        usage: 'all(items, price > 0)',
        yes: ['{"items": [{"price": 5}, {"price": 9}]}'],
        no: ['{"items": [{"price": 5}, {"price": 0}]}'],
        other: 'array each element',
      },
      {
        op: 'count()',
        usage: 'count(items, qty > 1) >= 2',
        yes: ['{"items": [{"qty": 2}, {"qty": 3}]}'],
        no: ['{"items": [{"qty": 2}, {"qty": 1}]}'],
        other: 'array number element',
      },
      {
        op: 'len()',
        usage: 'len(tags) == 0',
        yes: ['{"tags": []}'],
        no: ['{"tags": ["eu"]}'],
        other: 'array length size empty characters',
      },
    ],
  },
  {
    lines: [
      {
        op: 'and',
        usage: 'level == "error" and status >= 500',
        yes: ['{"level": "error", "status": 502}'],
        no: ['{"level": "error", "status": 404}'],
        other: '&&',
      },
      {
        op: 'or',
        usage: 'level == "warn" or level == "error"',
        yes: ['{"level": "warn"}'],
        no: ['{"level": "info"}'],
        other: '|| either',
      },
      {
        op: 'not',
        usage: 'not (level == "info")',
        yes: ['{"level": "warn"}'],
        no: ['{"level": "info"}'],
        other: '! negate',
      },
      {
        op: '( )',
        usage: '(status >= 500 or latency_ms > 5000) and service == "api"',
        yes: ['{"status": 200, "latency_ms": 6120, "service": "api"}'],
        no: ['{"status": 502, "service": "auth"}'],
        other: 'parentheses brackets group',
      },
    ],
  },
  {
    lines: [
      {
        op: '+ - * / %',
        usage: 'end_ms - start_ms > 1000',
        yes: ['{"start_ms": 100, "end_ms": 1900}'],
        no: ['{"start_ms": 100, "end_ms": 400}'],
        other: 'math plus minus times divide modulo difference',
      },
      {
        op: 'sum()',
        usage: 'sum(items, price * qty) > 200',
        yes: ['{"items": [{"price": 89, "qty": 3}]}'],
        no: ['{"items": [{"price": 89, "qty": 1}]}'],
        other: 'total array',
      },
      {
        op: 'number()',
        usage: 'number(amount) > 100',
        yes: ['{"amount": "250"}'],
        no: ['{"amount": "12"}'],
        other: 'convert parse',
      },
      {
        op: 'text()',
        usage: 'text(id) startswith "10"',
        yes: ['{"id": 1059}'],
        no: ['{"id": 2059}'],
        other: 'convert string',
      },
      {
        op: 'json()',
        usage: 'json(payload).status == 500',
        yes: ['{"payload": "{\\"status\\": 500}"}'],
        no: ['{"payload": "{\\"status\\": 200}"}'],
        other: 'parse nested escaped',
      },
    ],
  },
  {
    lines: [
      { op: '$line', usage: '$line > 1000', yes: [], no: [], other: 'position row index' },
      { op: '$bytes', usage: '$bytes > 900', yes: [], no: [], other: 'large big length' },
      {
        op: '$valid',
        usage: '$valid == false',
        yes: ['{"level": "info", '],
        no: ['{"level": "info"}'],
        other: 'broken invalid error syntax',
      },
      {
        op: '$raw',
        usage: '$raw contains "retry"',
        yes: ['{"msg": "retry 2"}'],
        no: ['{"msg": "done"}'],
        other: 'source',
      },
      {
        op: '$record',
        usage: 'any(items, owner == $record.user)',
        yes: ['{"user": "ann", "items": [{"owner": "ann"}]}'],
        no: ['{"user": "ann", "items": [{"owner": "ben"}]}'],
        other: 'outer parent root',
      },
    ],
  },
];

/** The room around the card, and between it and what it is beside. */
const MARGIN = 8;
const GAP = 4;
/** Below this width the card does not stand left of the list, but at the line. */
const NARROW = 720;

interface Box {
  readonly left: number;
  readonly right: number;
  readonly top: number;
  readonly bottom: number;
  readonly width: number;
}

/**
 * Where the card of a line stands: left of the list, else at the right end of the line when it
 * is wide, else below it or above it. It does not leave the window.
 */
export function cardPlace(
  line: Box,
  list: Box,
  size: { width: number; height: number },
  window: { width: number; height: number },
): { left: number; top: number } {
  const { width, height } = size;
  const isLeft = list.left - width - MARGIN >= MARGIN && window.width > NARROW;
  const isRight = !isLeft && list.width >= width + 260;
  let left = line.left;
  if (isLeft) left = list.left - width - MARGIN;
  else if (isRight) left = list.right - width - 24;
  const below = line.bottom + GAP;
  let top = line.top - MARGIN;
  if (!isLeft && !isRight) top = below + height <= window.height - MARGIN ? below : line.top - height - GAP;
  const clamp = (value: number, room: number) => Math.max(MARGIN, Math.min(value, room - MARGIN));
  return { left: clamp(left, window.width - width), top: clamp(top, window.height - height) };
}
