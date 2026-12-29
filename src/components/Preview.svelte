<script module lang="ts">
  const queue: (() => Promise<void>)[] = [];
  let reading = false;

  async function drain() {
    if (reading) return;
    reading = true;
    try {
      while (queue.length) await queue.shift()!();
    } finally { reading = false; }
  }
</script>

<script lang="ts">
  import { api, reference } from '../lib/transport';
  let { id, label = '', large = false, original = false, session, className = '', placeholder = false }:
    { id: string; label?: string; large?: boolean; original?: boolean; session: string; className?: string; placeholder?: boolean } = $props();
  let src = $state('');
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
    detail = '';
    phase = 'loading';
    let attempt = 0;
    const enqueue = () => {
      const read = async () => {
        if (!active) return;
        try {
          const bytes = await api.preview(key,full);
          if (!active || currentSession !== session) return;
          if (!bytes.byteLength) { phase = 'unavailable'; return; }
          url = URL.createObjectURL(new Blob([bytes], {type:'image/jpeg'}));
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
    enqueue();
    return () => { active = false; clearTimeout(timer); if (url) URL.revokeObjectURL(url); };
  });
  const position = $derived(reference && !large && id === 'p1' ? '30%' : reference && !large && id === 'p2' ? '32%' : '');
</script>

{#if src}
  <img {src} alt={label} draggable="false" class={className} style:object-position={position || undefined}
    onerror={() => { URL.revokeObjectURL(src); src = ''; phase = 'unavailable'; }} />
{:else if placeholder}
  <span class={large ? 'unavailable' : 'placeholder'} data-preview={phase}>
    {#if original}
      {detail || (phase === 'unavailable' ? 'Оригинал фото недоступен' : phase === 'retry' ? 'Повторяем загрузку оригинала…' : 'Загружаем оригинал фото…')}
    {:else}
      {phase === 'unavailable' ? 'Превью недоступно' : phase === 'retry' ? 'Превью временно недоступно' : 'Загрузка превью…'}
    {/if}
  </span>
{/if}
