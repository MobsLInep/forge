/**
 * A small, safe Markdown renderer. It builds React nodes directly (never
 * `dangerouslySetInnerHTML`), so user content can't inject markup. Supports the
 * subset an issue description actually needs: headings, bold/italic, inline and
 * fenced code, links (http/https only), bullet and numbered lists, and rules.
 * Intentionally not a full CommonMark engine — just enough, rendered cleanly.
 */
import { Fragment, type ReactNode } from 'react';

const INLINE = /(`[^`]+`)|(\*\*[^*]+\*\*)|(__[^_]+__)|(\*[^*]+\*)|(_[^_]+_)|(\[[^\]]+\]\([^)]+\))/g;

function renderInline(text: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let m: RegExpExecArray | null;
  let key = 0;
  INLINE.lastIndex = 0;
  while ((m = INLINE.exec(text))) {
    const tok = m[0];
    if (m.index > last) out.push(text.slice(last, m.index));
    if (tok.startsWith('`')) {
      out.push(
        <code
          key={key++}
          className="rounded bg-iron-800 px-1.5 py-0.5 font-mono text-[0.85em] text-ash-100"
        >
          {tok.slice(1, -1)}
        </code>,
      );
    } else if (tok.startsWith('**') || tok.startsWith('__')) {
      out.push(
        <strong key={key++} className="font-semibold text-ash-100">
          {tok.slice(2, -2)}
        </strong>,
      );
    } else if (tok.startsWith('[')) {
      const mm = /\[([^\]]+)\]\(([^)]+)\)/.exec(tok);
      const label = mm?.[1] ?? tok;
      const href = mm?.[2] ?? '';
      const safe = /^https?:\/\//i.test(href) ? href : '#';
      out.push(
        <a
          key={key++}
          href={safe}
          target="_blank"
          rel="noreferrer noopener"
          className="text-ember hover:underline"
        >
          {label}
        </a>,
      );
    } else {
      out.push(
        <em key={key++} className="italic text-ash-200">
          {tok.slice(1, -1)}
        </em>,
      );
    }
    last = m.index + tok.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

const HEADING_CLASS = [
  'text-lg font-semibold text-ash-100',
  'text-md font-semibold text-ash-100',
  'text-base font-semibold text-ash-200',
];

export function Markdown({ source, className = '' }: { source: string; className?: string }) {
  const lines = source.replace(/\r\n/g, '\n').split('\n');
  const blocks: ReactNode[] = [];
  let i = 0;
  let key = 0;

  while (i < lines.length) {
    const line = lines[i] ?? '';

    if (line.trim() === '') {
      i++;
      continue;
    }

    // Fenced code block.
    if (line.trim().startsWith('```')) {
      const body: string[] = [];
      i++;
      while (i < lines.length && !(lines[i] ?? '').trim().startsWith('```'))
        body.push(lines[i++] ?? '');
      i++; // closing fence
      blocks.push(
        <pre
          key={key++}
          className="overflow-x-auto rounded-md border border-iron-750 bg-iron-900 p-3 font-mono text-sm text-ash-200"
        >
          <code>{body.join('\n')}</code>
        </pre>,
      );
      continue;
    }

    // Heading.
    const h = /^(#{1,3})\s+(.*)$/.exec(line);
    if (h) {
      const level = (h[1] ?? '#').length;
      const cls = HEADING_CLASS[level - 1] ?? HEADING_CLASS[2];
      blocks.push(
        <p key={key++} className={`${cls} mt-1`}>
          {renderInline(h[2] ?? '')}
        </p>,
      );
      i++;
      continue;
    }

    // Horizontal rule.
    if (/^(-{3,}|\*{3,})$/.test(line.trim())) {
      blocks.push(<hr key={key++} className="border-iron-750" />);
      i++;
      continue;
    }

    // Lists (bullet or ordered) — consume the contiguous run.
    if (/^\s*([-*]|\d+\.)\s+/.test(line)) {
      const ordered = /^\s*\d+\.\s+/.test(line);
      const items: ReactNode[] = [];
      while (i < lines.length && /^\s*([-*]|\d+\.)\s+/.test(lines[i] ?? '')) {
        const content = (lines[i] ?? '').replace(/^\s*([-*]|\d+\.)\s+/, '');
        items.push(
          <li key={items.length} className="leading-relaxed">
            {renderInline(content)}
          </li>,
        );
        i++;
      }
      blocks.push(
        ordered ? (
          <ol
            key={key++}
            className="list-decimal space-y-0.5 pl-5 text-ash-200 marker:text-ash-500"
          >
            {items}
          </ol>
        ) : (
          <ul key={key++} className="list-disc space-y-0.5 pl-5 text-ash-200 marker:text-ash-500">
            {items}
          </ul>
        ),
      );
      continue;
    }

    // Paragraph — gather until a blank line or the start of another block.
    const para: string[] = [];
    while (
      i < lines.length &&
      (lines[i] ?? '').trim() !== '' &&
      !/^(#{1,3}\s|```|\s*([-*]|\d+\.)\s)/.test(lines[i] ?? '')
    ) {
      para.push(lines[i++] ?? '');
    }
    blocks.push(
      <p key={key++} className="leading-relaxed text-ash-200">
        {para.map((p, idx) => (
          <Fragment key={idx}>
            {idx > 0 && <br />}
            {renderInline(p)}
          </Fragment>
        ))}
      </p>,
    );
  }

  return <div className={`space-y-3 text-base ${className}`}>{blocks}</div>;
}
