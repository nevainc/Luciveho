import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Filter, Folder, JobStatus, PlanInfo, Select, SelectionSummary, Status, Tile, View } from './protocol';

export const native = '__TAURI_INTERNALS__' in window;
export const reference = !native && import.meta.env.DEV && new URLSearchParams(location.search).has('prism');
const browser = !native && import.meta.env.DEV ? import('./browser') : null;

function call<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (browser) return browser.then((test) => test.call(command, args) as T);
  return invoke<T>(command, args);
}

export const api = {
  status: () => call<Status>('status'),
  reconnect: (choice: number | null = null) => call<void>('reconnect', { choice }),
  devices: () => call<string[]>('devices'),
  appleDevicesAvailable: () => call<boolean>('apple_devices_available'),
  installAppleDevices: () => call<void>('install_apple_devices'),
  query: (filter: Filter) => call<View>('query', { filter }),
  page: (view: View, start: number, count: number) => call<Tile[]>('page', { view: view.id, revision: view.revision, start, count }),
  position: (id: string) => call<number | null>('position', { id }),
  select: (view: View, action: Select) => call<SelectionSummary>('select', { action, view: view.id, revision: view.revision }),
  viewport: (ids: string[], sessionId: string, version: number) => call<void>('set_viewport', { ids, sessionId, version }),
  preview: (id: string, large: boolean, sharp = false) => call<ArrayBuffer>('preview', { id, large, sharp }),
  destination: () => call<Folder | null>('pick_destination'),
  forgetDestination: () => call<void>('forget_destination'),
  plan: (token: string, revision: number, byMonth: boolean, allowPartial: boolean) =>
    call<PlanInfo>('plan', { token, revision, byMonth, allowPartial }),
  start: (id: string) => call<void>('start', { id }),
  resume: (id: string) => call<void>('resume', { id }),
  stop: (cancel: boolean) => call<void>('stop_job', { cancel }),
  discard: (id: string) => call<void>('discard', { id }),
  history: () => call<JobStatus[]>('history'),
  clearHistory: () => call<void>('clear_history'),
  openResult: (id: string) => call<void>('open_result', { id }),
};
export async function subscribe(update: (catalogChanged: boolean) => void) {
  if (browser) return (await browser).subscribe(() => update(true));
  if (!native) return () => {};
  const listeners = await Promise.all(['device-state','scan-batch','progress','finished'].map((topic) =>
    listen(topic, () => update(topic !== 'progress'))));
  return () => listeners.forEach((remove) => remove());
}
