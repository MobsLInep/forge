import { describe, expect, it } from 'vitest';
import { extractMentions, parseIssueDeepLink, isDesktop } from './desktop';

describe('parseIssueDeepLink', () => {
  it('parses a well-formed issue deep link', () => {
    expect(parseIssueDeepLink('forge://issue/w1/p2/i3')).toEqual({
      wid: 'w1',
      pid: 'p2',
      iid: 'i3',
    });
  });

  it('rejects non-forge schemes and other hosts', () => {
    expect(parseIssueDeepLink('https://issue/w/p/i')).toBeNull();
    expect(parseIssueDeepLink('forge://project/w/p')).toBeNull();
  });

  it('rejects links missing a segment', () => {
    expect(parseIssueDeepLink('forge://issue/w/p')).toBeNull();
    expect(parseIssueDeepLink('not a url')).toBeNull();
  });
});

describe('extractMentions', () => {
  it('finds members mentioned by name, case-insensitively', () => {
    expect(extractMentions('hey @Ada can you look?', ['Ada', 'Grace'])).toEqual(['Ada']);
    expect(extractMentions('cc @grace', ['Ada', 'Grace'])).toEqual(['Grace']);
  });

  it('prefers the longest matching name', () => {
    expect(extractMentions('ping @Ada Lovelace', ['Ada', 'Ada Lovelace'])).toContain('Ada Lovelace');
  });

  it('returns nothing when there is no mention', () => {
    expect(extractMentions('no mentions here', ['Ada'])).toEqual([]);
    expect(extractMentions('email ada@x.com is not a mention', ['Bob'])).toEqual([]);
  });
});

describe('isDesktop', () => {
  it('is false in a plain browser/jsdom environment', () => {
    expect(isDesktop()).toBe(false);
  });
});
