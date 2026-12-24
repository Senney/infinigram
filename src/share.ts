// The interactive HTML file, for the menu and for AI apps.
import { real } from './store';

/** The diagram's name, without what a file name cannot hold. */
export const fileName = () =>
  real()
    .root.name.replace(/[^\p{L}\p{N}_\- ]+/gu, '')
    .trim() || 'Diagram';

/** The whole diagram as one page that anyone can open and explore, but not change. */
export async function toHtml() {
  const [{ page }, { fontCss }, { default: viewer }] = await Promise.all([
    import('./page'),
    import('./fontcss'),
    import('virtual:viewer'),
  ]);
  return page(real(), viewer, fontCss);
}
