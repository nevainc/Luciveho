<script lang="ts">
  import Icon from './Icon.svelte';
  import { dateLabel, weekdayLabel } from '../lib/format';
  let { date, select }: { date: string | null; select: () => void } = $props();
</script>

<header class="date">
  <h2>{dateLabel(date)} <span>{weekdayLabel(date)}</span></h2>
  <button class="selectDay" onclick={select}><Icon name="select" />Выбрать день</button>
</header>
