<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { native } from '../lib/transport';
  import Icon from './Icon.svelte';
  import brand from '../assets/wordmark.svg';
  let { device, devicesOpen, history, showDevices }:
    { device: string | null; devicesOpen: boolean; history: () => void; showDevices: () => void } = $props();

  function windowAction(action: 'minimize' | 'toggleMaximize' | 'close') {
    if (native) void getCurrentWindow()[action]();
  }
</script>

<header class="titlebar" data-tauri-drag-region>
  <img class="brand" src={brand} alt="Luciveho" data-tauri-drag-region />
  <button class="device" onclick={showDevices} aria-haspopup="dialog" aria-expanded={devicesOpen}
    aria-label={device ? device + ' · устройства' : 'Устройства'}>
    <span class="phone" aria-hidden="true">{#if device}<span><Icon name="check" /></span>{/if}</span>
    {device ?? 'Подключение'} <Icon name="down" />
  </button>
  <div class="utilities">
    <button aria-label="История копирования" onclick={history}><Icon name="past" /></button>
    <div class="windows">
      <button aria-label="Свернуть" onclick={() => windowAction('minimize')}><Icon name="min" /></button>
      <button aria-label="Развернуть или восстановить" onclick={() => windowAction('toggleMaximize')}><Icon name="max" /></button>
      <button aria-label="Закрыть" onclick={() => windowAction('close')}><Icon name="x" /></button>
    </div>
  </div>
</header>
