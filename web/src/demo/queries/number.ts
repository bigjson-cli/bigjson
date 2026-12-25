// The numbers of the query language (Queries reference, section 5): exact whole numbers of
// 64 bits, and doubles.

/** A number that is no whole number of 64 bits. */
export class Double {
  readonly value: number;
  /** Whether it has no fraction, by its digits: `9007199254740992.5` has one. */
  readonly isWhole: boolean;

  constructor(value: number, isWhole: boolean) {
    this.value = value;
    this.isWhole = isWhole;
  }
}

/** A `bigint` is always one from -2^63 to 2^64 - 1. */
export type NumberValue = bigint | Double;

const LEAST = -(2n ** 63n);
const MOST = 2n ** 64n - 1n;
/** The digits of `MOST`. */
const MOST_DIGITS = 20;

const isExact = (whole: bigint): boolean => whole >= LEAST && whole <= MOST;

export const doubleOf = (number: NumberValue): number =>
  typeof number === 'bigint' ? Number(number) : number.value;

const PARTS = /^([+-]?)([0-9]*)\.?([0-9]*)(?:[eE]([+-]?[0-9]+))?$/;

/** The number that a text names, by its digits. The text has the form of a number. */
export function numberOf(text: string): NumberValue {
  const [, sign = '', whole = '', fraction = '', power = '0'] = PARTS.exec(text) ?? [];
  const all = (whole + fraction).replace(/^0+/, '');
  // Not with `/0+$/`: that looks at each row of zeros again and again.
  let end = all.length;
  while (all[end - 1] === '0') end -= 1;
  const digits = all.slice(0, end);
  if (digits === '') return 0n;
  // The number is `digits` with so many zeros behind it.
  const zeros = Number(power) - fraction.length + all.length - digits.length;
  if (zeros >= 0 && digits.length + zeros <= MOST_DIGITS) {
    const exact = BigInt(digits + '0'.repeat(zeros)) * (sign === '-' ? -1n : 1n);
    if (isExact(exact)) return exact;
  }
  return new Double(Number(text), zeros >= 0);
}

/** A result: a whole one in the range is exact again, and an infinite one is not there. */
export function calculated(result: number): NumberValue | undefined {
  if (!Number.isFinite(result)) return undefined;
  if (!Number.isInteger(result)) return new Double(result, false);
  const whole = BigInt(result);
  return isExact(whole) ? whole : new Double(result, true);
}

export const writeNumber = (number: NumberValue): string =>
  typeof number === 'bigint' ? number.toString() : JSON.stringify(number.value);

export type Sign = '+' | '-' | '*' | '/' | '%';

/** `undefined`: there is no result. */
export function calculate(sign: Sign, a: NumberValue, b: NumberValue): NumberValue | undefined {
  if (typeof a === 'bigint' && typeof b === 'bigint') {
    const exact = calculateExactly(sign, a, b);
    if (exact !== undefined && isExact(exact)) return exact;
  }
  const left = doubleOf(a);
  const right = doubleOf(b);
  switch (sign) {
    case '+':
      return calculated(left + right);
    case '-':
      return calculated(left - right);
    case '*':
      return calculated(left * right);
    case '/':
      return calculated(left / right);
    case '%':
      return calculated(left % right);
  }
}

/** `undefined`: the result is no whole number. */
function calculateExactly(sign: Sign, a: bigint, b: bigint): bigint | undefined {
  switch (sign) {
    case '+':
      return a + b;
    case '-':
      return a - b;
    case '*':
      return a * b;
    case '/':
      return b !== 0n && a % b === 0n ? a / b : undefined;
    case '%':
      return b === 0n ? undefined : a % b;
  }
}

export function negate(number: NumberValue): NumberValue | undefined {
  if (typeof number === 'bigint' && isExact(-number)) return -number;
  return calculated(-doubleOf(number));
}

/** Below, at or above zero. */
export function orderOfNumbers(a: NumberValue, b: NumberValue): number {
  if (typeof a === 'bigint' && typeof b === 'bigint') return a < b ? -1 : Number(a > b);
  const left = doubleOf(a);
  const right = doubleOf(b);
  return left < right ? -1 : Number(left > right);
}

/** A whole number as a position. One that is too large for a double is infinite. */
export function positionOf(number: NumberValue): number | undefined {
  return typeof number === 'bigint' || number.isWhole ? doubleOf(number) : undefined;
}
