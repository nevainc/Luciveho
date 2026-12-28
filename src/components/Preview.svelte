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
  let { id, label = '', large = false, session, className = '', placeholder = false }:
    { id: string; label?: string; large?: boolean; session: string; className?: string; placeholder?: boolean } = $props();
  let src = $state('');
  let phase = $state<'loading'|'ready'|'retry'|'unavailable'>('loading');
  $effect(() => {
    const key = id;
    const full = large;
    const currentSession = session;
    let active = true;
    let url = '';
    let timer: ReturnType<typeof setTimeout>;
    src = '';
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
          phase = 'retry';
          if (String(error).includes('previewRetry') && attempt < 4) {
            timer = setTimeout(enqueue,180 * 2 ** attempt++);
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
    {phase === 'unavailable' ? 'Превью недоступно' : phase === 'retry' ? 'Превью временно недоступно' : 'Загрузка превью…'}
  </span>
{/if}
