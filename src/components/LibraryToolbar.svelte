<script lang="ts">
  import Icon from './Icon.svelte';
  import type { Kind } from '../lib/protocol';
  let { month, kind, zoom, pickMonth, pickKind, changeZoom, toggleFilter }:
    { month: string; kind: Kind | null; zoom: number; pickMonth: () => void; pickKind: (kind: Kind | null) => void; changeZoom: (value: number) => void; toggleFilter: () => void } = $props();
</script>

<div class="toolbar">
  <h1><button class="month-button" onclick={pickMonth} aria-label={'Перейти к месяцу · ' + month}>{month}<Icon name="down" /></button></h1>
  <div class="kinds" aria-label="Тип медиа">
    <button class={{ active: kind === null }} aria-pressed={kind === null} onclick={() => pickKind(null)}><Icon name="grid" />Все</button>
    <button class={{ active: kind === 'photo' }} aria-pressed={kind === 'photo'} onclick={() => pickKind('photo')}><Icon name="photo" />Фото</button>
    <button class={{ active: kind === 'video' }} aria-pressed={kind === 'video'} onclick={() => pickKind('video')}><Icon name="video" />Видео</button>
  </div>
  <div class="tools">
    <div class="zoom">
      <button onclick={() => changeZoom(zoom - 1)} aria-label="Уменьшить миниатюры"><Icon name="zoomout" /></button>
      <input class="rail" type="range" min="1" max="7" value={zoom} style:background={`linear-gradient(90deg,#6a6b71 ${(zoom - 1) / 6 * 100}%,#dadbe0 0)`}
        aria-label="Размер миниатюр" oninput={(e) => changeZoom(e.currentTarget.valueAsNumber)} />
      <button onclick={() => changeZoom(zoom + 1)} aria-label="Увеличить миниатюры"><Icon name="zoomin" /></button>
    </div>
    <button class="adjust" aria-label="Фильтры и настройки копирования" onclick={toggleFilter}><Icon name="filter" /></button>
  </div>
</div>
