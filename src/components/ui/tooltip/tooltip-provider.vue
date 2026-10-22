<!-- SPDX-License-Identifier: GPL-3.0-or-later
License: GNU GPLv3 or later. See the license file in the project root for more information.
Copyright © 2021 - present Aleksey Hoffman. All rights reserved.
-->

<script setup lang="ts">
import { onMounted, onUnmounted } from 'vue';
import { TooltipProvider, type TooltipProviderProps, useForwardProps } from 'reka-ui';

const props = withDefaults(defineProps<TooltipProviderProps>(), {
  delayDuration: 0,
  ignoreNonKeyboardFocus: true,
  disableHoverableContent: true,
});

const forwarded = useForwardProps(props);

function forwardTooltipOpenEvent(event: Event) {
  if (event.target === document) {
    window.dispatchEvent(new CustomEvent('tooltip.open'));
  }
}

onMounted(() => {
  document.addEventListener('tooltip.open', forwardTooltipOpenEvent);
});

onUnmounted(() => {
  document.removeEventListener('tooltip.open', forwardTooltipOpenEvent);
});
</script>

<template>
  <TooltipProvider v-bind="forwarded">
    <slot />
  </TooltipProvider>
</template>
