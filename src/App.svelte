<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, reference, subscribe } from './lib/transport';
  import { refraction, useRefraction } from './lib/glass';
  import { clamp, columns, lineAt, makeLayout, positionLine } from './lib/layout';
  import { monthLabel, quantity, size } from './lib/format';
  import type { Filter, JobStatus, Kind, PlanInfo, Select, SelectionSummary, Status, Tile, View } from './lib/protocol';
  import TitleBar from './components/TitleBar.svelte';
  import LibraryToolbar from './components/LibraryToolbar.svelte';
  import DayHeader from './components/DayHeader.svelte';
  import PhotoRow from './components/PhotoRow.svelte';
  import SelectionDock from './components/SelectionDock.svelte';
  import PhotoViewer from './components/PhotoViewer.svelte';

  const empty: SelectionSummary = { revision: 0, tracksNew: false, count: 0, files: 0, bytes: '0', hidden: 0, unknown: 0, samples: [] };
  let status = $state<Status>({ sessionId:'', sequence:0, state:'waiting', device:null, destination:null, job:null });
  let filter = $state<Filter>({ kind:null, newOnly:false });
  let view = $state<View>();
  let selection = $state<SelectionSummary>(empty);
  let page = $state.raw<Map<number,Tile>>(new Map());
  let gallery: HTMLElement;
  let ledger: HTMLDivElement;
  let dialog: HTMLDialogElement;
  let scroll = $state(0);
  let height = $state(700);
  let width = $state(1366);
  let windowWidth = $state(window.innerWidth);
  let zoom = $state(4);
  let focusId = $state<string | null>(null);
  let current = $state<Tile | null>(null);
  let film = $state<Tile[]>([]);
  let submenu = $state<'calendar'|'filter'|null>(null);
  let modal = $state<'history'|'plan'|'devices'|'apple'|'discard'|null>(null);
  let offerApple = $state(false);
  let accessChecks = 0;
  let jobs = $state<JobStatus[]>([]);
  let deviceChoices = $state<string[]>([]);
  let plan = $state<PlanInfo>();
  let byMonth = $state(false);
  let partial = $state(false);
  let optics = $state(refraction);
  let notice = $state('');
  let dismissedJob = $state<string | null>(null);
  let actionPending = $state(false);
  let waitingForScan = $state(false);
  let rectangle = $state<{x:number;y:number;w:number;h:number} | null>(null);
  let boxOrigin: { x:number; y:number; scroll:number; toggle:boolean; pointer:number; view:View } | null = null;
  let deferView = false;
  let stopSignal = $state<'pause'|'cancel'|null>(null);
  let discarded = $state<JobStatus>();
  let boxPoint: { x:number; y:number } | null = null;
  let boxFrame = 0;
  let queryVersion = 0;
  let pageVersion = 0;
  let pageKey = '';
  let runningUpdate = false;
  let refreshAgain = false;
  let previewRequest = 0;
  let selectionQueue = Promise.resolve();
  let restoreFrame = false;
  let referenceOpened = false;
  let activeScopes = $derived(status.job?.state === 'running' || status.job?.state === 'queued');
  let layout = $derived(makeLayout(view?.days ?? [],width,windowWidth,zoom));
  let lines = $derived(layout.lines);
  let first = $derived(Math.max(0,lineAt(lines,scroll - 280)));
  let last = $derived(Math.max(first,lineAt(lines,scroll + height + 320)));
  let viewport = $derived(lines.slice(first,last + 1));
  let atTop = $derived(lines[lineAt(lines,scroll)]);
  let month = $derived(view?.count ? monthLabel(atTop?.day.date ?? null) : 'Медиатека');
  let months = $derived(Array.from(new Set((view?.days ?? []).map(({date}) => date?.slice(0,7) ?? ''))));
  let layoutMode = $derived(optics ? 'refraction' : 'frost');

  function showError(error: unknown) {
    notice = typeof error === 'string' ? error : error instanceof Error ? error.message : String(error);
  }

  function dimensions() {
    if (!gallery || !ledger) return;
    const rect = ledger.getBoundingClientRect();
    const row = lines.find((line) => line.count > 0 && line.top + line.height > scroll);
    const anchor = row && page.get(row.start)?.asset.id;
    const offset = row ? scroll - row.top : 0;
    height = gallery.clientHeight;
    width = Math.max(100,rect.width);
    windowWidth = window.innerWidth;
    if (anchor) void restoreAnchor(anchor,offset);
  }

  async function restoreAnchor(id: string, offset: number) {
    const position = await api.position(id);
    if (position === null) return;
    await tick();
    const row = positionLine(lines,position);
    if (row && gallery) { gallery.scrollTop = row.top + offset; scroll = gallery.scrollTop; }
  }

  function scrolled() { if (gallery) scroll = gallery.scrollTop; }

  async function readView(preserve = true) {
    if (boxOrigin) { deferView = true; return; }
    const id = ++queryVersion;
    const row = lines.slice(Math.max(0,lineAt(lines,scroll))).find((row) => row.count > 0);
    const anchor = preserve && row ? page.get(row.start)?.asset.id : null;
    const offset = row ? scroll - row.top : 0;
    const next = await api.query({ ...filter });
    if (id !== queryVersion) return;
    if (!view || view.id !== next.id || view.revision !== next.revision) {
      view = next;
      pageKey = '';
      if (!preserve) { page = new Map(); gallery?.scrollTo(0,0); scroll = 0; }
      if (anchor) await restoreAnchor(anchor,offset);
    }
    selection = next.selection;
    if (reference && !referenceOpened && new URLSearchParams(location.search).has('viewer') && next.count > 1) {
      referenceOpened = true;
      void open('p1');
    }
  }

  async function refresh() {
    if (runningUpdate) { refreshAgain = true; return; }
    runningUpdate = true;
    try {
      do {
        refreshAgain = false;
        const next = await api.status();
        if (next.sessionId !== status.sessionId || (!next.device && status.device)) {
          closeViewer(false);
          page = new Map();
          pageKey = '';
          focusId = null;
        }
        if (next.state !== status.state && ['waiting','access'].includes(next.state)) {
          accessChecks++;
          if (accessChecks >= 2 && !offerApple) {
            void api.appleDevicesAvailable().then((available) => { offerApple = available; }).catch(() => {});
          }
        }
        status = next;
        if (next.job?.state !== 'running') stopSignal = null;
        await readView();
        if (waitingForScan && next.state === 'ready') {
          waitingForScan = false;
          notice = '';
          void prepare();
        } else if (waitingForScan && next.state === 'partial') {
          waitingForScan = false;
          notice = 'Обход прерван. Можно повторить подключение или скопировать найденные кадры.';
        }
      } while (refreshAgain);
    } catch (error) { showError(error); }
    finally { runningUpdate = false; }
  }

  onMount(() => {
    let dispose: (() => void) | undefined;
    let active = true;
    void subscribe(() => { if (active) void refresh(); }).then((fn) => { if (active) dispose = fn; else fn(); }).catch(showError);
    void refresh();
    const observer = new ResizeObserver(dimensions);
    observer.observe(gallery);
    dimensions();
    return () => { active = false; dispose?.(); observer.disconnect(); cancelAnimationFrame(boxFrame); };
  });

  async function readTiles(currentView: View, visible: typeof viewport, samples: string[]) {
    const start = visible[0]?.start ?? 0;
    const end = visible.at(-1);
    const count = end ? end.start + end.count - start : 0;
    const key = [currentView.id,currentView.revision,start,count,selection.revision,status.sessionId].join(':');
    if (count < 1 || key === pageKey) return;
    pageKey = key;
    const token = ++pageVersion;
    try {
      const tiles = await api.page(currentView,start,count);
      if (token !== pageVersion) return;
      await api.viewport([...tiles.map((tile) => tile.asset.id),...samples,...film.map((tile) => tile.asset.id)]);
      if (token !== pageVersion) return;
      page = new Map(tiles.map((tile,index) => [start + index,tile]));
      if (restoreFrame) {
        restoreFrame = false;
        await tick();
        if (focusId) focusTile(focusId);
      }
    } catch { if (token === pageVersion) pageKey = ''; }
  }

  $effect(() => {
    if (view) void readTiles(view,viewport,selection.samples);
  });

  $effect(() => {
    if (modal && dialog && !dialog.open) dialog.showModal();
    else if (!modal && dialog?.open) dialog.close();
  });

  function select(action: Select) {
    const active = view;
    if (!active) return selectionQueue;
    selectionQueue = selectionQueue.then(async () => {
      selection = await api.select(active,action);
      if (current) {
        const pos = await api.position(current.asset.id);
        const row = pos !== null ? (await api.page(active,pos,1))[0] : null;
        if (row) current = row;
      }
    }).catch(showError);
    return selectionQueue;
  }

  function click(id: string, event: MouseEvent) {
    focusId = id;
    const multi = event.ctrlKey || event.metaKey;
    if (event.detail > 1 && !event.shiftKey && !multi) return;
    void select(event.shiftKey ? {type:'range',id,add:multi} : multi ? {type:'toggle',id} : {type:'one',id});
  }

  function focusTile(id: string) {
    const element = gallery.querySelector<HTMLButtonElement>('[data-asset="' + CSS.escape(id) + '"]');
    element?.focus({preventScroll:true});
  }

  async function open(id: string) {
    const active = view;
    if (!active) return;
    const token = ++previewRequest;
    const pos = await api.position(id);
    if (pos === null || token !== previewRequest) return;
    const group = active.days.find((day) => pos >= day.start && pos < day.start + day.count);
    const start = group ? Math.max(group.start, Math.min(pos - 4,group.start + group.count - 10)) : Math.max(0,pos - 4);
    const count = group ? Math.min(10,group.start + group.count - start) : 10;
    const tiles = await api.page(active,start,count);
    if (token !== previewRequest) return;
    const target = tiles.find((tile) => tile.asset.id === id);
    if (!target) return;
    await api.viewport([...tiles.map((tile) => tile.asset.id),...Array.from(page.values(), (tile) => tile.asset.id),...selection.samples]);
    if (token !== previewRequest) return;
    film = tiles;
    current = target;
    await tick();
    document.querySelector<HTMLButtonElement>('.backToGrid')?.focus({preventScroll:true});
  }

  async function doubleClick(id: string) {
    await select({type:'restore'});
    await open(id);
  }

  async function step(delta: number) {
    if (!current || !view) return;
    const pos = await api.position(current.asset.id);
    if (pos === null || pos + delta < 0 || pos + delta >= view.count) return;
    const [tile] = await api.page(view,pos + delta,1);
    if (tile) await open(tile.asset.id);
  }

  function closeViewer(restore = true) {
    previewRequest++;
    current = null;
    film = [];
    if (!restore) return;
    void tick().then(() => focusId ? focusTile(focusId) : gallery?.focus());
  }

  async function moveFocus(delta: number, extending: boolean, add: boolean) {
    if (!view?.count || !gallery) return;
    const pos = focusId ? await api.position(focusId) : null;
    const next = clamp(0,(pos ?? (delta > 0 ? -1 : 0)) + delta,view.count - 1);
    const [tile] = await api.page(view,next,1);
    if (!tile) return;
    focusId = tile.asset.id;
    const line = positionLine(lines,next);
    if (line && (line.top < scroll || line.top + line.height > scroll + height - 90)) {
      gallery.scrollTop = Math.max(0,line.top - 15);
      scroll = gallery.scrollTop;
    }
    if (extending) void select({type:'range',id:tile.asset.id,add});
    restoreFrame = true;
    await tick();
    focusTile(tile.asset.id);
  }

  function keys(event: KeyboardEvent) {
    if (event.defaultPrevented || modal || event.target instanceof HTMLInputElement ||
        event.target instanceof HTMLTextAreaElement || event.target instanceof HTMLSelectElement) return;
    const multi = event.ctrlKey || event.metaKey;
    if (current) {
      if (event.key === 'Escape') { event.preventDefault(); closeViewer(); }
      else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
        event.preventDefault(); void step(event.key === 'ArrowLeft' ? -1 : 1);
      } else if (multi && event.code === 'Space') {
        event.preventDefault(); void select({type:'toggle',id:current.asset.id});
      }
      return;
    }
    if (!gallery?.contains(document.activeElement)) return;
    if (multi && event.key.toLowerCase() === 'a') { event.preventDefault(); void select({type:'all'}); return; }
    if (event.key === 'Escape') { event.preventDefault(); void select({type:'clear'}); return; }
    if (multi && event.code === 'Space' && focusId) { event.preventDefault(); void select({type:'toggle',id:focusId}); return; }
    if (event.key === 'Enter' && focusId) { event.preventDefault(); void open(focusId); return; }
    const moves: Record<string,number> = { ArrowLeft:-1,ArrowRight:1,ArrowUp:-layout.rowSize,ArrowDown:layout.rowSize };
    if (event.key in moves) { event.preventDefault(); void moveFocus(moves[event.key],event.shiftKey,multi); }
  }

  function beginBox(event: PointerEvent) {
    if (!view || event.button !== 0 || (event.target as Element).closest('button')) return;
    boxOrigin = {x:event.clientX,y:event.clientY,scroll,toggle:event.ctrlKey || event.metaKey,pointer:event.pointerId,view};
  }

  function frameBox() {
    if (!boxOrigin || !boxPoint) return;
    const rect = gallery.getBoundingClientRect();
    const point = boxPoint;
    if (point.y > rect.bottom - 42) gallery.scrollTop += 18;
    else if (point.y < rect.top + 42) gallery.scrollTop -= 18;
    const y = boxOrigin.y + boxOrigin.scroll - gallery.scrollTop;
    const lowX = Math.min(boxOrigin.x,point.x);
    const highX = Math.max(boxOrigin.x,point.x);
    const lowY = Math.max(rect.top, Math.min(y,point.y));
    const highY = Math.min(rect.bottom, Math.max(y,point.y));
    rectangle = {x:lowX,y:lowY,w:highX-lowX,h:Math.max(0,highY-lowY)};
    boxFrame = requestAnimationFrame(frameBox);
  }

  function moveBox(event: PointerEvent) {
    if (!boxOrigin || boxOrigin.pointer !== event.pointerId) return;
    if (!boxPoint && Math.hypot(event.clientX - boxOrigin.x,event.clientY - boxOrigin.y) < 5) return;
    if (!boxPoint) boxFrame = requestAnimationFrame(frameBox);
    boxPoint = {x:event.clientX,y:event.clientY};
  }

  async function endBox(event: PointerEvent) {
    if (!boxOrigin || boxOrigin.pointer !== event.pointerId) return;
    const origin = boxOrigin;
    const point = boxPoint;
    cancelAnimationFrame(boxFrame);
    boxPoint = null; rectangle = null;
    try {
      if (!point || event.type !== 'pointerup') return;
      const rect = ledger.getBoundingClientRect();
      const highY = point.y - rect.top;
      const lowY = origin.y - rect.top + origin.scroll - gallery.scrollTop;
      const intersecting = lines.slice(Math.max(0,lineAt(lines,Math.min(lowY,highY))),
        lineAt(lines,Math.max(lowY,highY)) + 1).filter((line) => line.count > 0);
      if (!intersecting.length) return;
      const lowX = Math.min(origin.x,point.x);
      const highX = Math.max(origin.x,point.x);
      const ids: string[] = [];
      const start = intersecting[0].start;
      const final = intersecting.at(-1)!;
      const end = final.start + final.count;
      const loaded = new Map<number,Tile>();
      for (let cursor = start; cursor < end; cursor += 300) {
        const tiles = await api.page(origin.view,cursor,Math.min(300,end-cursor));
        tiles.forEach((tile,index) => loaded.set(cursor+index,tile));
      }
      for (const line of intersecting) {
        const cells = Array.from({length:line.count},(_,i) => loaded.get(line.start+i));
        const weights = columns(line,layout.rowSize,cells.map((tile) => tile?.asset.aspect)).split(' ').map(parseFloat);
        const unit = (width - layout.gap * (weights.length - 1)) / weights.reduce((sum,n) => sum + n,0);
        let x = rect.left;
        for (const [index,tile] of cells.entries()) {
          const right = x + unit * weights[index];
          if (tile && x <= highX && right >= lowX) ids.push(tile.asset.id);
          x = right + layout.gap;
        }
      }
      await select({type:'box',ids,toggle:origin.toggle});
    } catch (error) { showError(error); }
    finally {
      boxOrigin = null;
      if (deferView) { deferView = false; void readView().catch(showError); }
    }
  }

  async function stop(cancel: boolean) {
    stopSignal = cancel ? 'cancel' : 'pause';
    try { await api.stop(cancel); }
    catch (error) { stopSignal = null; showError(error); }
  }

  function changeZoom(value: number) {
    const row = lines.slice(Math.max(0,lineAt(lines,scroll))).find((line) => line.count > 0);
    const id = row ? page.get(row.start)?.asset.id : undefined;
    const offset = row ? scroll - row.top : 0;
    zoom = clamp(1,value,7);
    if (id) void restoreAnchor(id,offset);
  }

  function filterKind(kind: Kind | null) {
    filter = {...filter,kind};
    void readView(false).catch(showError);
  }

  function jump(key: string) {
    const line = lines.find((line) => (line.day.date?.slice(0,7) ?? '') === key);
    if (line && gallery) gallery.scrollTop = line.top;
    submenu = null;
    gallery?.focus({preventScroll:true});
  }

  async function choose() {
    try {
      const folder = await api.destination();
      if (folder) { status = {...status,destination:folder}; await readView(); }
      return folder;
    } catch (error) { showError(error); return null; }
  }

  async function prepare() {
    if (actionPending) return;
    actionPending = true;
    try {
      await selectionQueue;
      if (status.state === 'scanning' && selection.tracksNew && !partial) {
        waitingForScan = true;
        notice = 'После обхода можно будет подтвердить весь найденный состав.';
        return;
      }
      const folder = status.destination ?? await choose();
      if (!folder) return;
      plan = await api.plan(folder.token,selection.revision,byMonth,partial);
      modal = 'plan';
    } catch (error) { showError(error); }
    finally { actionPending = false; }
  }

  async function start() {
    if (!plan || actionPending) return;
    actionPending = true;
    try {
      await api.start(plan.id);
      dismissedJob = null;
      modal = null;
      await refresh();
    } catch (error) { modal = null; showError(error); }
    finally { actionPending = false; }
  }

  async function resume(id: string) {
    try { await api.resume(id); modal = null; dismissedJob = null; await refresh(); }
    catch (error) { modal = null; showError(error); }
  }

  async function history() {
    try { jobs = await api.history(); modal = 'history'; }
    catch (error) { showError(error); }
  }

  async function reconnect() {
    try {
      const choices = await api.devices();
      if (choices.length > 1) { deviceChoices = choices; modal = 'devices'; }
      else { await api.reconnect(); }
    } catch (error) { showError(error); }
  }

  const messages: Record<string,string> = {
    waiting:'Подключите iPhone кабелем передачи данных', discovering:'Ищем подключённый iPhone…',
    opening:'Проверяем доступ к снимкам…', ready:'Нет доступных кадров', scanning:'Читаем медиатеку…',
    partial:'Медиатека прочитана частично', choose:'Выберите устройство', busy:'Закройте другой импорт и повторите подключение', access:'Разблокируйте iPhone и проверьте запрос «Доверять»',
  };
  const jobNames: Record<string,string> = {
    running:'Копирование', queued:'Подготовка', paused:'Копирование приостановлено',
    interrupted:'Копирование прервано', finished:'Результат копирования', cancelled:'Копирование отменено',
  };
