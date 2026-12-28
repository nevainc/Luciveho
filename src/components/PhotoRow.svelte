<script lang="ts">
  import type { Tile } from '../lib/protocol';
  import { columns, type Line } from '../lib/layout';
  import MediaTile from './MediaTile.svelte';
  let { line, cells, rowSize, session, focusId, click, open, toggle }:
    { line: Line; cells: (Tile | undefined)[]; rowSize: number; session: string; focusId: string | null;
      click: (id: string, event: MouseEvent) => void; open: (id: string) => void; toggle: (id: string) => void } = $props();
</script>

<ul class="photos" style:grid-template-columns={columns(line,rowSize,cells.map((tile) => tile?.asset.aspect))} style:--row-height={line.height + 'px'}>
  {#each cells as tile, index (tile?.asset.id ?? index)}
    <li>{#if tile}
      <MediaTile {tile} {session} focus={focusId === tile.asset.id} click={(event) => click(tile.asset.id,event)}
        open={() => open(tile.asset.id)} toggle={() => toggle(tile.asset.id)} />
    {:else}<div class="tile tile-loading" aria-hidden="true"><span class="placeholder">Загрузка кадра…</span></div>{/if}</li>
  {/each}
</ul>
