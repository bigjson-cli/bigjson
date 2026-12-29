import assert from 'node:assert/strict';
import test from 'node:test';
import { functionsOf } from './lib/functions.mjs';

const names = (path, text) => functionsOf(path, text).map((f) => f.name);
const bodies = (path, text) => functionsOf(path, text).map((f) => text.slice(f.start, f.end));
const prints = (path, text) => functionsOf(path, text).map((f) => f.print);

test('Rust: names with module, type, trait and inline module', () => {
  const text = `
    fn free() {}
    impl Store { pub(crate) fn open(&self) {} }
    impl<'a, T: Fn() -> u8> fmt::Display for Wrapper<'a, T> where T: Send { fn fmt(&self) {} }
    trait Seen { fn look(&self); fn glance(&self) {} }
    mod inner { fn deep() {} }
  `;
  assert.deepEqual(names('crates/bigjson/src/a/b.rs', text), [
    'a::b::free', 'a::b::Store::open', 'a::b::Wrapper::fmt', 'a::b::Seen::glance', 'a::b::inner::deep',
  ]);
  assert.deepEqual(names('crates/bigjson/src/lib.rs', 'fn top() {}'), ['top']);
  assert.deepEqual(names('crates/bigjson-core/src/x/mod.rs', 'fn top() {}'), ['core::x::top']);
});

test('Rust: tests do not count', () => {
  const text = `
    fn real() {}
    #[cfg(test)] fn helper() {}
    #[test] fn a_test() {}
    mod tests { fn inside() {} }
    #[cfg(test)]
    mod more;
  `;
  assert.deepEqual(names('crates/bigjson/src/a.rs', text), ['a::real']);
  assert.deepEqual(names('crates/bigjson/src/a/tests.rs', 'fn x() {}'), []);
  assert.deepEqual(names('crates/bigjson/src/a/tests/b.rs', 'fn x() {}'), []);
});

test('Rust: braces in strings, raw strings, characters and comments end no body', () => {
  const body = `fn tricky<'a>(x: &'a str) -> [u8; 2] {
    let _ = "}{\\" }";
    let _ = r#"}" {"#;
    let _ = br"}";
    let _ = b'}';
    let _ = ['{', '\\'', '\\u{7D}'];
    // }
    /* /* } */ } */
    'outer: loop { break 'outer; }
    [0, 1]
}`;
  const text = `${body}\nfn after() {}`;
  assert.deepEqual(bodies('crates/bigjson/src/a.rs', text), [body, 'fn after() {}']);
});

test('the print changes with a string and not with a comment or white space', () => {
  const rust = 'crates/bigjson/src/a.rs';
  const one = prints(rust, 'fn f(a: u8) -> u8 { g("x y") }');
  assert.deepEqual(prints(rust, '/// new\nfn f( a: u8 )\n    -> u8 {\n // why\n g("x y")\n }'), one);
  assert.notDeepEqual(prints(rust, 'fn f(a: u8) -> u8 { g("x  y") }'), one);
  assert.notDeepEqual(prints(rust, 'fn f(a: u16) -> u8 { g("x y") }'), one);
  const ts = 'web/src/a.ts';
  const two = prints(ts, 'function f(a: number) { return `v ${a}` }');
  assert.deepEqual(prints(ts, 'function f( a: number ) {\n  // why\n  return `v ${ a }`\n}'), two);
  assert.notDeepEqual(prints(ts, 'function f(a: number) { return `v  ${a}` }'), two);
});

test('TypeScript: functions, arrows, methods and nested ones', () => {
  const text = `
    export function plain(a = '}'): void {}
    export async function later<T>(x: T): Promise<{ a: T }> { return { a: x }; }
    const arrow = (s: string): s is 'a' => s === 'a';
    export const block = async (): Promise<void> => { const inner = () => 1; };
    const typed: (a: string) => void = (a) => {};
    const one = x => x;
    const notOne = (1 + 2) * 3;
    const table = { key: () => 1 };
    interface Shape { draw(): void }
    type Run = (a: number) => void;
    export class Page extends Base<string> implements Shape {
      static #count = 0;
      constructor(readonly a: string) { super(); }
      draw(): { a: number } { return { a: 1 }; }
      get size(): number { return 1; }
      private onDone = (): void => {};
      #hidden() {}
      over(a: string): void;
      over(a: unknown) {}
    }
  `;
  assert.deepEqual(names('web/src/demo/x.ts', text), [
    'demo/x#plain', 'demo/x#later', 'demo/x#arrow', 'demo/x#block', 'demo/x#inner', 'demo/x#typed',
    'demo/x#one', 'demo/x#Page.constructor', 'demo/x#Page.draw', 'demo/x#Page.size',
    'demo/x#Page.onDone', 'demo/x#Page.#hidden', 'demo/x#Page.over',
  ]);
});

test('TypeScript: templates and regular expressions end no body', () => {
  const body = `function tricky(a: string, n: number) {
  const b = \`} \${a ? \`{\${'}'}\` : '{'} }\`;
  const c = /[}/]\\/{/.test(a) ? n / 2 : n / (1 + 1) / 3;
  return a.replace(/\\}/g, '') + b + c; /* } */
}`;
  assert.deepEqual(bodies('web/src/a.ts', `${body}\nfunction after() {}`), [body, 'function after() {}']);
});

test('TypeScript: a key named like a keyword is no declaration', { timeout: 5000 }, () => {
  const text = `
    class P {
      step() { return { name, function: made, class: c, type: t, interface: i }; }
      next(a: { function: string }) { if (x) { y(); } }
    }
  `;
  assert.deepEqual(names('web/src/a.ts', text), ['a#P.step', 'a#P.next']);
});

test('Rust: a function inside of the value of a constant is found', () => {
  const text = 'const ALL: [u8; 1] = { const fn one() -> u8 { 1 } [one()] };\nfn after() {}';
  assert.deepEqual(names('crates/bigjson/src/a.rs', text), ['a::one', 'a::after']);
});
