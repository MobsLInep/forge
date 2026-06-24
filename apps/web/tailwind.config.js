/** @type {import('tailwindcss').Config} */
export default {
  darkMode: 'class',
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    // A deliberate, compact type scale tuned for a dense, keyboard-first app.
    // 13px is the workhorse row size (à la Linear); everything steps from it.
    fontSize: {
      '2xs': ['0.625rem', { lineHeight: '0.875rem', letterSpacing: '0.045em' }],
      xs: ['0.6875rem', { lineHeight: '1rem' }],
      sm: ['0.8125rem', { lineHeight: '1.15rem' }],
      base: ['0.875rem', { lineHeight: '1.35rem' }],
      md: ['0.9375rem', { lineHeight: '1.4rem' }],
      lg: ['1.0625rem', { lineHeight: '1.5rem' }],
      xl: ['1.375rem', { lineHeight: '1.7rem', letterSpacing: '-0.01em' }],
      '2xl': ['1.875rem', { lineHeight: '2.1rem', letterSpacing: '-0.02em' }],
      '3xl': ['2.625rem', { lineHeight: '2.7rem', letterSpacing: '-0.03em' }],
    },
    extend: {
      fontFamily: {
        sans: ['Geist', 'system-ui', '-apple-system', 'Segoe UI', 'sans-serif'],
        mono: ['"JetBrains Mono"', 'ui-monospace', 'SFMono-Regular', 'Menlo', 'monospace'],
      },
      colors: {
        // Cool "tempered iron" chrome — a blue-grey dark, not pure neutral,
        // so the forge-heat accents read as genuine heat against cold steel.
        iron: {
          950: '#0a0c0f',
          900: '#0e1116',
          850: '#13161c',
          800: '#181c23',
          750: '#1e232b',
          700: '#262c36',
          600: '#323945',
          500: '#434b59',
        },
        ash: {
          100: '#e9ecf1',
          200: '#cdd3dc',
          300: '#a7afbc',
          400: '#838d9b',
          500: '#646d7b',
          600: '#4c5563',
        },
        // The signature: a "forge heat" ramp. Reserved for priority + primary
        // action, where warmth encodes urgency the way glowing metal encodes
        // temperature. Used sparingly so the cold chrome stays dominant.
        ember: {
          DEFAULT: '#f0641e',
          bright: '#ff7a33',
          dim: '#b5481a',
          glow: 'rgba(240,100,30,0.16)',
        },
        heat: {
          none: '#5b636f',
          low: '#b07b3a',
          medium: '#d8902f',
          high: '#f0641e',
          urgent: '#ff5630',
        },
        status: {
          backlog: '#6b7480',
          todo: '#9aa3b0',
          progress: '#d8902f',
          done: '#4e9d6b',
          canceled: '#5b636f',
        },
      },
      boxShadow: {
        panel: '0 24px 60px -20px rgba(0,0,0,0.7), 0 2px 8px -2px rgba(0,0,0,0.5)',
        ember: '0 0 0 1px rgba(240,100,30,0.5), 0 0 18px -2px rgba(240,100,30,0.45)',
      },
      keyframes: {
        'fade-in': { from: { opacity: '0' }, to: { opacity: '1' } },
        'scale-in': {
          from: { opacity: '0', transform: 'translateY(-4px) scale(0.985)' },
          to: { opacity: '1', transform: 'translateY(0) scale(1)' },
        },
        'slide-in': {
          from: { opacity: '0', transform: 'translateX(16px)' },
          to: { opacity: '1', transform: 'translateX(0)' },
        },
      },
      animation: {
        'fade-in': 'fade-in 0.12s ease-out',
        'scale-in': 'scale-in 0.14s cubic-bezier(0.16,1,0.3,1)',
        'slide-in': 'slide-in 0.18s cubic-bezier(0.16,1,0.3,1)',
      },
    },
  },
  plugins: [],
};
