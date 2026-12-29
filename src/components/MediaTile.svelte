<script lang="ts">
  import Icon from './Icon.svelte';
  import Preview from './Preview.svelte';
  import { duration } from '../lib/format';
  import type { Tile } from '../lib/protocol';
  let { tile, session, focus, click, open, toggle }:
    { tile: Tile; session: string; focus: boolean; click: (e: MouseEvent) => void; open: () => void; toggle: () => void } = $props();
  let hovered = $state(false);
</script>

<button class={['tile', { chosen: tile.selected }]} data-asset={tile.asset.id} aria-label={tile.asset.name}
  aria-pressed={tile.selected} tabindex={focus ? 0 : -1} onclick={click} ondblclick={open}
  onpointerenter={(event) => hovered = event.pointerType === 'mouse' && event.buttons === 0}
  onpointerleave={() => hovered = false} onpointerdown={() => hovered = false}>
  <Preview id={tile.asset.id} {session} sharpen={hovered && tile.asset.kind === 'photo'} placeholder />
  {#if tile.asset.files > 1 && tile.asset.kind === 'photo'}<span class="motion" aria-label="Live Photo"><Icon name="live" /></span>{/if}
  {#if tile.asset.kind === 'video'}<span class="duration"><Icon name="play" />{tile.asset.duration === null ? 'Видео' : duration(tile.asset.duration)}</span>{/if}
</button>
<button class="tile-mark" tabindex="-1" aria-label={(tile.selected ? 'Снять выбор ' : 'Выбрать ') + tile.asset.name}
  onclick={toggle}><Icon name="check" /></button>
