import { describe, expect, it } from 'vitest';
import { fuzzyScore } from './fuzzy';

describe('fuzzyScore', () => {
  it('returns 0 when the query is not a subsequence', () => {
    expect(fuzzyScore('zzz', 'Create issue')).toBe(0);
  });

  it('scores an empty query as a trivial match', () => {
    expect(fuzzyScore('', 'anything')).toBeGreaterThan(0);
  });

  it('ranks word-boundary matches above incidental ones', () => {
    const onTopic = fuzzyScore('ci', 'Create issue');
    const offTopic = fuzzyScore('ci', 'Atomic ring');
    expect(onTopic).toBeGreaterThan(offTopic);
  });

  it('rewards contiguous runs', () => {
    const contiguous = fuzzyScore('issue', 'issue tracker');
    const scattered = fuzzyScore('issue', 'i sense some unusual entropy');
    expect(contiguous).toBeGreaterThan(scattered);
  });
});
