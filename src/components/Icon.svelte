<script lang="ts">
  import { icons, type IconName } from './icons';
  let { name }: { name: IconName } = $props();
</script>

<svg class="icon {name}" aria-hidden="true" viewBox="0 0 24 24">
  {@html icons[name]}
</svg>
