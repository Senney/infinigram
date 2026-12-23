// The fonts, written into exported SVGs so they look the same anywhere. Loaded only when exporting.
import sans400 from '../public/fonts/schibsted-grotesk-latin-400-normal.woff2?inline';
import sans500 from '../public/fonts/schibsted-grotesk-latin-500-normal.woff2?inline';
import sans700 from '../public/fonts/schibsted-grotesk-latin-700-normal.woff2?inline';
import mono400 from '../public/fonts/jetbrains-mono-latin-400-normal.woff2?inline';
import mono600 from '../public/fonts/jetbrains-mono-latin-600-normal.woff2?inline';

const face = (family: string, weight: number, src: string) =>
  `@font-face{font-family:"${family}";font-weight:${weight};src:url(${src})}`;
export const fontCss = [
  face('Schibsted Grotesk', 400, sans400),
  face('Schibsted Grotesk', 500, sans500),
  face('Schibsted Grotesk', 700, sans700),
  face('JetBrains Mono', 400, mono400),
  face('JetBrains Mono', 600, mono600),
].join('');
