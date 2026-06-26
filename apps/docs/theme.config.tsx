import React from 'react';
import { useRouter } from 'next/router';
import type { DocsThemeConfig } from 'nextra-theme-docs';

const Logo = () => (
  <span style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
    <span
      style={{
        fontWeight: 800,
        fontSize: '1.1rem',
        letterSpacing: '-0.02em',
      }}
    >
      forge
    </span>
    <span style={{ color: '#838d9b', fontSize: '0.8rem', fontWeight: 500 }}>docs</span>
  </span>
);

const config: DocsThemeConfig = {
  logo: <Logo />,
  project: { link: 'https://github.com/MobsLInep/forge' },
  docsRepositoryBase: 'https://github.com/MobsLInep/forge/tree/main/apps/docs',
  primaryHue: 19, // forge "heat" orange (#f0641e)
  primarySaturation: 87,
  sidebar: {
    defaultMenuCollapseLevel: 1,
    toggleButton: true,
  },
  footer: {
    text: (
      <span>
        MIT {new Date().getFullYear()} ©{' '}
        <a href="https://github.com/MobsLInep/forge" target="_blank" rel="noreferrer">
          forge
        </a>{' '}
        — the issue tracker for teams too small to have a PM.
      </span>
    ),
  },
  head: (
    <>
      <meta name="viewport" content="width=device-width, initial-scale=1.0" />
      <meta property="og:title" content="forge docs" />
      <meta
        property="og:description"
        content="Documentation for forge — AI-native, keyboard-first work management for small teams."
      />
    </>
  ),
  useNextSeoProps() {
    const { asPath } = useRouter();
    if (asPath !== '/') {
      return { titleTemplate: '%s – forge docs' };
    }
    return { titleTemplate: 'forge docs' };
  },
};

export default config;
