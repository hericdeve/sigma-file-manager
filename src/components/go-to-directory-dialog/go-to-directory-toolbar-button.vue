<!-- SPDX-License-Identifier: GPL-3.0-or-later
License: GNU GPLv3 or later. See the license file in the project root for more information.
Copyright © 2021 - present Aleksey Hoffman. All rights reserved.
-->

<script setup lang="ts">
import { useI18n } from 'vue-i18n';
import { FolderSearchIcon } from '@lucide/vue';
import { Button } from '@/components/ui/button';
import { Tooltip, TooltipTrigger, TooltipContent } from '@/components/ui/tooltip';
import { ContextMenuShortcut } from '@/components/ui/context-menu';
import { useGoToDirectoryDialogStore } from '@/stores/runtime/go-to-directory-dialog';
import { useShortcutsStore } from '@/stores/runtime/shortcuts';

const { t } = useI18n();
const goToDirectoryDialogStore = useGoToDirectoryDialogStore();
const shortcutsStore = useShortcutsStore();

function handleClick() {
  goToDirectoryDialogStore.toggle();
}
</script>

<template>
  <div class="go-to-directory-toolbar-button animate-fade-in">
    <Tooltip>
      <TooltipTrigger as-child>
        <Button
          variant="ghost"
          size="icon"
          class="go-to-directory-toolbar-button__button"
          :class="{ 'go-to-directory-toolbar-button__button--active': goToDirectoryDialogStore.isOpen }"
          @click="handleClick"
        >
          <FolderSearchIcon
            :size="16"
            class="go-to-directory-toolbar-button__icon"
          />
        </Button>
      </TooltipTrigger>
      <TooltipContent>
        <div class="go-to-directory-toolbar-button__tooltip-row">
          {{ t('shortcuts.goToDirectory') }}
          <ContextMenuShortcut>{{ shortcutsStore.getShortcutLabel('goToDirectory') }}</ContextMenuShortcut>
        </div>
      </TooltipContent>
    </Tooltip>
  </div>
</template>

<style scoped>
.go-to-directory-toolbar-button :deep(.sigma-ui-button) {
  width: 28px;
  height: 28px;
}

.go-to-directory-toolbar-button__icon {
  stroke: hsl(var(--foreground) / 50%);
}

.go-to-directory-toolbar-button__tooltip-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.go-to-directory-toolbar-button__button--active {
  background-color: hsl(var(--secondary));
}

.go-to-directory-toolbar-button__button--active .go-to-directory-toolbar-button__icon {
  stroke: hsl(var(--primary));
}
</style>
