import { describe, expect, it } from 'vitest';
import { keyBetween } from './order';

describe('keyBetween (fractional indexing)', () => {
  it('returns a non-empty key for an empty list', () => {
    expect(keyBetween(null, null).length).toBeGreaterThan(0);
  });

  it('orders head and tail inserts correctly', () => {
    const first = keyBetween(null, null);
    expect(keyBetween(null, first) < first).toBe(true);
    expect(keyBetween(first, null) > first).toBe(true);
  });

  it('wedges a key strictly between two neighbours', () => {
    const a = keyBetween(null, null);
    const b = keyBetween(a, null);
    const m = keyBetween(a, b);
    expect(a < m && m < b).toBe(true);
  });

  it('splits adjacent keys', () => {
    const m = keyBetween('1', '2');
    expect('1' < m && m < '2').toBe(true);
  });

  it('keeps 50 repeated middle inserts strictly ordered and unique', () => {
    let lo = keyBetween(null, null);
    const hi = keyBetween(lo, null);
    const all = [lo, hi];
    for (let n = 0; n < 50; n++) {
      const m = keyBetween(lo, hi);
      expect(lo < m && m < hi).toBe(true);
      all.push(m);
      lo = m;
    }
    expect(new Set(all).size).toBe(all.length);
  });
});
