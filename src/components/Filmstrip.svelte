<script lang="ts">
  import { glass } from '../lib/glass';
  import type { Tile } from '../lib/protocol';
  import Preview from './Preview.svelte';
  let { tiles, current, session, navigate }: { tiles: Tile[]; current: string; session: string; navigate: (id: string) => void } = $props();
</script>

<footer class="film" data-glass="9" aria-label="Соседние кадры" {@attach glass}>
  {#each tiles as tile (tile.asset.id)}
    <button title={tile.asset.name} aria-label={tile.asset.name} aria-current={current === tile.asset.id} onclick={() => navigate(tile.asset.id)}>
      <Preview id={tile.asset.id} {session} className={current === tile.asset.id ? 'current' : ''} />
    </button>
  {/each}
</footer>
