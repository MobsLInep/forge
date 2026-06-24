import { describe, expect, it } from 'vitest';
import { render } from '@testing-library/react';
import { Markdown } from './Markdown';

describe('Markdown', () => {
  it('renders headings, emphasis, code and lists', () => {
    const { container } = render(
      <Markdown source={'# Title\n\nSome **bold** and `code`.\n\n- one\n- two'} />,
    );
    expect(container.querySelector('strong')?.textContent).toBe('bold');
    expect(container.querySelector('code')?.textContent).toBe('code');
    expect(container.querySelectorAll('li').length).toBe(2);
  });

  it('renders safe links and drops non-http schemes', () => {
    const { container } = render(
      <Markdown source={'[ok](https://forge.dev) [bad](javascript:alert(1))'} />,
    );
    const links = Array.from(container.querySelectorAll('a'));
    expect(links[0]?.getAttribute('href')).toBe('https://forge.dev');
    expect(links[1]?.getAttribute('href')).toBe('#');
  });

  it('does not emit raw HTML from the source', () => {
    const { container } = render(<Markdown source={'<img src=x onerror=1>'} />);
    expect(container.querySelector('img')).toBeNull();
    expect(container.textContent).toContain('<img');
  });
});
