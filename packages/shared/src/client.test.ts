import { describe, expect, it } from 'vitest';
import { ForgeClient } from './client.js';
import { DEFAULT_API_BASE_URL } from './types.js';

describe('ForgeClient', () => {
  it('builds urls with a default base', () => {
    const client = new ForgeClient();
    expect(client.url('/health')).toBe(`${DEFAULT_API_BASE_URL}/health`);
  });

  it('normalizes paths without a leading slash', () => {
    const client = new ForgeClient('http://example.test');
    expect(client.url('health')).toBe('http://example.test/health');
  });
});
