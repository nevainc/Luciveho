<script lang="ts">
  import { api, reference } from '../lib/transport';
  let { id, label = '', large = false, session, className = '', placeholder = false }:
    { id: string; label?: string; large?: boolean; session: string; className?: string; placeholder?: boolean } = $props();
  let src = $state('');
  let unavailable = $state(false);
  $effect(() => {
    const key = id;
    const full = large;
    const currentSession = session;
    let active = true;
    let url = '';
    src = '';
    unavailable = false;
    api.preview(key,full).then((bytes) => {
      if (!active || currentSession !== session) return;
      if (!bytes.byteLength) { unavailable = true; return; }
      url = URL.createObjectURL(new Blob([bytes], {type:'image/jpeg'}));
      src = url;
    }).catch(() => { if (active) unavailable = true; });
    return () => { active = false; if (url) URL.revokeObjectURL(url); };
  });
  const position = $derived(reference && !large && id === 'p1' ? '30%' : reference && !large && id === 'p2' ? '32%' : '');
</script>

{#if src}
  <img {src} alt={label} draggable="false" class={className} style:object-position={position || undefined} />
{:else if placeholder && unavailable}
  <span class={large ? 'unavailable' : 'placeholder'}>Превью недоступно</span>
{/if}
