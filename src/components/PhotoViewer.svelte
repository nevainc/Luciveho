<script lang="ts">
  import Icon from './Icon.svelte';
  import Preview from './Preview.svelte';
  import Filmstrip from './Filmstrip.svelte';
  import { dateLabel, size } from '../lib/format';
  import { glass } from '../lib/glass';
  import type { Tile } from '../lib/protocol';
  let { tile, tiles, session, close, navigate, step, toggle }:
    { tile: Tile; tiles: Tile[]; session: string; close: () => void; navigate: (id: string) => void; step: (delta: number) => void; toggle: () => void } = $props();
  let contain = $state(true);
  let info = $state(false);
</script>

<div class="viewer">
  <Preview id={tile.asset.id} {session} label={tile.asset.name} original={tile.asset.kind === 'photo'}
    large placeholder className={'shot' + (contain ? ' contain' : '')} />
  <header class="onPhoto">
    <button data-glass="5" class="backToGrid" onclick={close} {@attach glass}><Icon name="left" /><span>Медиатека</span></button>
    <div class="caption"><strong>{dateLabel(tile.asset.date,true)}</strong><small>{tile.asset.date?.slice(11,16)}</small></div>
    <div class="inspector">
      <div data-glass="5" class="imageTools" {@attach glass}>
        <button aria-pressed={contain} aria-label="Показать кадр целиком" onclick={() => contain = !contain}><Icon name="zoomin" /></button>
        <button aria-expanded={info} aria-label="Сведения о файле" onclick={() => info = !info}><Icon name="info" /></button>
      </div>
      <button data-glass="5" class="marked" aria-label="Выбрать кадр" aria-pressed={tile.selected} onclick={toggle} {@attach glass}><Icon name="check" /></button>
    </div>
  </header>
  {#if info}<aside class="inspector-info">{tile.asset.name}<br />{tile.asset.unknown ? 'Размер неизвестен' : size(tile.asset.bytes)}<br />{tile.asset.dateSource ?? ''}</aside>{/if}
  <button data-glass="5" class="prev" aria-label="Предыдущий кадр" onclick={() => step(-1)} {@attach glass}><Icon name="left" /></button>
  <button data-glass="5" class="next" aria-label="Следующий кадр" onclick={() => step(1)} {@attach glass}><Icon name="right" /></button>
  <Filmstrip {tiles} current={tile.asset.id} {session} {navigate} />
</div>