</script>

<svelte:window onkeydown={keys} onpointermove={moveBox} onpointerup={endBox} onpointercancel={endBox} />

<div class="workspace" data-material={layoutMode} data-session={status.sessionId}>
  <div class="chrome">
    <TitleBar device={status.device} {history} {reconnect} />
    <LibraryToolbar {month} kind={filter.kind} {zoom} pickMonth={() => submenu = submenu === 'calendar' ? null : 'calendar'}
      pickKind={filterKind} {changeZoom} toggleFilter={() => submenu = submenu === 'filter' ? null : 'filter'} />
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard selection starts in the scroll region) -->
  <main class="gallery" aria-label="Медиатека" tabindex="0" bind:this={gallery} onscroll={scrolled} onpointerdown={beginBox}>
    <div class="ledger" bind:this={ledger} style:height={layout.height + 'px'}>
      {#each viewport as line (line.row === -1 ? 'day-' + line.day.date : line.day.date + '/' + line.row)}
        <div class="virtual-line" style:top={line.top + 'px'}>
          {#if line.row === -1}
            <DayHeader date={line.day.date} select={() => void select({type:'day',date:line.day.date})} />
          {:else}
            <PhotoRow {line} cells={Array.from({length:line.count},(_,i) => page.get(line.start + i))}
              rowSize={layout.rowSize} session={status.sessionId} {focusId} {click} open={doubleClick}
              toggle={(id) => void select({type:'toggle',id})} />
          {/if}
        </div>
      {/each}
    </div>
    {#if !view?.count}
      <div class="empty"><strong>{messages[status.state] ?? 'Медиатека недоступна'}</strong>
        {#if ['waiting','access','busy','choose','partial'].includes(status.state)}<button onclick={reconnect}>Повторить подключение</button>{/if}
        {#if offerApple && ['waiting','access'].includes(status.state)}<button onclick={() => modal = 'apple'}>Установить Apple Devices</button>{/if}
      </div>
    {/if}
  </main>
  {#if status.state === 'partial' || status.state === 'scanning' && view?.count}
    <span class="scan-state" role="status">{messages[status.state]}</span>
  {/if}
  {#if selection.count && !current}
    <SelectionDock {selection} folder={status.destination} session={status.sessionId} busy={activeScopes || actionPending}
      {choose} copy={prepare} visible={() => void select({type:'visible'})} />
  {/if}
</div>

{#if submenu === 'calendar'}
  <div class="popover calendar">
    {#each months as key (key)}
      <div><button onclick={() => jump(key)}>{monthLabel(key ? key + '-01' : null)}</button>
        {#if key}<button aria-label={'Выбрать месяц ' + monthLabel(key + '-01')} onclick={() => void select({type:'month',month:key})}>Выбрать</button>{/if}
      </div>
    {/each}
  </div>
{:else if submenu === 'filter'}
  <div class="popover filter-panel">
    <label><input type="checkbox" checked={filter.newOnly} onchange={(e) => {filter = {...filter,newOnly:e.currentTarget.checked}; void readView(false);}} /> Ещё не копировались</label>
    <label><input type="checkbox" checked={filter.kind === 'sidecar'}
      onchange={(e) => filterKind(e.currentTarget.checked ? 'sidecar' : null)} /> Сопутствующие файлы</label>
    <label><input type="checkbox" bind:checked={byMonth} /> Папки по годам и месяцам</label>
    <label><input type="checkbox" bind:checked={partial} /> Только найденные сейчас</label>
    <label><input type="checkbox" checked={optics} onchange={(e) => {optics = e.currentTarget.checked; useRefraction(optics);}} /> Преломление стекла</label>
    <label>Размер миниатюр <input type="range" min="1" max="7" value={zoom} oninput={(e) => changeZoom(e.currentTarget.valueAsNumber)} /></label>
    {#if status.destination}<button onclick={async () => {await api.forgetDestination(); await refresh();}}>Забыть папку</button>{/if}
    <button onclick={() => submenu = null}>Готово</button>
  </div>
{/if}

{#if current && !modal}
  <PhotoViewer tile={current} tiles={film} session={status.sessionId} close={() => closeViewer()} navigate={open}
    {step} toggle={() => {if (current) void select({type:'toggle',id:current.asset.id});}} />
{/if}
{#if rectangle}<div class="selection-box" style:left={rectangle.x + 'px'} style:top={rectangle.y + 'px'} style:width={rectangle.w + 'px'} style:height={rectangle.h + 'px'}></div>{/if}

{#if status.job && !current && (activeScopes || dismissedJob !== status.job.id)}
  {const job = $derived(status.job)}
  <aside class="job-panel dialog-card" aria-label="Задание копирования" aria-live="polite">
    <strong>{stopSignal === 'pause' ? 'Пауза после текущего файла' : stopSignal === 'cancel' ? 'Останавливаем копирование…' : jobNames[job.state] ?? job.state}</strong>
    <p>{job.completeItems} из {job.items} объектов · {job.copied + job.existing} из {job.files} файлов · {size(job.bytes)}</p>
    <p>Скопировано {job.copied} · Уже есть {job.existing} · Ошибок {job.failed}</p>
    {#if job.unknown}<p>Размер на iPhone неизвестен: {job.unknown}</p>{/if}
    {#if job.partialItems}<p>Неполных комплектов: {job.partialItems}</p>{/if}
    {#each job.errors as error}<p>{error}</p>{/each}
    <div class="job-actions">
      {#if activeScopes}
        <button disabled={!!stopSignal} onclick={() => stop(false)}>Пауза</button>
        <button disabled={stopSignal === 'cancel'} onclick={() => stop(true)}>Отменить</button>
      {:else}
        {#if job.copied + job.existing < job.files && job.state !== 'cancelled'}
          <button onclick={() => resume(job.id)}>{job.state === 'finished' ? 'Повторить неудачные' : 'Возобновить'}</button>
          <button onclick={() => { discarded = job; modal = 'discard'; }}>Отменить остаток</button>
        {/if}
        <button onclick={() => api.openResult(job.id).catch(showError)}>Открыть папку</button>
        <button onclick={() => dismissedJob = job.id}>Закрыть итог</button>
      {/if}
    </div>
  </aside>
{/if}

{#if notice}
  <aside class="notice dialog-card" role="alert"><p>{notice}</p><button onclick={() => { notice = ''; waitingForScan = false; }}>Закрыть</button></aside>
{/if}

<dialog class="dialog-card" bind:this={dialog} oncancel={() => modal = null} aria-label="Luciveho">
  {#if modal === 'plan' && plan}
    <h2>Подтвердите копирование</h2>
    <p class="full-path">{plan.path}</p>
    <p>{quantity(plan.selection.count,['объект','объекта','объектов'])} · {quantity(plan.selection.files,['файл','файла','файлов'])} · {size(plan.selection.bytes)}{plan.selection.unknown ? ' + неизвестно' : ''}</p>
    {#if plan.selection.hidden}<p>Включено скрытых текущим фильтром: {plan.selection.hidden}.</p>{/if}
    {#if plan.incomplete}<p>Копирование охватывает найденные кадры. Обход ещё не завершён или был прерван.</p>{/if}
    <div class="job-actions"><button onclick={() => modal = null}>Назад</button><button class="primary" onclick={start} disabled={actionPending}>Начать копирование</button></div>
  {:else if modal === 'history'}
    <h2>История копирования</h2>
    {#each jobs as job (job.id)}
      <div class="entry"><strong>{jobNames[job.state] ?? job.state} · {job.completeItems} из {job.items}</strong>
        <span class="full-path">{job.path}</span>
        <div class="job-actions">
          <button onclick={() => api.openResult(job.id).catch(showError)}>Открыть папку</button>
          {#if job.copied + job.existing < job.files && !activeScopes && job.state !== 'cancelled'}
            <button onclick={() => resume(job.id)}>Возобновить</button>
            <button onclick={() => { discarded = job; modal = 'discard'; }}>Отменить остаток</button>
          {/if}
        </div>
      </div>
    {:else}<p>Сохранённых заданий пока нет.</p>{/each}
    <div class="job-actions"><button onclick={() => modal = null}>Закрыть</button>
      {#if jobs.length}<button onclick={async () => {await api.clearHistory(); jobs = await api.history();}}>Очистить завершённую историю</button>{/if}
    </div>
  {:else if modal === 'discard' && discarded}
    <h2>Отменить оставшееся копирование?</h2>
    <p>{discarded.files - discarded.copied - discarded.existing} файлов осталось в очереди. Готовые копии останутся в выбранной папке.</p>
    <div class="job-actions">
      <button onclick={() => modal = null}>Назад</button>
      <button class="primary" onclick={async () => {
        if (!discarded) return;
        try { await api.discard(discarded.id); modal = null; await refresh(); }
        catch (error) { modal = null; showError(error); }
      }}>Отменить остаток</button>
    </div>
  {:else if modal === 'apple'}
    <h2>Установить Apple Devices?</h2>
    <p>Откроется штатная установка из Microsoft Store. Если понадобится подтверждение, его покажет Windows.</p>
    <div class="job-actions">
      <button onclick={() => modal = null}>Назад</button>
      <button class="primary" onclick={() => { modal = null; void api.installAppleDevices().catch(showError); }}>Установить</button>
    </div>
  {:else if modal === 'devices'}
    <h2>Устройства</h2>
    <div class="job-actions">
      {#each deviceChoices as device,index}<button onclick={() => {modal = null; void api.reconnect(index);}}>{device}</button>{/each}
      <button onclick={() => modal = null}>Закрыть</button>
    </div>
  {/if}
</dialog>
