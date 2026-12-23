import { describe, expect, it } from 'vitest';
import { childrenOf, cutToBytes, utf8Length, withoutSpace } from '../src/demo/text.ts';

describe('cutToBytes', () => {
  it('keeps a text that fits', () => {
    expect(cutToBytes('a€', 4)).toBe('a€');
  });

  it('cuts between characters', () => {
    expect(cutToBytes('a€b', 3)).toBe('a');
    expect(cutToBytes('a😀b', 4)).toBe('a');
    expect(cutToBytes('a😀b', 5)).toBe('a😀');
  });
});

describe('withoutSpace', () => {
  it('removes white space outside strings only', () => {
    expect(withoutSpace('{ "a b" : [1,\n\t2] , "c": "x \\" y" }  ')).toBe('{"a b":[1,2],"c":"x \\" y"}');
  });

  it('accepts a text that ends inside a string', () => {
    expect(withoutSpace('[ "a b", "c d')).toBe('["a b","c d');
  });
});

describe('childrenOf', () => {
  it('finds the items of an array', () => {
    const text = '[1, "a,]", {"b": [2]}, []]';
    const items = childrenOf(text)?.map(({ start, end }) => text.slice(start, end));
    expect(items).toEqual(['1', '"a,]"', '{"b": [2]}', '[]']);
  });

  it('finds the members of an object, also with the same name', () => {
    const text = '{ "a" : 1, "a":{"b":null} }';
    const members = childrenOf(text)?.map(({ name, start, valueStart, end }) => [
      name,
      start,
      text.slice(valueStart, end),
    ]);
    expect(members).toEqual([
      ['"a"', 2, '1'],
      ['"a"', 11, '{"b":null}'],
    ]);
  });

  it('knows empty containers and other values', () => {
    expect(childrenOf('[]')).toEqual([]);
    expect(childrenOf('{ }')).toEqual([]);
    expect(childrenOf('"[1]"')).toBeNull();
    expect(childrenOf('12')).toBeNull();
  });
});

it('utf8Length counts bytes', () => {
  expect(utf8Length('aé€😀')).toBe(10);
});
