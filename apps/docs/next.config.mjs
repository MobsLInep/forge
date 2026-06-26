import nextra from 'nextra';

const withNextra = nextra({
  theme: 'nextra-theme-docs',
  themeConfig: './theme.config.tsx',
  defaultShowCopyCode: true,
});

export default withNextra({
  reactStrictMode: true,
  // Emit a fully static site (`out/`) so the docs can be served from any static
  // host. No server runtime is needed. `trailingSlash` emits `page/index.html`
  // so extensionless URLs (`/architecture`) resolve on plain static hosts
  // (GitHub Pages, S3) without rewrite rules.
  output: 'export',
  trailingSlash: true,
  images: { unoptimized: true },
});
