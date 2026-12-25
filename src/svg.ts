// Records canvas calls as SVG, so picture export uses exactly the same drawing code as the screen.
type Real = CanvasRenderingContext2D;
/** The part of the canvas API that the drawing code uses. */
export type Surface = Pick<
  Real,
  | 'fillStyle'
  | 'strokeStyle'
  | 'lineWidth'
  | 'lineCap'
  | 'lineJoin'
  | 'globalAlpha'
  | 'font'
  | 'letterSpacing'
  | 'textAlign'
  | 'textBaseline'
  | 'save'
  | 'restore'
  | 'clip'
  | 'beginPath'
  | 'moveTo'
  | 'lineTo'
  | 'arcTo'
  | 'quadraticCurveTo'
  | 'closePath'
  | 'setLineDash'
  | 'fillRect'
> & {
  roundRect(x: number, y: number, w: number, h: number, r: number): void;
  ellipse(x: number, y: number, rx: number, ry: number, rot: number, a0: number, a1: number): void;
  fill(): void;
  stroke(): void;
  fillText(t: string, x: number, y: number): void;
  /** Text that reads from bottom to top, centred on a point. */
  fillTextUp(t: string, x: number, y: number): void;
  measureText(t: string): { width: number };
  /** An icon on a 24 by 24 grid. */
  icon(d: string, x: number, y: number, size: number, color: string): void;
  image(img: HTMLImageElement, x: number, y: number, w: number, h: number): void;
};

const paths = new Map<string, Path2D>();
/** Adds the two drawing-specific calls to a real canvas. */
export function onCanvas(g: Real): Surface {
  const s = g as unknown as Surface;
  s.icon = (d, x, y, size, color) => {
    let p = paths.get(d);
    if (!p) paths.set(d, (p = new Path2D(d)));
    g.save();
    g.translate(x, y);
    g.scale(size / 24, size / 24);
    g.strokeStyle = color;
    g.lineWidth = 1.75;
    g.lineCap = g.lineJoin = 'round';
    g.stroke(p);
    g.restore();
  };
  s.image = (img, x, y, w, h) => g.drawImage(img, x, y, w, h);
  s.fillTextUp = (t, x, y) => {
    g.save();
    g.translate(x, y);
    g.rotate(-Math.PI / 2);
    g.textAlign = 'center';
    g.fillText(t, 0, 0);
    g.restore();
  };
  return s;
}

