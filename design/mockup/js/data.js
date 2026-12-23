// Synthetic sample files. Every record is a pure function of its index, so a
// "412 GB" file costs nothing to open and any record can be produced on demand.
import { Rec } from './record.js';

// ---------------------------------------------------------------- randomness

let state = 0;

/** mulberry32 step, uniform in [0, 1). */
function rnd() {
  state = (state + 0x6d2b79f5) | 0;
  let t = Math.imul(state ^ (state >>> 15), 1 | state);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}

function seed(index, salt) {
  let h = Math.imul(index ^ salt, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 16), 0x85ebca6b);
  state = h ^ (h >>> 13);
}

/** Runs `make` on its own random stream, leaving the current one untouched. */
function withSeed(index, salt, make) {
  const saved = state;
  seed(index, salt);
  const result = make(index);
  state = saved;
  return result;
}

const int = (min, max) => min + Math.floor(rnd() * (max - min + 1));
const pick = (list) => list[Math.floor(rnd() * list.length)];
const chance = (share) => rnd() < share;
const money = (value) => Math.round(value * 100) / 100;

/** Picks from [[value, weight], …]; the weights add up to 1. */
function weighted(table) {
  let r = rnd();
  for (const [value, weight] of table) {
    if ((r -= weight) < 0) return value;
  }
  return table[0][0];
}

function hex(length) {
  let out = '';
  while (out.length < length) out += Math.floor(rnd() * 4294967296).toString(16).padStart(8, '0');
  return out.slice(0, length);
}

