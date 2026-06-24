/**
 * Subsequence fuzzy matching for the command palette and pickers. Returns 0 for
 * no match, otherwise a positive score that rewards contiguous runs, matches at
 * word boundaries, and earlier matches — so "csi" ranks "Create issue" above an
 * incidental hit. Case-insensitive.
 */
export function fuzzyScore(query: string, target: string): number {
  const q = query.toLowerCase();
  const t = target.toLowerCase();
  if (q.length === 0) return 1;

  let score = 0;
  let ti = 0;
  let run = 0;
  let prevBoundary = true;

  for (let qi = 0; qi < q.length; qi++) {
    const ch = q.charAt(qi);
    let found = -1;
    for (let k = ti; k < t.length; k++) {
      if (t.charAt(k) === ch) {
        found = k;
        break;
      }
    }
    if (found === -1) return 0;

    const atBoundary = found === 0 || /[\s\-_/]/.test(t.charAt(found - 1));
    let pts = 1;
    if (found === ti) {
      run += 1;
      pts += run; // contiguous streak bonus
    } else {
      run = 0;
      pts -= Math.min(found - ti, 4) * 0.15; // small gap penalty
    }
    if (atBoundary || prevBoundary) pts += 1.5; // word-start bonus
    score += pts;
    prevBoundary = atBoundary;
    ti = found + 1;
  }

  // Reward matching a larger fraction of the target.
  score += (q.length / t.length) * 1.5;
  return Math.max(score, 0.01);
}
