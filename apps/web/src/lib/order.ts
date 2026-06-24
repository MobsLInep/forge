/**
 * Fractional indexing — a faithful TypeScript port of the Rust `key_between`
 * in `services/api/src/order.rs`. Same alphabet, same midpoint rule, so a key
 * generated here sorts identically to one the backend would produce. Used by
 * the offline mock client (and the board's optimistic reorder) so drag order
 * stays consistent with the real API.
 */

const DIGITS = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz';
const BASE = DIGITS.length; // 62

function digitIndex(ch: string): number {
  const i = DIGITS.indexOf(ch);
  if (i < 0) throw new Error(`order key contains a non-alphabet byte: ${ch}`);
  return i;
}

/** The alphabet character at a known-valid index. */
function digit(i: number): string {
  return DIGITS.charAt(i);
}

/** Generate a key sorting strictly between `lower` and `upper` (null = unbounded). */
export function keyBetween(lower: string | null, upper: string | null): string {
  return mid(lower ?? '', upper ?? '');
}

function mid(lo: string, hi: string): string {
  const hiUnbounded = hi.length === 0;
  let out = '';
  let i = 0;

  for (;;) {
    const loD = i < lo.length ? digitIndex(lo.charAt(i)) : 0;
    const hiD = hiUnbounded || i >= hi.length ? BASE : digitIndex(hi.charAt(i));

    if (loD === hiD) {
      out += digit(loD);
      i += 1;
      continue;
    }

    const midD = Math.floor((loD + hiD) / 2);
    if (midD > loD) {
      return out + digit(midD);
    }

    out += digit(loD);
    i += 1;
  }
}
