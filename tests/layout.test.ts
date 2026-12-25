import { describe,expect,it } from 'vitest';
import { makeLayout,lineAt,positionLine,columns } from '../src/lib/layout';

describe('virtual rows', () => {
  const days = [{date:'2026-07-19',start:0,count:12},{date:null,start:12,count:88}];
  it('finds a row by object index after changing the scale', () => {
    for (const zoom of [1,4,7]) {
      const layout = makeLayout(days,1366,1440,zoom);
      const row = positionLine(layout.lines,19)!;
      expect(row.start).toBeLessThanOrEqual(19);
      expect(row.start+row.count).toBeGreaterThan(19);
      expect(layout.lines[lineAt(layout.lines,row.top + 10)]).toBe(row);
    }
  });
  it('keeps unused columns for short rows and displays two columns in narrow windows', () => {
    const wide = makeLayout(days,1366,1440,4);
    expect(columns(wide.lines[3],wide.rowSize,[null,null]).split(' ')).toHaveLength(5);
    expect(makeLayout(days,550,578,7).rowSize).toBe(2);
  });
});
