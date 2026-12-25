const namespace = 'http://www.w3.org/2000/svg';
let index = 0;
export let refraction = typeof window !== 'undefined' && !('__TAURI_INTERNALS__' in window);
const changes = new Set<() => void>();
export function useRefraction(value: boolean) {
  refraction = value;
  changes.forEach((refresh) => refresh());
}

function svgNode(name: string, attrs: Record<string, string | number>, parent?: Node) {
  const node = document.createElementNS(namespace, name);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, String(value));
  parent?.appendChild(node);
  return node;
}

export function lens(width: number, height: number, radius: number, ctx: CanvasRenderingContext2D) {
  const inset = Math.min(12, radius * .38);
  const pixels = ctx.createImageData(width, height);
  const data = pixels.data;
  const halfX = width / 2 - radius;
  const halfY = height / 2 - radius;
  for (let y = 0, p = 0; y < height; y++) {
    for (let x = 0; x < width; x++, p += 4) {
      const u = x + .5 - width / 2;
      const v = y + .5 - height / 2;
      const nx = Math.max(Math.abs(u) - halfX, 0) * Math.sign(u);
      const ny = Math.max(Math.abs(v) - halfY, 0) * Math.sign(v);
      const distance = Math.hypot(nx, ny);
      const t = Math.max(0, Math.min(1, (radius - distance) / inset));
      const tilt = Math.asin((1 - t) ** 2);
      const shift = Math.tan(tilt - Math.asin(Math.sin(tilt) / 1.5)) * 109 / (distance || 1);
      data[p] = 127.5 - nx * shift;
      data[p + 1] = 127.5 - ny * shift;
      data[p + 2] = 255 * Math.min(1, t * 1.5) ** 2;
      data[p + 3] = 255;
    }
  }
  ctx.putImageData(pixels, 0, 0);
}

function install(element: HTMLElement) {
  if (!refraction || !CSS.supports('backdrop-filter', 'url(#lens)') ||
      matchMedia('(prefers-reduced-transparency: reduce), (prefers-contrast: more), (forced-colors: active)').matches) return;
  const id = 'prism-rim-' + index++;
  const svg = svgNode('svg', { width: 0, height: 0, 'aria-hidden': 'true' });
  svg.style.position = 'fixed';
  document.body.append(svg);
  const filter = svgNode('filter', { id, x: 0, y: 0, width: '100%', height: '100%', 'color-interpolation-filters': 'sRGB' }, svgNode('defs', {}, svg));
  const map = svgNode('feImage', { result: 'offsets', x: 0, y: 0, preserveAspectRatio: 'none' }, filter);
  svgNode('feColorMatrix', { in: 'offsets', type: 'matrix', values: '0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 1 0 0', result: 'core' }, filter);
  svgNode('feGaussianBlur', { in: 'SourceGraphic', stdDeviation: element.dataset.glass || 13, edgeMode: 'duplicate', result: 'haze' }, filter);
  svgNode('feDisplacementMap', { in: 'SourceGraphic', in2: 'offsets', xChannelSelector: 'R', yChannelSelector: 'G', scale: 60, result: 'bent' }, filter);
  svgNode('feComposite', { in: 'haze', in2: 'core', operator: 'in', result: 'frost' }, filter);
  svgNode('feComposite', { in: 'frost', in2: 'bent', operator: 'over' }, filter);

  const canvas = document.createElement('canvas');
  const ctx = canvas.getContext('2d');
  if (!ctx) { svg.remove(); return; }
  let previous = '';
  const observer = new ResizeObserver(() => {
    const { offsetWidth: width, offsetHeight: height } = element;
    const radius = Math.min(width / 2, height / 2, parseFloat(getComputedStyle(element).borderTopLeftRadius));
    if (!width || !height || !radius || width * height > 2_000_000) return;
    const geometry = [width, height, radius].join(':');
    if (geometry === previous) return;
    previous = geometry;
    canvas.width = width;
    canvas.height = height;
    lens(width, height, radius, ctx);
    map.setAttribute('width', String(width));
    map.setAttribute('height', String(height));
    map.setAttribute('href', canvas.toDataURL('image/png'));
    element.style.setProperty('--optics', 'blur(1.1px) saturate(1.6) url(#' + id + ')');
  });
  observer.observe(element);
  return () => {
    observer.disconnect();
    svg.remove();
    canvas.width = 0;
    element.style.removeProperty('--optics');
  };
}

export function glass(element: HTMLElement) {
  let cleanup: (() => void) | undefined;
  const preference = matchMedia('(prefers-reduced-transparency: reduce), (prefers-contrast: more), (forced-colors: active)');
  function refresh() {
    cleanup?.();
    cleanup = install(element);
  }
  refresh();
  changes.add(refresh);
  preference.addEventListener('change',refresh);
  return () => {
    cleanup?.();
    changes.delete(refresh);
    preference.removeEventListener('change',refresh);
  };
}
