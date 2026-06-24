//! Fractional indexing (LexoRank-style) for issue ordering.
//!
//! Each issue carries an `order_key` string. To place an issue between two
//! neighbours we generate a key that sorts lexicographically strictly between
//! their keys — so a reorder rewrites a single row instead of renumbering a
//! whole column. Keys are built from an ASCII-ascending alphabet and the
//! `order_key` column uses the "C" collation, so Postgres' byte ordering and
//! this module's ordering agree exactly.
//!
//! The generator never returns the empty string and always returns a key
//! strictly greater than `lower` and strictly less than `upper` (when bounded),
//! so repeated inserts at the head, tail, or between any two keys stay strictly
//! ordered and never collide.

/// Ordering alphabet: digits, then upper-, then lower-case ASCII letters. These
/// are already in ascending byte order, which is what the "C" collation sorts
/// by, so `a < b` as keys iff `a < b` as bytes in Postgres.
const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const BASE: usize = DIGITS.len(); // 62

fn digit_index(byte: u8) -> usize {
    // Keys are only ever produced by this module, so every byte is in DIGITS.
    DIGITS
        .iter()
        .position(|&d| d == byte)
        .expect("order key contains a non-alphabet byte")
}

/// Generate a key that sorts strictly between `lower` and `upper`.
///
/// `lower = None` means "before the first existing key" (head insert) and
/// `upper = None` means "after the last existing key" (tail insert). When both
/// are `None` the list is empty and a stable middle key is returned. Callers
/// must pass keys where `lower < upper`; that invariant always holds when the
/// keys come from a column ordered by `order_key`.
pub fn key_between(lower: Option<&str>, upper: Option<&str>) -> String {
    let lo = lower.unwrap_or("");
    // An empty `upper` string is treated as "unbounded above" by `mid`.
    let hi = upper.unwrap_or("");
    mid(lo.as_bytes(), hi.as_bytes())
}

/// Core algorithm. `lo` is an exclusive lower bound (empty = -infinity); `hi`
/// is an exclusive upper bound (empty = +infinity). Requires `lo < hi`.
fn mid(lo: &[u8], hi: &[u8]) -> String {
    let hi_unbounded = hi.is_empty();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;

    loop {
        // Digit of `lo` at this position, or the smallest digit past its end.
        let lo_d = lo.get(i).map(|&b| digit_index(b)).unwrap_or(0);
        // Digit of `hi` at this position. Past the end of a bounded `hi`, or
        // anywhere in an unbounded `hi`, we treat the bound as BASE (one past
        // the largest real digit) so there is always room to append.
        let hi_d = if hi_unbounded || i >= hi.len() {
            BASE
        } else {
            digit_index(hi[i])
        };

        if lo_d == hi_d {
            // Same digit in both bounds: copy it and descend a level.
            out.push(DIGITS[lo_d]);
            i += 1;
            continue;
        }

        // lo_d < hi_d here (the bounds first differ at this position).
        let mid_d = (lo_d + hi_d) / 2;
        if mid_d > lo_d {
            // There is a digit strictly between the bounds — use it and stop.
            out.push(DIGITS[mid_d]);
            return String::from_utf8(out).expect("alphabet is valid ASCII");
        }

        // The bounds are adjacent (hi_d == lo_d + 1): no digit fits between, so
        // copy `lo`'s digit and continue. From here `hi` is effectively
        // exhausted, so the loop will append into the newly opened headroom.
        out.push(DIGITS[lo_d]);
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn between_empty_list_is_nonempty() {
        let k = key_between(None, None);
        assert!(!k.is_empty());
    }

    #[test]
    fn head_insert_sorts_before() {
        let first = key_between(None, None);
        let before = key_between(None, Some(&first));
        assert!(before < first, "{before} should sort before {first}");
    }

    #[test]
    fn tail_insert_sorts_after() {
        let first = key_between(None, None);
        let after = key_between(Some(&first), None);
        assert!(after > first, "{after} should sort after {first}");
    }

    #[test]
    fn between_two_keys_is_strictly_between() {
        let a = key_between(None, None);
        let b = key_between(Some(&a), None);
        let m = key_between(Some(&a), Some(&b));
        assert!(a < m && m < b, "expected {a} < {m} < {b}");
    }

    #[test]
    fn adjacent_keys_still_split() {
        // Force a near-adjacent pair and confirm we can still wedge between.
        let a = "1".to_string();
        let b = "2".to_string();
        let m = key_between(Some(&a), Some(&b));
        assert!(a.as_str() < m.as_str() && m.as_str() < b.as_str());
    }

    #[test]
    fn repeated_head_inserts_stay_ordered() {
        // Insert 50 times at the head; each new key must sort before all prior.
        let mut keys = vec![key_between(None, None)];
        for _ in 0..50 {
            let smallest = keys.first().cloned();
            let k = key_between(None, smallest.as_deref());
            assert!(&k < keys.first().unwrap());
            keys.insert(0, k);
        }
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted, "head inserts must remain globally ordered");
    }

    #[test]
    fn repeated_middle_inserts_stay_ordered() {
        // Repeatedly split the gap just above `lo` (worst case for key growth).
        // Every generated key must be strictly between its neighbours, and no
        // two keys may ever collide.
        let mut lo = key_between(None, None);
        let hi = key_between(Some(&lo), None);
        let mut all = vec![lo.clone(), hi.clone()];
        for _ in 0..50 {
            let m = key_between(Some(&lo), Some(&hi));
            assert!(lo < m && m < hi, "expected {lo} < {m} < {hi}");
            all.push(m.clone());
            lo = m;
        }
        let mut unique = all.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), all.len(), "keys must never collide");
    }
}
