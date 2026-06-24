/** Small shared primitives: the forge wordmark, avatars, keycaps, buttons and
 *  form fields. Deliberately quiet so the heat accents and dense data stand out. */
import {
  forwardRef,
  useEffect,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type RefObject,
} from 'react';
import { avatarHue, initials } from '../lib/meta';

/** The wordmark. The "anvil spark" — a single ember dot over the i-less mark —
 *  is the one place heat touches the type. Set in mono: this is a tool. */
export function Logo({ className = '' }: { className?: string }) {
  return (
    <span
      className={`inline-flex select-none items-baseline gap-[3px] font-mono font-semibold tracking-tight ${className}`}
    >
      <span className="text-ash-100">forge</span>
      <span className="-translate-y-[1px] text-ember-glow" aria-hidden>
        ◆
      </span>
    </span>
  );
}

export function Avatar({
  name,
  size = 20,
  url,
}: {
  name: string;
  size?: number;
  url?: string | null;
}) {
  if (url) {
    return (
      <img
        src={url}
        alt={name}
        width={size}
        height={size}
        className="shrink-0 rounded-full object-cover"
      />
    );
  }
  const hue = avatarHue(name);
  return (
    <span
      className="inline-flex shrink-0 items-center justify-center rounded-full font-medium text-iron-950"
      style={{
        width: size,
        height: size,
        fontSize: size * 0.42,
        background: `linear-gradient(145deg, hsl(${hue} 55% 62%), hsl(${(hue + 40) % 360} 55% 52%))`,
      }}
      aria-hidden
    >
      {initials(name)}
    </span>
  );
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd className="kbd">{children}</kbd>;
}

export function Spinner({ size = 14 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      className="animate-spin"
      aria-hidden
      style={{ animationDuration: '0.7s' }}
    >
      <circle
        cx="12"
        cy="12"
        r="9"
        fill="none"
        stroke="currentColor"
        strokeWidth="3"
        opacity="0.2"
      />
      <path
        d="M21 12a9 9 0 0 0-9-9"
        fill="none"
        stroke="currentColor"
        strokeWidth="3"
        strokeLinecap="round"
      />
    </svg>
  );
}

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: 'primary' | 'ghost' | 'outline';
  loading?: boolean;
};

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = 'outline', loading, className = '', children, disabled, ...rest },
  ref,
) {
  const base =
    'inline-flex h-8 items-center justify-center gap-2 rounded-md px-3 text-sm font-medium transition-colors disabled:pointer-events-none disabled:opacity-50';
  const styles = {
    primary:
      'bg-ember text-iron-950 hover:bg-ember-bright shadow-[0_1px_0_0_rgba(255,255,255,0.15)_inset]',
    outline: 'border border-iron-600 bg-iron-800 text-ash-200 hover:bg-iron-750 hover:text-ash-100',
    ghost: 'text-ash-300 hover:bg-iron-800 hover:text-ash-100',
  }[variant];
  return (
    <button
      ref={ref}
      className={`${base} ${styles} ${className}`}
      disabled={disabled || loading}
      {...rest}
    >
      {loading ? <Spinner /> : children}
    </button>
  );
});

type FieldProps = InputHTMLAttributes<HTMLInputElement> & { label: string };

export const Field = forwardRef<HTMLInputElement, FieldProps>(function Field(
  { label, className = '', id, ...rest },
  ref,
) {
  const fieldId = id ?? `f-${label.toLowerCase().replace(/\s+/g, '-')}`;
  return (
    <label htmlFor={fieldId} className="block">
      <span className="eyebrow mb-1.5 block">{label}</span>
      <input
        ref={ref}
        id={fieldId}
        className={`h-9 w-full rounded-md border border-iron-600 bg-iron-850 px-3 text-base text-ash-100 placeholder:text-ash-500 focus:border-ember/50 ${className}`}
        {...rest}
      />
    </label>
  );
});

/** Close-on-outside-click + Escape, for popovers/menus/panels. */
export function useDismiss(
  ref: RefObject<HTMLElement | null>,
  onDismiss: () => void,
  active = true,
): void {
  useEffect(() => {
    if (!active) return;
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onDismiss();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onDismiss();
      }
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey, true);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey, true);
    };
  }, [ref, onDismiss, active]);
}
