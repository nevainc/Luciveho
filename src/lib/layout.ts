import type { Day } from './protocol';

export type Line = { top: number; height: number; start: number; count: number; day: Day; row: number; group: number };
export const clamp = (low: number, value: number, high: number) => Math.max(low, Math.min(high, value));

export function makeLayout(days: Day[], width: number, windowWidth: number, zoom: number) {
  const narrow = windowWidth <= 680;
  const gap = narrow ? 5 : clamp(7, .006 * windowWidth, 13);
  const rowSize = narrow ? 2 : clamp(2, 9 - zoom, 8);
  const height = narrow ? width / 2 / 1.28 : clamp(128, width * (windowWidth <= 980 ? .16 : .152) * (5 / rowSize), 345);
  const lines: Line[] = [];
  let top = 0;
  days.forEach((day, group) => {
    if (group > 0) top += narrow ? 18 : 28;
    const header = narrow ? 28 : windowWidth <= 980 ? 34 : 39;
    lines.push({ top, height: header, start: day.start, count: 0, day, row: -1, group });
    top += header;
    for (let offset = 0; offset < day.count; offset += rowSize) {
      lines.push({ top, height, start: day.start + offset, count: Math.min(rowSize, day.count - offset), day, row: offset / rowSize, group });
      top += height + gap;
    }
    top -= gap;
  });
  return { lines, height: top, gap, rowSize };
}

export function lineAt(lines: Line[], top: number): number {
  let left = 0;
  let right = lines.length;
  while (left < right) {
    const middle = (left + right) >>> 1;
    const line = lines[middle];
    if (line.top + line.height < top) left = middle + 1;
    else right = middle;
  }
  return Math.min(left, lines.length - 1);
}

export function positionLine(lines: Line[], position: number): Line | undefined {
  let left = 0;
  let right = lines.length;
  while (left < right) {
    const middle = (left + right) >>> 1;
    const line = lines[middle];
    if (line.start + line.count <= position) left = middle + 1;
    else right = middle;
  }
  return lines[left];
}

export function columns(line: Line, rowSize: number, ratios: (number | null | undefined)[]): string {
  const presets = [[1.13, 1.04, .76, 1.21, .86], [1.21,.9,.74,1.03,1.12],
    [.94,1.16,1.02,.83,1.05],[1.2,.77,1,1.15,.88]];
  const preset = rowSize === 5 ? presets[(line.group % 2) * 2 + line.row % 2] : Array<number>(rowSize).fill(1);
  return preset.map((weight, i) => clamp(.62, ratios[i] ?? weight, 1.55) + 'fr').join(' ');
}
