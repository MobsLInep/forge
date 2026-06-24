/**
 * The two icon languages that carry meaning in forge:
 *
 *  - StatusIcon: cool, monochrome circle glyphs (backlog → canceled), the
 *    workflow state of an issue.
 *  - PriorityIcon: the signature "forge heat" gauge. Priority is rendered as
 *    ascending bars that glow warmer as urgency rises — the way metal colour
 *    encodes temperature in a smithy. Urgent breaks the pattern with a filled,
 *    hot marker so it's unmistakable at a glance and not colour-only.
 */
import type { IssuePriority, IssueStatus } from '@forge/shared';

const STATUS_COLOR: Record<IssueStatus, string> = {
  backlog: '#6b7480',
  todo: '#9aa3b0',
  in_progress: '#d8902f',
  done: '#4e9d6b',
  canceled: '#5b636f',
};

export function StatusIcon({ status, size = 14 }: { status: IssueStatus; size?: number }) {
  const c = STATUS_COLOR[status];
  const common = { width: size, height: size, viewBox: '0 0 14 14', 'aria-hidden': true } as const;
  switch (status) {
    case 'backlog':
      return (
        <svg {...common}>
          <circle
            cx="7"
            cy="7"
            r="5.5"
            fill="none"
            stroke={c}
            strokeWidth="1.4"
            strokeDasharray="2 2.2"
          />
        </svg>
      );
    case 'todo':
      return (
        <svg {...common}>
          <circle cx="7" cy="7" r="5.5" fill="none" stroke={c} strokeWidth="1.4" />
        </svg>
      );
    case 'in_progress':
      return (
        <svg {...common}>
          <circle cx="7" cy="7" r="5.5" fill="none" stroke={c} strokeWidth="1.4" />
          <path d="M7 7 L7 2 A5 5 0 0 1 11.3 9.5 Z" fill={c} />
        </svg>
      );
    case 'done':
      return (
        <svg {...common}>
          <circle cx="7" cy="7" r="6" fill={c} />
          <path
            d="M4.3 7.2 L6.2 9 L9.7 4.8"
            fill="none"
            stroke="#0e1116"
            strokeWidth="1.5"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );
    case 'canceled':
      return (
        <svg {...common}>
          <circle cx="7" cy="7" r="6" fill={c} />
          <path
            d="M4.6 4.6 L9.4 9.4 M9.4 4.6 L4.6 9.4"
            stroke="#0e1116"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        </svg>
      );
  }
}

const HEAT: Record<IssuePriority, string> = {
  none: '#5b636f',
  low: '#b07b3a',
  medium: '#d8902f',
  high: '#f0641e',
  urgent: '#ff5630',
};

export function PriorityIcon({ priority, size = 14 }: { priority: IssuePriority; size?: number }) {
  const c = HEAT[priority];
  const common = { width: size, height: size, viewBox: '0 0 14 14', 'aria-hidden': true } as const;

  if (priority === 'urgent') {
    return (
      <svg {...common}>
        <rect x="1.5" y="1.5" width="11" height="11" rx="2.5" fill={c} />
        <rect x="6.3" y="3.6" width="1.4" height="4.3" rx="0.7" fill="#0e1116" />
        <rect x="6.3" y="9.2" width="1.4" height="1.4" rx="0.7" fill="#0e1116" />
      </svg>
    );
  }

  // Ascending bars; `lit` of them glow at the heat colour, the rest stay cold.
  const lit = priority === 'none' ? 0 : priority === 'low' ? 1 : priority === 'medium' ? 2 : 3;
  const bars = [
    { x: 1.5, y: 8.5, h: 4 },
    { x: 5.5, y: 5.5, h: 7 },
    { x: 9.5, y: 2.5, h: 10 },
  ];
  return (
    <svg {...common}>
      {bars.map((b, i) => (
        <rect
          key={b.x}
          x={b.x}
          y={b.y}
          width="3"
          height={b.h}
          rx="1"
          fill={i < lit ? c : '#2b313b'}
        />
      ))}
      {priority === 'none' && (
        <rect x="2.5" y="6.4" width="9" height="1.3" rx="0.6" fill="#4c5563" />
      )}
    </svg>
  );
}
