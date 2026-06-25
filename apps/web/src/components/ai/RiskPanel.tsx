/**
 * "What's at risk" — an on-demand, right-side panel summarizing what's slipping
 * across the project's open issues. Every claim is grounded: it points back to
 * specific issues (rendered as clickable refs) and the server guarantees those
 * issues exist, so the summary can never cite something that isn't there.
 */
import { useEffect, useMemo, useRef } from 'react';
import type { RiskSeverity } from '@forge/shared';
import { buildRefMap, useIssues, useRisk } from '../../lib/queries';
import { issueRef } from '../../lib/meta';
import { Spinner, useDismiss } from '../ui';
import { AiBadge } from './AiBadge';

export function RiskPanel({
  wid,
  pid,
  onClose,
  onOpenIssue,
}: {
  wid: string;
  pid: string;
  onClose: () => void;
  onOpenIssue: (id: string) => void;
}) {
  const ref = useRef<HTMLElement>(null);
  useDismiss(ref, onClose);
  const { data: issues } = useIssues(wid, pid);
  const risk = useRisk(wid, pid);
  const run = risk.mutate;

  // Generate once when the panel opens.
  useEffect(() => {
    run();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const refs = useMemo(() => buildRefMap(issues ?? []), [issues]);
  const titleOf = useMemo(() => new Map((issues ?? []).map((i) => [i.id, i.title])), [issues]);
  const report = risk.data;

  return (
    <div className="absolute inset-0 z-40 flex justify-end">
      <div className="absolute inset-0 bg-iron-950/40 animate-fade-in" aria-hidden />
      <aside
        ref={ref}
        role="dialog"
        aria-label="What's at risk"
        className="relative flex h-full w-full max-w-[440px] flex-col border-l border-iron-800 bg-iron-900 shadow-panel animate-slide-in"
      >
        <header className="flex items-center gap-2 border-b border-iron-800 px-4 py-3">
          <h2 className="text-md font-semibold text-ash-100">What&rsquo;s at risk</h2>
          {report && <AiBadge provider={report.provider} />}
          <div className="ml-auto flex items-center gap-1">
            <button
              type="button"
              onClick={() => run()}
              disabled={risk.isPending}
              className="rounded px-2 py-1 text-2xs text-ash-400 hover:bg-iron-800 hover:text-ash-100 disabled:opacity-50"
            >
              Refresh
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label="Close"
              className="rounded p-1.5 text-ash-400 hover:bg-iron-800 hover:text-ash-100"
            >
              ✕
            </button>
          </div>
        </header>

        <div className="min-h-0 flex-1 overflow-y-auto px-4 py-4">
          {risk.isPending && !report ? (
            <div className="flex items-center gap-2 text-sm text-ash-500">
              <Spinner size={16} /> Reviewing open issues…
            </div>
          ) : risk.isError ? (
            <p className="text-sm text-heat-urgent">
              Couldn&rsquo;t generate the summary. {(risk.error as Error)?.message ?? ''}
            </p>
          ) : report ? (
            <>
              <p className="text-base leading-relaxed text-ash-200">{report.summary}</p>
              {report.risks.length === 0 ? (
                <p className="mt-4 text-sm text-ash-500">No specific risks flagged right now.</p>
              ) : (
                <ul className="mt-4 space-y-2.5">
                  {report.risks.map((r, i) => (
                    <li
                      key={i}
                      className="rounded-lg border border-iron-800 bg-iron-850 p-3"
                    >
                      <div className="flex items-start gap-2">
                        <SeverityDot severity={r.severity} />
                        <div className="min-w-0 flex-1">
                          <p className="text-sm text-ash-200">{r.claim}</p>
                          <div className="mt-1.5 flex flex-wrap gap-1.5">
                            {r.issue_ids.map((id) => (
                              <button
                                key={id}
                                type="button"
                                onClick={() => onOpenIssue(id)}
                                title={titleOf.get(id) ?? ''}
                                className="rounded border border-iron-700 bg-iron-900 px-1.5 py-0.5 font-mono text-2xs text-ash-300 hover:border-ember/50 hover:text-ash-100"
                              >
                                {issueRef(refs.get(id) ?? 0)}
                              </button>
                            ))}
                          </div>
                        </div>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </>
          ) : null}
        </div>
      </aside>
    </div>
  );
}

function SeverityDot({ severity }: { severity: RiskSeverity }) {
  const color =
    severity === 'high' ? '#ff5630' : severity === 'medium' ? '#d8902f' : '#838d9b';
  return (
    <span
      className="mt-1 h-2 w-2 shrink-0 rounded-full"
      style={{ background: color }}
      title={`${severity} severity`}
      aria-label={`${severity} severity`}
    />
  );
}
