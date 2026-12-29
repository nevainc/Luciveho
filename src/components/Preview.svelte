<script module lang="ts">
  const queue: (() => Promise<void>)[] = [];
  const thumbnails = new Map<string, Blob>();
  const thumbnailBudget = 12 * 1024 * 1024;
  let thumbnailBytes = 0;
  let reading = false;

  function remember(key: string, thumbnail: Blob) {
    if (thumbnails.has(key) || thumbnail.size > thumbnailBudget) return;
    while (thumbnailBytes + thumbnail.size > thumbnailBudget || thumbnails.size >= 512) {
      const first = thumbnails.keys().next().value!;
      thumbnailBytes -= thumbnails.get(first)!.size;
      thumbnails.delete(first);
    }
    thumbnails.set(key, thumbnail);
    thumbnailBytes += thumbnail.size;
  }

  async function drain() {
    if (reading) return;
    reading = true;
    try {
      while (queue.length) await queue.shift()!();
    } finally { reading = false; }
  }
</script>

<script lang="ts">
  import { api, native, reference } from '../lib/transport';
  let { id, label = '', large = false, original = false, session, className = '', placeholder = false, sharpen = false }:
    { id: string; label?: string; large?: boolean; original?: boolean; session: string; className?: string; placeholder?: boolean; sharpen?: boolean } = $props();
  let src = $state('');
  let sharpSrc = $state('');
  let image: HTMLImageElement | undefined = $state();
  let phase = $state<'loading'|'ready'|'retry'|'unavailable'>('loading');
  let detail = $state('');
  $effect(() => {
    const key = id;
    const full = large;
    const currentSession = session;
    let active = true;
    let url = '';
    let timer: ReturnType<typeof setTimeout>;
    src = '';
    sharpSrc = '';
    detail = '';
    phase = 'loading';
    let attempt = 0;
    const cacheKey = currentSession + ':' + key;
    const enqueue = () => {
      const read = async () => {
        if (!active) return;
        try {
          const bytes = await api.preview(key,full);
          if (!active || currentSession !== session) return;
          if (!bytes.byteLength) { phase = 'unavailable'; return; }
          const blob = new Blob([bytes], {type:'image/jpeg'});
          if (!full) remember(cacheKey, blob);
          url = URL.createObjectURL(blob);
          src = url;
          phase = 'ready';
        } catch (error) {
          if (!active) return;
          const message = String(error);
          if (message.includes('previewRetry') && attempt < 4) {
            phase = 'retry';
            timer = setTimeout(enqueue,180 * 2 ** attempt++);
          } else {
            phase = 'unavailable';
            if (message.startsWith('originalTooLarge: ') || message.startsWith('originalCodec: ')) {
              detail = message.slice(message.indexOf(': ') + 2);
            }
          }
        }
      };
      if (full) queue.unshift(read); else queue.push(read);
      void drain();
    };
    const cached = full ? undefined : thumbnails.get(cacheKey);
    if (cached) {
      url = URL.createObjectURL(cached);
      src = url;
      phase = 'ready';
    } else enqueue();
    return () => { active = false; clearTimeout(timer); if (url) URL.revokeObjectURL(url); };
  });
  $effect(() => {
    const url = sharpSrc;
    return () => { if (url) URL.revokeObjectURL(url); };
  });
  $effect(() => {
    if (!native || !sharpen || sharpSrc || phase === 'loading' || phase === 'retry') return;
    const key = id;
    const currentSession = session;
    let active = true;
    const timer = setTimeout(() => {
      const ratio = window.devicePixelRatio || 1;
      if (image?.naturalWidth && image.naturalWidth >= image.clientWidth * ratio &&
          image.naturalHeight >= image.clientHeight * ratio) return;
      queue.unshift(async () => {
        if (!active) return;
        try {
          const bytes = await api.preview(key, false, true);
          if (active && currentSession === session && bytes.byteLength) {
            sharpSrc = URL.createObjectURL(new Blob([bytes], {type:'image/jpeg'}));
          }
        } catch { /* Keep the device thumbnail when the sharper version is unavailable. */ }
      });
      void drain();
    }, 350);
    return () => { active = false; clearTimeout(timer); };
  });
  const position = $derived(reference && !large && id === 'p1' ? '30%' : reference && !large && id === 'p2' ? '32%' : '');
</script>

{#if sharpSrc || src}
  <img src={sharpSrc || src} bind:this={image} alt={label} draggable="false" class={className} style:object-position={position || undefined}
    onerror={() => {
      if (sharpSrc) sharpSrc = '';
      else { URL.revokeObjectURL(src); src = ''; phase = 'unavailable'; }
    }} />
{:else if placeholder}
  <span class={large ? 'unavailable' : 'placeholder'} data-preview={phase}>
    {#if original}
      {detail || (phase === 'unavailable' ? 'Оригинал фото недоступен' : phase === 'retry' ? 'Повторяем загрузку оригинала…' : 'Загружаем оригинал фото…')}
    {:else}
      {phase === 'unavailable' ? 'Превью недоступно' : phase === 'retry' ? 'Превью временно недоступно' : 'Загрузка превью…'}
    {/if}
  </span>
{/if}