function uuid() {
  const h = hex(32);
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-4${h.slice(13, 16)}-${pick('89ab')}${h.slice(17, 20)}-${h.slice(20)}`;
}

/** Log-normal value: right-skewed like real latencies. */
function skewed(median, sigma, max) {
  const z = Math.sqrt(-2 * Math.log(1 - rnd())) * Math.cos(2 * Math.PI * rnd());
  return Math.min(max, Math.max(1, Math.round(median * Math.exp(sigma * z))));
}

// ---------------------------------------------------------------- vocabulary

const PEOPLE = [
  ['Mai Tran', 'mai.tran'], ['Lucía Fernández', 'lucia.fernandez'], ['Jonas Weber', 'jonas.weber'],
  ['Aisha Bello', 'aisha.bello'], ['Kenji Watanabe', 'kenji.watanabe'], ['Priya Nair', 'priya.nair'],
  ['Søren Holm', 'soren.holm'], ['Chloé Martin', 'chloe.martin'], ['Oleksandr Kovalenko', 'o.kovalenko'],
  ['Fatima Zahra', 'fatima.zahra'], ['Diego Ramos', 'diego.ramos'], ['Hannah Cohen', 'hannah.cohen'],
  ['Nguyễn Minh Anh', 'minhanh.nguyen'], ['Tomás Silva', 'tomas.silva'], ['Ingrid Larsen', 'ingrid.larsen'],
  ['Yusuf Demir', 'yusuf.demir'], ['Wei Zhang', 'wei.zhang'], ['Amelia Clarke', 'amelia.clarke'],
  ['Kwame Mensah', 'kwame.mensah'], ['Zofia Nowak', 'zofia.nowak'], ['Ravi Patel', 'ravi.patel'],
  ['Elena Popescu', 'elena.popescu'], ['Matteo Ricci', 'matteo.ricci'], ['Noor Haddad', 'noor.haddad'],
];
const MAIL_HOSTS = ['example.com', 'example.org', 'mail.example.net', 'shop.example'];
const TAGS = ['checkout', 'mobile', 'web', 'beta', 'promo', 'retry', 'cached', 'eu', 'apac', 'internal'];
const SKUS = ['TS-0142', 'MUG-0031', 'BAG-2210', 'CAP-0077', 'LMP-1903', 'NBK-0450', 'SOX-0018', 'CHR-3301', 'USB-0911', 'PEN-0006'];
const PRODUCTS = ['Linen shirt', 'Stoneware mug', 'Canvas backpack', 'Wool cap', 'Desk lamp', 'Dotted notebook', 'Merino socks', 'Oak chair', 'USB-C cable', 'Gel pen'];
const PRICES = [29.9, 14.5, 89, 24, 64.95, 12.8, 16, 349, 9.99, 2.4];
const PLACES = [
  ['Hà Nội', 'VN', '100000'], ['Berlin', 'DE', '10115'], ['São Paulo', 'BR', '01310-100'], ['Lyon', 'FR', '69002'],
  ['Osaka', 'JP', '530-0001'], ['Lagos', 'NG', '101241'], ['Austin', 'US', '78701'], ['Leeds', 'GB', 'LS1 4DY'],
  ['Kraków', 'PL', '31-008'], ['Pune', 'IN', '411001'], ['Bergen', 'NO', '5003'], ['Toronto', 'CA', 'M5V 2T6'],
];
const ERRORS = [
  ['ECONNRESET', 'connection reset by peer'], ['ETIMEDOUT', 'upstream timed out'], ['DB_DEADLOCK', 'deadlock detected'],
  ['EPOOL', 'connection pool exhausted'], ['PAYMENT_DECLINED', 'payment provider returned 502'],
];
const INFO_MESSAGES = [['request completed', 0.72], ['cache hit', 0.12], ['session refreshed', 0.09], ['job finished', 0.07]];
const WARN_MESSAGES = ['slow query on orders', 'rate limit nearly reached', 'timed out waiting for lock, retrying', 'deprecated client version', 'retrying upstream call'];
const NOTES = [
  'Leave with the neighbour at number 12 if nobody answers.', 'Gift: please do not include the invoice.',
  'Customer asked to combine this with the previous order.', 'Call before delivery, the bell is broken.',
  'Address checked by phone.', 'Second delivery attempt after the first one failed.',
  'Refund the shipping cost if this arrives after the weekend.', 'Fragile items, pack separately.',
];

// ------------------------------------------------------------------- events

const EVENT_COUNT = 1_000_000;
const EVENT_START = Date.UTC(2026, 11, 1);
const EVENT_STEP = 2600; // ms; the jitter stays below it, so ts never goes back

const LEVELS = [['info', 0.914], ['warn', 0.054], ['error', 0.031], ['debug', 0.001]];
const OK_STATUS = [[200, 0.83], [201, 0.07], [204, 0.05], [301, 0.02], [404, 0.03]];
const WARN_STATUS = [[200, 0.3], [429, 0.25], [404, 0.15], [400, 0.12], [401, 0.1], [403, 0.08]];
const ERROR_STATUS = [[500, 0.5], [502, 0.27], [503, 0.23]];

const ROUTES = {
  api: [() => `/v1/products/${int(1, 9999)}`, () => '/v1/cart', () => '/v1/users/me', () => `/v1/categories/${pick(['home', 'desk', 'wear', 'gifts'])}`],
  auth: [() => '/v1/login', () => '/v1/logout', () => '/oauth/token', () => '/v1/sessions/refresh'],
  billing: [() => `/v1/invoices/${int(1000, 99999)}`, () => '/v1/payments', () => `/v1/refunds/${int(100, 9999)}`],
  search: [() => `/v1/search?q=${pick(['lamp', 'wool+cap', 'usb-c', 'mug', 'chair'])}`, () => '/v1/suggest'],
  worker: [() => '/jobs/send-receipt', () => '/jobs/resize-image', () => '/jobs/reindex'],
};

function eventUser() {
  const user = withSeed(int(0, 19999), 0x5bd1e995, (n) => ({
    id: uuid(),
    email: `${pick(PEOPLE)[1]}${n % 5 ? n % 97 : ''}@${pick(MAIL_HOSTS)}`,
    plan: weighted([['free', 0.55], ['pro', 0.27], ['team', 0.1], [null, 0.08]]),
  }));
  if (chance(0.012)) delete user.id;
  if (chance(0.004)) user.email = pick(['n/a', 'bob@', '']);
  return user;
}

function eventTags() {
  const count = weighted([[0, 0.22], [1, 0.3], [2, 0.28], [3, 0.14], [4, 0.06]]);
  const start = int(0, TAGS.length - 1);
  const step = pick([1, 3, 7]); // coprime with 10, so tags never repeat
  return Array.from({ length: count }, (_, i) => TAGS[(start + i * step) % TAGS.length]);
}

function eventItems() {
  return Array.from({ length: int(1, 5) }, () => {
    const n = int(0, SKUS.length - 1);
    return { sku: SKUS[n], qty: weighted([[1, 0.7], [2, 0.2], [3, 0.07], [6, 0.03]]), price: PRICES[n] };
  });
}

function makeEvent(index) {
  seed(index, 0x1f83d9ab);
  const level = weighted(LEVELS);
  const isOrder = chance(0.1);
  const service = isOrder ? pick(['api', 'billing']) : weighted([['api', 0.46], ['auth', 0.19], ['search', 0.17], ['worker', 0.1], ['billing', 0.08]]);
  const latency = level === 'error' ? skewed(900, 1.2, 30000) : skewed(37, 1.75, 30000);
  const record = {
    ts: new Date(EVENT_START + index * EVENT_STEP + Math.floor(rnd() * EVENT_STEP)).toISOString(),
    level,
    service,
    method: weighted([['GET', 0.68], ['POST', 0.22], ['PUT', 0.06], ['DELETE', 0.04]]),
    path: isOrder ? `/v1/orders/${int(1000, 99999)}` : pick(ROUTES[service])(),
    status: weighted(level === 'error' ? ERROR_STATUS : level === 'warn' ? WARN_STATUS : OK_STATUS),
    latency_ms: chance(0.003) ? String(latency) : latency,
    bytes: skewed(1900, 0.9, 900000),
    user: eventUser(),
  };
  if (!chance(0.17)) record.trace_id = hex(16);
  record.tags = eventTags();
  if (isOrder) record.items = eventItems();
  if (level === 'error') {
    const [code, message] = pick(ERRORS);
    record.error = { code, message };
    record.msg = `request failed: ${message}`;
  } else {
    record.msg = level === 'warn' ? pick(WARN_MESSAGES) : weighted(INFO_MESSAGES);
  }
  if (!chance(0.0005)) return new Rec(record);
  const text = JSON.stringify(record);
  const cut = text.indexOf('"path":"') + 10 + int(0, 4); // inside the path string
  return new Rec(undefined, { valid: false, text: text.slice(0, cut) });
}

// ------------------------------------------------------------------- orders

const ORDER_COUNT = 250_000;

function makeOrder(index) {
  seed(index, 0x3c6ef372);
  const [city, country, zip] = pick(PLACES);
  const lines = Array.from({ length: int(1, 4) }, () => {
    const n = int(0, SKUS.length - 1);
    return { sku: SKUS[n], name: PRODUCTS[n], qty: int(1, 3), unit_price: PRICES[n] };
  });
  let notes = chance(0.14) ? pick(NOTES) : null;
  if (chance(0.004)) notes = Array.from({ length: int(20, 240) }, () => pick(NOTES)).join(' ');
  return new Rec({
    id: 700000 + index,
    created_at: new Date(Date.UTC(2026, 0, 1) + index * 122_000 + int(0, 121_000)).toISOString(),
    customer: { id: int(1, 48210), name: pick(PEOPLE)[0], country },
    status: weighted([['shipped', 0.62], ['paid', 0.27], ['cancelled', 0.07], ['refunded', 0.04]]),
    total: money(lines.reduce((sum, line) => sum + line.qty * line.unit_price, 0)),
    currency: 'USD',
    lines,
    shipping: { method: weighted([['standard', 0.7], ['express', 0.24], ['pickup', 0.06]]), address: { city, country, zip } },
    notes,
  });
}

// -------------------------------------------------------------------- users

function makeUser(index) {
  seed(index, 0x510e527f);
  const [name, slug] = pick(PEOPLE);
  const created = Date.UTC(2022, 0, 1) + index * 3_200_000 + int(0, 3_000_000);
  const record = {
    id: index + 1,
    name,
    email: `${slug}${index}@${pick(MAIL_HOSTS)}`,
    country: pick(PLACES)[1],
    created_at: new Date(created).toISOString(),
    last_seen: chance(0.11) ? null : new Date(created + Math.floor(rnd() * (Date.UTC(2026, 11, 20) - created))).toISOString(),
    logins: chance(0.06) ? 0 : skewed(24, 1.3, 9000),
    flags: { beta: chance(0.08), newsletter: chance(0.41) },
  };
  if (!chance(0.6)) record.referrer = pick(['google', 'newsletter', 'friend', 'instagram', 'partner']);
  return new Rec(record);
}

// -------------------------------------------------------------- clickstream

const CLICK_COUNT = 1_200_000_000;
const CLICK_STEP = 26; // ms between events, which spreads them over 2026

function makeClick(index) {
  seed(index, 0x2b3e6c1f);
  const event = weighted([['view', 0.55], ['scroll', 0.27], ['click', 0.172], ['purchase', 0.008]]);
  return new Rec({
    ts: new Date(Date.UTC(2026, 0, 1) + index * CLICK_STEP + int(0, CLICK_STEP - 1)).toISOString(),
    session: hex(12),
    user_id: chance(0.38) ? null : int(1, 48210),
    event,
    url: event === 'purchase' ? '/checkout/done' : pick(['/', '/p/desk-lamp', '/p/oak-chair', '/c/home', '/cart', '/search?q=mug', '/p/wool-cap', '/help/returns']),
    x: int(0, 1919),
    y: int(0, 1079),
    ms: skewed(1400, 1, 600000),
  });
}

// ---------------------------------------------------------------- containers

/**
 * What the view can show as rows: a list of records (a JSONL file, an array),
 * or the members of an object, which is not a list and cannot be filtered.
 */
function container(path, count, get, members = null) {
  return { path, count, get, isObject: Boolean(members), child: (key) => members?.[key] ?? null };
}

function ordersRoot() {
  const orders = container('orders', ORDER_COUNT, makeOrder);
  const members = [
    new Rec('2026-12-20T02:15:00Z', { key: 'generated_at' }),
    new Rec({ source: 'shop-db', currency: 'USD', count: ORDER_COUNT, schema_version: 3 }, { key: 'meta' }),
    new Rec([], { key: 'orders', text: '[…]', lazy: { count: ORDER_COUNT, childKey: 'orders' } }),
  ];
  return container('', members.length, (i) => members[i], { orders });
}

export const DATASETS = [
  { id: 'events', name: 'events-2026-12.jsonl', dir: '/var/log/shop/', format: 'jsonl', sizeLabel: '560 MB', records: EVENT_COUNT, root: container('', EVENT_COUNT, makeEvent) },
  { id: 'orders', name: 'orders.json', dir: '/data/exports/', format: 'json', sizeLabel: '312 MB', records: ORDER_COUNT, root: ordersRoot() },
  { id: 'users', name: 'users.jsonl', dir: '/data/exports/', format: 'jsonl', sizeLabel: '19 MB', records: 48_210, root: container('', 48_210, makeUser) },
  { id: 'clickstream', name: 'clickstream-2026.jsonl', dir: '/mnt/archive/', format: 'jsonl', sizeLabel: '412 GB', records: CLICK_COUNT, root: container('', CLICK_COUNT, makeClick) },
];

export const datasetById = (id) => DATASETS.find((dataset) => dataset.id === id);

/** The container at a path: '' is the root, 'orders' a child of it. */
export const containerAt = (dataset, path) => (path ? dataset.root.child(path) : dataset.root);
