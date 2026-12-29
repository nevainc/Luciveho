import fixture from '../../fixtures/prism.json';
import type { Asset, Filter, Folder, JobStatus, Select, SelectionSummary, Tile, View } from './protocol';

const params = new URLSearchParams(location.search);
const mass = params.has('mass');
const prism = params.has('prism');
const scanTest = params.has('scan-test');
const entries = fixture.map((row, i) => ({
  row, asset: {
    id: 'p' + i, name: row.name + (row.duration ? '.MOV' : '.JPG'), date: row.date,
    dateSource: 'fixture', kind: row.duration ? 'video' : 'photo', files: row.live ? 2 : 1,
    aspect: null, duration: row.duration, bytes: '31000000', unknown: 0,
  } satisfies Asset,
}));
const all: Asset[] = mass ? Array.from({ length: 100_000 }, (_, i) => ({
  id: 'm' + i, name: 'IMG_' + i, date: i % 71 === 0 ? null : `${i < 50_000 ? 2026 : 2025}-07-${String(28 - i % 28).padStart(2, '0')}`,
  dateSource: 'fixture', kind: i % 15 === 0 ? 'video' : 'photo', files: 1, bytes: '0',
  aspect: null, duration: null, unknown: 1,
})).sort((a,b) => (b.date ?? '').localeCompare(a.date ?? '')) as Asset[] : entries.map(({asset}) => asset);
let selected = new Set(prism && !mass ? entries.filter(({row}) => row.selected).map(({asset}) => asset.id) : []);
let previous: Set<string> | null = null;
let anchor: string | null = null;
let visible = all;
let view: View;
let revision = 0;
let query = 0;
let libraryRevision = 1;
let folder: Folder | null = prism ? { path: 'D:\\Фото\\Лето', token: 'reference' } : null;
let job: JobStatus | null = null;

function summary(): SelectionSummary {
  let files = 0;
  let unknown = 0;
  let bytes = 0;
  let hidden = 0;
  const samples: string[] = [];
  const visibleSet = new Set(visible.map((row) => row.id));
  for (const asset of all) {
    if (!selected.has(asset.id)) continue;
    files += asset.files;
    bytes += Number(asset.bytes);
    unknown += asset.unknown;
    if (!visibleSet.has(asset.id)) hidden++;
    else if (samples.length < 3) samples.push(asset.id);
  }
  if (prism && revision === 0 && !mass) samples.splice(0, 3, 'p0', 'p10', 'p1');
  return { revision, tracksNew: false, count: selected.size, hidden, samples, files, bytes: String(bytes), unknown };
}

export function subscribe(update: (catalogChanged: boolean) => void) {
  if (!scanTest) return () => {};
  const append = () => {
    const batch = ++libraryRevision;
    all.unshift(...Array.from({length: 10}, (_, index) => ({
      ...all[0], id: `inserted-${batch}-${index}`, date: `2030-01-${String(batch).padStart(2,'0')}`,
    })));
    update(true);
  };
  const progress = () => {
    const copied = (job?.copied ?? 0) + 1;
    job = {id:'test', state:'running', path:'', items:20, files:20, copied, completeItems:copied,
      partialItems:0, existing:0, unknown:0, failed:0, errors:[], bytes:String(copied * 1000)};
    update(false);
  };
  window.addEventListener('luciveho-test-batch',append);
  window.addEventListener('luciveho-test-progress',progress);
  return () => {
    window.removeEventListener('luciveho-test-batch',append);
    window.removeEventListener('luciveho-test-progress',progress);
  };
}

export async function call(command: string, args: Record<string, unknown>): Promise<unknown> {
  const response = await respond(command,args);
  if (scanTest) {
    const hook = (window as Window & { lucivehoTestResponse?: (name: string) => Promise<void> }).lucivehoTestResponse;
    await hook?.(command);
  }
  return response;
}

async function respond(command: string, args: Record<string, unknown>): Promise<unknown> {
  switch (command) {
    case 'status': return { sessionId: 'ref', sequence: 0, device: prism ? 'iPhone 17 Pro' : 'FakeSource · тестовый источник',
      state: scanTest ? 'scanning' : 'ready', found:all.length, deviceError:null, destination: folder, job };
    case 'devices': return [];
    case 'history': return [];
    case 'query': {
      const filter = args.filter as Filter;
      visible = all.filter((row) => filter.kind ? row.kind === filter.kind : row.kind !== 'sidecar');
      const days: View['days'] = [];
      visible.forEach((asset, index) => {
        const date = asset.date?.slice(0, 10) ?? null;
        const last = days.at(-1);
        if (last && last.date === date) last.count++;
        else days.push({date, start:index, count:1});
      });
      view = {id: ++query, revision: libraryRevision, count: visible.length, days, selection: summary()};
      return view;
    }
    case 'page': {
      const start = args.start as number;
      return visible.slice(start,start + (args.count as number)).map((asset) => ({asset, selected:selected.has(asset.id)}) satisfies Tile);
    }
    case 'position': {
      const index = visible.findIndex((asset) => asset.id === args.id);
      return index < 0 ? null : index;
    }
    case 'preview': {
      const entry = entries.find(({asset}) => asset.id === args.id);
      if (!entry) return new ArrayBuffer(0);
      const image = args.large ? entry.row.image.replace('-t.','.') : entry.row.image;
      const response = await fetch('/mockups/assets/media/' + image);
      return /^image\//.test(response.headers.get('content-type') ?? '') ? response.arrayBuffer() : new ArrayBuffer(0);
    }
    case 'select': {
      const action = args.action as Select;
      const toggle = (id: string) => selected.has(id) ? selected.delete(id) : selected.add(id);
      switch (action.type) {
        case 'one':
          previous = selected.has(action.id) ? new Set(selected) : null;
          selected = new Set([action.id]); anchor = action.id; break;
        case 'restore': if (previous) { selected = previous; previous = null; } break;
        case 'toggle': toggle(action.id); anchor = action.id; break;
        case 'range': {
          const end = visible.findIndex((asset) => asset.id === action.id);
          const origin = visible.findIndex((asset) => asset.id === anchor);
          const start = origin === -1 ? end : origin;
          if (!action.add) selected.clear();
          visible.slice(Math.min(start,end), Math.max(start,end)+1).forEach(({id}) => selected.add(id));
          if (origin === -1) anchor = action.id;
          break;
        }
        case 'all': selected = new Set(visible.map(({id}) => id)); break;
        case 'clear': selected.clear(); break;
        case 'visible': selected = new Set(visible.filter(({id}) => selected.has(id)).map(({id}) => id)); break;
        case 'box': if (!action.toggle) selected.clear(); action.ids.forEach(toggle); break;
        case 'day':
        case 'month': {
          const group = visible.filter((asset) => action.type === 'day' ? (asset.date?.slice(0,10) ?? null) === action.date : asset.date?.startsWith(action.month));
          const add = group.some(({id})=>!selected.has(id));
          group.forEach(({id})=>add ? selected.add(id) : selected.delete(id));
          break;
        }
      }
      revision++;
      return summary();
    }
    case 'pick_destination': return folder;
    case 'forget_destination': folder = null; return;
    default: return undefined;
  }
}
