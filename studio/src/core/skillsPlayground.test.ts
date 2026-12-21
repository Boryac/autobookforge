import { describe, expect, it } from 'vitest';
import { clipPlaygroundValue, makePlaygroundRequest, playgroundPointerValue, type PlaygroundForm } from './skillsPlayground';

const form: PlaygroundForm = {
  skill: 'dialogue-classifier', manuscript: '甲🦉乙',
  start: '0', length: '300', structured: '', a: '', b: '',
};
const errors = { skill: 'skill', positions: 'positions', structured: 'structured' };

describe('makePlaygroundRequest', () => {
  it('uses Unicode scalar offsets and treats an empty slice at the end as valid', () => {
    expect(makePlaygroundRequest({ ...form, start: '3' }, errors).context_start).toBe(3);
    expect(() => makePlaygroundRequest({ ...form, start: '4' }, errors)).toThrow('positions');
    for (const start of ['-1', '1.5', '', '1e2', '999999999999999999']) {
      expect(() => makePlaygroundRequest({ ...form, start }, errors)).toThrow('positions');
    }
    expect(() => makePlaygroundRequest({ ...form, length: '50001' }, errors)).toThrow('positions');
  });
  it('preserves malformed trial JSON for authoritative engine diagnostics', () => {
    const result = makePlaygroundRequest({ ...form, a: '{ nope ', b: '  ' }, errors);
    expect(result.response_a).toBe('{ nope ');
    expect(result).not.toHaveProperty('response_b');
  });
  it('supports object-only structured input without inventing model output', () => {
    const result = makePlaygroundRequest({
      ...form, skill: 'alt-text-writer', manuscript: '', structured: '{"images":[{"id":"cover"}]}',
    }, errors);
    expect(result.structured_input).toEqual({ images: [{ id: 'cover' }] });
    expect(result).not.toHaveProperty('response_a');
    for (const structured of ['[1,2]', 'null', '{invalid']) {
      expect(() => makePlaygroundRequest({ ...form, structured }, errors)).toThrow('structured');
    }
  });
});


it('interprets exact JSON pointers without exposing inherited keys or cutting astral excerpts', () => {
  const value = JSON.parse('{"a/b~c":[null],"":"empty","~1":"literal","__proto__":{"own":true}}');
  expect(playgroundPointerValue(value, '')).toEqual({ kind: 'value', value });
  expect(playgroundPointerValue(value, '/')).toEqual({ kind: 'value', value: 'empty' });
  expect(playgroundPointerValue(value, '/a~1b~0c/0')).toEqual({ kind: 'value', value: null });
  expect(playgroundPointerValue(value, '/a~1b~0c/1')).toEqual({ kind: 'missing' });
  expect(playgroundPointerValue(value, '/a~1b~0c/01')).toEqual({ kind: 'invalid' });
  expect(playgroundPointerValue(value, '/a~1b~0c/length')).toEqual({ kind: 'invalid' });
  expect(playgroundPointerValue(value, '/~01')).toEqual({ kind: 'value', value: 'literal' });
  expect(playgroundPointerValue(value, '/~2')).toEqual({ kind: 'invalid' });
  expect(playgroundPointerValue(value, '/toString')).toEqual({ kind: 'missing' });
  expect(playgroundPointerValue(value, '/__proto__/own')).toEqual({ kind: 'value', value: true });
  expect(playgroundPointerValue({}, '/__proto__')).toEqual({ kind: 'missing' });
  expect(clipPlaygroundValue('ab\u{1F301}c', 3)).toEqual({ text: 'ab', clipped: true });
});
