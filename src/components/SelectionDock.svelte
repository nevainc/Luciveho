<script lang="ts">
  import { glass } from '../lib/glass';
  import { abbreviate, quantity, size } from '../lib/format';
  import type { Folder, SelectionSummary } from '../lib/protocol';
  import Icon from './Icon.svelte';
  import Preview from './Preview.svelte';
  let { selection, folder, session, busy, choose, copy, visible }:
    { selection: SelectionSummary; folder: Folder | null; session: string; busy: boolean;
      choose: () => void; copy: () => void; visible: () => void } = $props();
</script>

<footer class="dock" data-glass="13" {@attach glass}>
  <div class="selection">
    <span class="stack" aria-hidden="true">{#each selection.samples as id (id)}<Preview {id} {session} />{/each}</span>
    <div><strong>Выбрано {selection.count.toLocaleString('ru')}</strong>
      <small>{quantity(selection.files, ['файл','файла','файлов'])}, {size(selection.bytes)}{selection.unknown ? ' + неизвестно' : ''}</small>
      {#if selection.hidden}<button class="hidden-selection" onclick={visible}>Скрыто {selection.hidden} · оставить видимые</button>{/if}
    </div>
  </div>
  <button class="destination" title={folder?.path ?? 'Выбрать папку'} onclick={choose}>
    <span class="folder" aria-hidden="true"></span><span class="path">{folder ? abbreviate(folder.path) : 'Выбрать папку'}</span><Icon name="down" />
  </button>
  <button class="copy" disabled={busy} onclick={copy}><Icon name="copy" />Скопировать</button>
</footer>
