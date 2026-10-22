// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

import { defineStore } from 'pinia';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { shallowRef, ref, onScopeDispose } from 'vue';
import type { CustomTheme } from '@/modules/themes/registry';

export const CUSTOM_THEMES_CHANGED_EVENT = 'custom-themes:changed';

export const useCustomThemesStore = defineStore('customThemes', () => {
  const customThemes = shallowRef<CustomTheme[]>([]);
  const isInitialized = ref(false);
  let unlistenThemesChanged: UnlistenFn | null = null;

  async function fetchCustomThemes(): Promise<CustomTheme[]> {
    try {
      const themes = await invoke<CustomTheme[]>('get_custom_themes');
      customThemes.value = themes ?? [];
      return customThemes.value;
    }
    catch (error) {
      console.warn('[custom-themes] Failed to fetch custom themes:', error);
      return [];
    }
  }

  async function init() {
    if (isInitialized.value) {
      return;
    }

    await fetchCustomThemes();

    try {
      unlistenThemesChanged = await listen<CustomTheme[]>(
        CUSTOM_THEMES_CHANGED_EVENT,
        (event) => {
          customThemes.value = event.payload ?? [];
        },
      );
    }
    catch (error) {
      console.warn('[custom-themes] Failed to register themes changed listener:', error);
    }

    isInitialized.value = true;
  }

  onScopeDispose(() => {
    if (unlistenThemesChanged) {
      unlistenThemesChanged();
      unlistenThemesChanged = null;
    }
  });

  return {
    customThemes,
    isInitialized,
    fetchCustomThemes,
    init,
  };
});