const n = (v: number) => +v.toFixed(2);
const esc = (s: string) =>
  s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`).replace(/[\0-\x08\x0b\x0c\x0e-\x1f]/g, '');

export class SvgSurface implements Surface {
  fillStyle: Surface['fillStyle'] = '#000';
  strokeStyle: Surface['strokeStyle'] = '#000';
  lineWidth = 1;
  lineCap: CanvasLineCap = 'butt';
  lineJoin: CanvasLineJoin = 'miter';
  globalAlpha = 1;
  font = '';
  letterSpacing = '0px';
  textAlign: CanvasTextAlign = 'left';
  textBaseline: CanvasTextBaseline = 'middle';
  private d = '';
  private at: [number, number] = [0, 0];
  private dash: number[] = [];
  private out: string[] = [];
  private stack: { state: object; groups: number }[] = [];
  private groups = 0;
  private clips = 0;
  constructor(
    private W: number,
    private H: number,
    private ruler: Real,
  ) {}

  save() {
    const { fillStyle, strokeStyle, lineWidth, lineCap, lineJoin, globalAlpha, font, textAlign, textBaseline } = this;
    this.stack.push({
      state: { fillStyle, strokeStyle, lineWidth, lineCap, lineJoin, globalAlpha, font, textAlign, textBaseline },
      groups: this.groups,
    });
  }
  restore() {
    const s = this.stack.pop();
    if (!s) return;
    Object.assign(this, s.state);
    for (; this.groups > s.groups; this.groups--) this.out.push('</g>');
  }
  clip() {
    const id = 'clip' + ++this.clips;
    this.out.push(`<clipPath id="${id}"><path d="${this.d}"/></clipPath><g clip-path="url(#${id})">`);
    this.groups++;
  }
  beginPath() {
    this.d = '';
  }
  moveTo(x: number, y: number) {
    this.d += `M${n(x)} ${n(y)}`;
    this.at = [x, y];
  }
  lineTo(x: number, y: number) {
    this.d += `${this.d ? 'L' : 'M'}${n(x)} ${n(y)}`;
    this.at = [x, y];
  }
  closePath() {
    this.d += 'Z';
  }
  quadraticCurveTo(cx: number, cy: number, x: number, y: number) {
    this.d += `Q${n(cx)} ${n(cy)} ${n(x)} ${n(y)}`;
    this.at = [x, y];
  }
  arcTo(x1: number, y1: number, x2: number, y2: number, r: number) {
    // Only used for right-angled corners, where the curve starts and ends r away from the corner.
    const [x0, y0] = this.at,
      a = Math.hypot(x0 - x1, y0 - y1) || 1,
      b = Math.hypot(x2 - x1, y2 - y1) || 1;
    this.lineTo(x1 + ((x0 - x1) / a) * r, y1 + ((y0 - y1) / a) * r);
    const ex = x1 + ((x2 - x1) / b) * r,
      ey = y1 + ((y2 - y1) / b) * r;
    const turn = (x1 - x0) * (y2 - y1) - (y1 - y0) * (x2 - x1) > 0 ? 1 : 0;
    this.d += `A${n(r)} ${n(r)} 0 0 ${turn} ${n(ex)} ${n(ey)}`;
    this.at = [ex, ey];
  }
  roundRect(x: number, y: number, w: number, h: number, r: number) {
    r = Math.max(0, Math.min(r, w / 2, h / 2));
    const a = (ex: number, ey: number) => `A${n(r)} ${n(r)} 0 0 1 ${n(ex)} ${n(ey)}`;
    this.d += `M${n(x + r)} ${n(y)}H${n(x + w - r)}${a(x + w, y + r)}V${n(y + h - r)}${a(x + w - r, y + h)}H${n(x + r)}${a(x, y + h - r)}V${n(y + r)}${a(x + r, y)}Z`;
  }
  ellipse(x: number, y: number, rx: number, ry: number, _rot: number, a0: number, a1: number) {
    const p = (a: number) => `${n(x + rx * Math.cos(a))} ${n(y + ry * Math.sin(a))}`;
    const arc = (a: number, b: number) => `A${n(rx)} ${n(ry)} 0 ${b - a > Math.PI + 1e-6 ? 1 : 0} 1 ${p(b)}`;
    this.d += (this.d && !this.d.endsWith('Z') ? 'L' : 'M') + p(a0);
    this.d += a1 - a0 >= 2 * Math.PI - 1e-6 ? arc(a0, a0 + Math.PI) + arc(a0 + Math.PI, a0 + 2 * Math.PI) : arc(a0, a1);
  }
  setLineDash(d: number[]) {
    this.dash = d;
  }
  private alpha() {
    return this.globalAlpha < 1 ? ` opacity="${n(this.globalAlpha)}"` : '';
  }
  fill() {
    this.out.push(`<path d="${this.d}" fill="${this.fillStyle}"${this.alpha()}/>`);
  }
  stroke() {
    const dash = this.dash.length ? ` stroke-dasharray="${this.dash.map(n).join(' ')}"` : '';
    this.out.push(
      `<path d="${this.d}" fill="none" stroke="${this.strokeStyle}" stroke-width="${n(this.lineWidth)}" stroke-linecap="${this.lineCap}" stroke-linejoin="${this.lineJoin}"${dash}${this.alpha()}/>`,
    );
  }
  fillRect(x: number, y: number, w: number, h: number) {
    this.out.push(
      `<rect x="${n(x)}" y="${n(y)}" width="${n(w)}" height="${n(h)}" fill="${this.fillStyle}"${this.alpha()}/>`,
    );
  }
  measureText(t: string) {
    this.ruler.font = this.font;
    return this.ruler.measureText(t);
  }
  fillText(t: string, x: number, y: number) {
    if (!t.trim()) return;
    const [, weight, size, family] = /^(\d+) ([\d.]+)px (.+)$/.exec(this.font) ?? ['', '400', '14', 'sans-serif'];
    const anchor =
      this.textAlign === 'center' ? ' text-anchor="middle"' : this.textAlign === 'right' ? ' text-anchor="end"' : '';
    this.out.push(
      `<text x="${n(x)}" y="${n(y)}" dy=".34em" font-family="${esc(family)}" font-size="${size}" font-weight="${weight}" fill="${this.fillStyle}" xml:space="preserve"${anchor}${this.alpha()}>${esc(t)}</text>`,
    );
  }
  fillTextUp(t: string, x: number, y: number) {
    const was = this.textAlign;
    this.textAlign = 'center';
    this.out.push(`<g transform="rotate(-90 ${n(x)} ${n(y)})">`);
    this.fillText(t, x, y);
    this.out.push('</g>');
    this.textAlign = was;
  }
  icon(d: string, x: number, y: number, size: number, color: string) {
    this.out.push(
      `<path d="${d}" transform="translate(${n(x)} ${n(y)}) scale(${+(size / 24).toFixed(4)})" fill="none" stroke="${color}" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"${this.alpha()}/>`,
    );
  }
  image(img: HTMLImageElement, x: number, y: number, w: number, h: number) {
    this.out.push(
      `<image x="${n(x)}" y="${n(y)}" width="${n(w)}" height="${n(h)}" href="${esc(img.src)}"${this.alpha()}/>`,
    );
  }
  toString(style = '') {
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${this.W} ${this.H}" width="${this.W}" height="${this.H}">${style && `<style>${style}</style>`}\n${this.out.join('\n')}\n</svg>\n`;
  }
}
