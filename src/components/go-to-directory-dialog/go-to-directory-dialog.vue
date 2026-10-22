<!-- SPDX-License-Identifier: GPL-3.0-or-later
License: GNU GPLv3 or later. See the license file in the project root for more information.
Copyright © 2021 - present Aleksey Hoffman. All rights reserved.
-->

<script setup lang="ts">
import {
  ref,
  shallowRef,
  computed,
  watch,
  nextTick,
  type ComponentPublicInstance,
} from 'vue';
import { useI18n } from 'vue-i18n';
import { useRouter } from 'vue-router';
import { invoke } from '@tauri-apps/api/core';
import { homeDir } from '@tauri-apps/api/path';
import { useDebounceFn } from '@vueuse/core';
import {
  ScrollAreaRoot,
  ScrollAreaViewport,
  ScrollAreaCorner,
} from 'reka-ui';
import { CommandDialog, CommandInput } from '@/components/ui/command';
import { ScrollBar } from '@/components/ui/scroll-area';
import Separator from '@/components/ui/separator/separator.vue';
import FileBrowserEntryIcon from '@/modules/navigator/components/file-browser/file-browser-entry-icon.vue';
import { createAddressBarFallbackEntry } from '@/modules/navigator/components/file-browser/address-bar-editor-utils';
import { useGoToDirectoryDialogStore } from '@/stores/runtime/go-to-directory-dialog';
import { useWorkspacesStore } from '@/stores/storage/workspaces';
import { useUserDirectories } from '@/modules/home/composables';
import { sharedDrives } from '@/modules/home/composables/use-drives';
import {
  driveInfoToDirEntry,
  resolveDirectoryContents,
} from '@/utils/virtual-locations';
import { usePlatformStore } from '@/stores/runtime/platform';
import { useUserStatsStore } from '@/stores/storage/user-stats';
import { useGlobalSearchStore } from '@/stores/runtime/global-search';
import { SEARCH_CONSTANTS } from '@/constants';
import { getParentPath } from '@/utils/file-operation-paths';
import normalizePath, { getPathDisplayName } from '@/utils/normalize-path';
import { isVirtualDirectoryPath } from '@/utils/virtual-path-constants';
import { splitHighlightSegments } from '@/utils/fuzzy-match';
import {
  openNavigatorPath,
  openNavigatorPathInNewTab,
} from '@/utils/open-navigator-directory';
import {
  createMoveDestination,
  rankMoveDestinations,
  dedupeAcrossGroups,
  type MoveDestination,
  type MoveDestinationGroup,
} from '@/components/move-to-dialog/move-to-destinations';
import type { DirEntry } from '@/types/dir-entry';

const store = useGoToDirectoryDialogStore();
const workspacesStore = useWorkspacesStore();
const router = useRouter();
const { t } = useI18n();
const platformStore = usePlatformStore();
const userStatsStore = useUserStatsStore();
const globalSearchStore = useGlobalSearchStore();
const { userDirectories, refresh: refreshUserDirectories } = useUserDirectories();

const query = ref('');
const selectedIndex = ref(0);
const siblingDestinations = shallowRef<MoveDestination[]>([]);
const parentDestination = shallowRef<MoveDestination[]>([]);
const historyDestinations = shallowRef<MoveDestination[]>([]);
const favoriteDestinations = shallowRef<MoveDestination[]>([]);
const taggedDestinations = shallowRef<MoveDestination[]>([]);
const indexedDestinations = shallowRef<MoveDestination[]>([]);
const directPathDestination = shallowRef<MoveDestination | null>(null);

let openRequestId = 0;
let indexRequestId = 0;
let directPathRequestId = 0;

const inputMountRef = shallowRef<HTMLElement | null>(null);
const scrollViewportRef = shallowRef<ComponentPublicInstance | HTMLElement | null>(null);

const hintKeyLabels = {
  navigate: 'Up/Down',
  open: 'Enter',
  close: 'Escape',
};

const dialogOpen = computed({
  get: () => store.isOpen,
  set: (value: boolean) => {
    if (!value) {
      store.close();
    }
  },
});

const userDirectoryDestinations = computed<MoveDestination[]>(() => {
  return userDirectories.value.map((directory) => {
    const customTitle = directory.customTitle?.trim();
    const name = customTitle
      || (directory.titleKey ? t(directory.titleKey) : getPathDisplayName(directory.path))
      || directory.path;
    const entry = createAddressBarFallbackEntry(directory.path, false);
    entry.name = name;
    return createMoveDestination(entry);
  });
});

const driveDestinations = computed<MoveDestination[]>(() => {
  return sharedDrives.value.map(drive => createMoveDestination(driveInfoToDirEntry(drive)));
});

watch(() => store.isOpen, async (isOpen) => {
  if (!isOpen) {
    return;
  }

  query.value = '';
  selectedIndex.value = 0;
  indexedDestinations.value = [];
  directPathDestination.value = null;
  const currentRequestId = ++openRequestId;
  void refreshUserDirectories();
  void globalSearchStore.refreshStatus();

  const activeTabPath = workspacesStore.currentTab?.path;
  const anchorDirectory = (activeTabPath && !isVirtualDirectoryPath(activeTabPath))
    ? activeTabPath
    : null;

  if (anchorDirectory) {
    try {
      const dirContents = await resolveDirectoryContents(anchorDirectory, {
        includeShortcutTargets: false,
        includeHardLinkCounts: false,
      });

      if (currentRequestId === openRequestId) {
        siblingDestinations.value = dirContents.entries
          .filter(entry => entry.is_dir)
          .sort((a, b) => a.name.localeCompare(b.name, undefined, {
            numeric: true,
            sensitivity: 'base',
          }))
          .map(createMoveDestination);
      }
    }
    catch {
      if (currentRequestId === openRequestId) {
        siblingDestinations.value = [];
      }
    }

    const parentPath = getParentPath(anchorDirectory);

    if (parentPath && !isVirtualDirectoryPath(parentPath)) {
      parentDestination.value = [
        createMoveDestination(createAddressBarFallbackEntry(parentPath, false)),
      ];
    }
    else {
      parentDestination.value = [];
    }
  }
  else {
    siblingDestinations.value = [];
    parentDestination.value = [];
  }

  const recentPaths = userStatsStore.sortedHistory
    .filter(item => !item.isFile)
    .map(item => item.path);
  const favoritePaths = userStatsStore.favorites.map(item => item.path);
  const taggedPaths = userStatsStore.taggedItems
    .filter(item => !item.isFile)
    .map(item => item.path);

  const unionPaths = [...new Set([...recentPaths, ...favoritePaths, ...taggedPaths])];
  const validDirectoryPaths = new Set<string>();

  if (unionPaths.length > 0) {
    try {
      const areDirs = await invoke<boolean[]>('paths_are_directories', { paths: unionPaths });

      if (currentRequestId === openRequestId && areDirs.length === unionPaths.length) {
        unionPaths.forEach((path, idx) => {
          if (areDirs[idx]) {
            validDirectoryPaths.add(path);
          }
        });
      }
    }
    catch {
      validDirectoryPaths.clear();
    }
  }

  if (currentRequestId !== openRequestId) {
    return;
  }

  historyDestinations.value = recentPaths
    .filter(path => validDirectoryPaths.has(path))
    .map(path => createMoveDestination(createAddressBarFallbackEntry(path, false)));

  favoriteDestinations.value = favoritePaths
    .filter(path => validDirectoryPaths.has(path))
    .map(path => createMoveDestination(createAddressBarFallbackEntry(path, false)));

  taggedDestinations.value = taggedPaths
    .filter(path => validDirectoryPaths.has(path))
    .map(path => createMoveDestination(createAddressBarFallbackEntry(path, false)));
});

const renderedGroups = computed<MoveDestinationGroup[]>(() => {
  const trimmed = query.value.trim();

  if (trimmed === '') {
    return dedupeAcrossGroups([
      {
        id: 'nearby',
        label: t('dialogs.goToDirectoryDialog.nearbyFolders'),
        items: siblingDestinations.value.filter(dest => !dest.entry.is_hidden),
      },
      {
        id: 'parent',
        label: t('dialogs.goToDirectoryDialog.parentFolder'),
        items: parentDestination.value,
      },
      {
        id: 'recent',
        label: t('settings.addressBar.recent'),
        items: historyDestinations.value.slice(0, 10),
      },
      {
        id: 'favorites',
        label: t('quickAccess.favorites'),
        items: favoriteDestinations.value,
      },
      {
        id: 'tagged',
        label: t('quickAccess.tagged'),
        items: taggedDestinations.value,
      },
      {
        id: 'user-directories',
        label: t('settings.addressBar.userLocations'),
        items: userDirectoryDestinations.value,
      },
      {
        id: 'drives',
        label: platformStore.isWindows ? t('drives') : t('locations'),
        items: driveDestinations.value,
      },
    ]);
  }

  const poolGroups = dedupeAcrossGroups([
    {
      id: 'siblings',
      label: '',
      items: siblingDestinations.value,
    },
    {
      id: 'parent',
      label: '',
      items: parentDestination.value,
    },
    {
      id: 'recent',
      label: '',
      items: historyDestinations.value,
    },
    {
      id: 'favorites',
      label: '',
      items: favoriteDestinations.value,
    },
    {
      id: 'tagged',
      label: '',
      items: taggedDestinations.value,
    },
    {
      id: 'user-directories',
      label: '',
      items: userDirectoryDestinations.value,
    },
    {
      id: 'drives',
      label: '',
      items: driveDestinations.value,
    },
  ]);

  const pool = poolGroups.flatMap(group => group.items);
  const rankedMatches = rankMoveDestinations(trimmed, pool);

  const matchesGroup: MoveDestinationGroup = {
    id: 'matches',
    label: t('dialogs.goToDirectoryDialog.matches'),
    items: rankedMatches,
  };

  const rankedIndexed = rankMoveDestinations(trimmed, indexedDestinations.value);
  const indexedGroup: MoveDestinationGroup = {
    id: 'indexed',
    label: t('dialogs.goToDirectoryDialog.indexedFolders'),
    items: rankedIndexed.length > 0 ? rankedIndexed : indexedDestinations.value,
  };

  const candidateGroups: MoveDestinationGroup[] = [];

  if (directPathDestination.value) {
    candidateGroups.push({
      id: 'direct-path',
      label: t('dialogs.goToDirectoryDialog.matches'),
      items: [directPathDestination.value],
    });
  }

  candidateGroups.push(matchesGroup, indexedGroup);
  return dedupeAcrossGroups(candidateGroups);
});

const renderedGroupsWithIndices = computed(() => {
  let runningIndex = 0;

  return renderedGroups.value.map((group) => {
    const firstIndex = runningIndex;
    runningIndex += group.items.length;
    return {
      ...group,
      firstIndex,
    };
  });
});

const flatItems = computed(() => renderedGroups.value.flatMap(group => group.items));

watch(() => flatItems.value.length, (newCount) => {
  if (newCount === 0) {
    selectedIndex.value = 0;
  }
  else if (selectedIndex.value >= newCount) {
    selectedIndex.value = newCount - 1;
  }
});

const performDebouncedIndexSearch = useDebounceFn(async (trimmed: string) => {
  const currentRequestId = ++indexRequestId;

  try {
    const results = await invoke<DirEntry[]>('global_search_query', {
      query: trimmed,
      options: {
        limit: SEARCH_CONSTANTS.DEFAULT_RESULT_LIMIT,
        include_files: false,
        include_directories: true,
        exact_match: false,
        typo_tolerance: true,
        min_score_threshold: null,
        match_path: true,
      },
    });

    if (currentRequestId !== indexRequestId) {
      return;
    }

    indexedDestinations.value = results
      .filter(entry => entry.is_dir)
      .map(createMoveDestination);
  }
  catch {
    if (currentRequestId === indexRequestId) {
      indexedDestinations.value = [];
    }
  }
}, 150);

async function checkDirectPath(trimmed: string) {
  const currentRequestId = ++directPathRequestId;
  const isLikelyPath = trimmed.startsWith('/')
    || trimmed.startsWith('~')
    || trimmed.startsWith('\\')
    || /^[a-zA-Z]:[/\\]/.test(trimmed);

  if (!isLikelyPath) {
    directPathDestination.value = null;
    return;
  }

  let resolved = trimmed;

  if (resolved.startsWith('~')) {
    try {
      const home = await homeDir();
      resolved = normalizePath(resolved.replace(/^~/, home));
    }
    catch {
      // ignore error
    }
  }
  else {
    resolved = normalizePath(resolved);
  }

  try {
    const areDirs = await invoke<boolean[]>('paths_are_directories', { paths: [resolved] });

    if (
      currentRequestId === directPathRequestId
      && areDirs[0]
    ) {
      directPathDestination.value = createMoveDestination(createAddressBarFallbackEntry(resolved, false));
    }
    else if (currentRequestId === directPathRequestId) {
      directPathDestination.value = null;
    }
  }
  catch {
    if (currentRequestId === directPathRequestId) {
      directPathDestination.value = null;
    }
  }
}

watch(query, (newQuery) => {
  selectedIndex.value = 0;
  const trimmed = newQuery.trim();

  if (!trimmed) {
    indexedDestinations.value = [];
    directPathDestination.value = null;
    return;
  }

  void checkDirectPath(trimmed);
  performDebouncedIndexSearch(trimmed);
});

function resolveViewportElement(): HTMLElement | null {
  const target = scrollViewportRef.value;

  if (!target) {
    return null;
  }

  if ('$el' in target && target.$el instanceof HTMLElement) {
    return target.$el;
  }

  return target instanceof HTMLElement ? target : null;
}

function scrollToSelectedIndex(): void {
  void nextTick(() => {
    const viewport = resolveViewportElement();

    if (!viewport) {
      return;
    }

    const row = viewport.querySelector<HTMLElement>(`[data-go-to-directory-index="${selectedIndex.value}"]`);
    row?.scrollIntoView({ block: 'nearest' });
  });
}

function confirm(destination: MoveDestination, inNewTab = false): void {
  store.close();

  if (inNewTab) {
    openNavigatorPathInNewTab(router, destination.path);
  }
  else {
    openNavigatorPath(router, destination.path);
  }
}

function handleInputKeydown(event: KeyboardEvent): void {
  if (event.isComposing) {
    return;
  }

  const count = flatItems.value.length;

  if (event.key === 'ArrowDown') {
    event.preventDefault();
    event.stopPropagation();

    if (count === 0) {
      return;
    }

    selectedIndex.value = (selectedIndex.value + 1) % count;
    scrollToSelectedIndex();
    return;
  }

  if (event.key === 'ArrowUp') {
    event.preventDefault();
    event.stopPropagation();

    if (count === 0) {
      return;
    }

    selectedIndex.value = (selectedIndex.value - 1 + count) % count;
    scrollToSelectedIndex();
    return;
  }

  if (event.key === 'Enter') {
    event.preventDefault();
    event.stopPropagation();
    const item = flatItems.value[selectedIndex.value];

    if (item) {
      confirm(item, event.ctrlKey || event.metaKey);
    }

    return;
  }

  if (event.key === 'Escape') {
    event.preventDefault();
    event.stopPropagation();
    store.close();
  }
}

function restoreInputFocusAfterScrollbarPointerDown(event: PointerEvent): void {
  const pointerTarget = event.target;

  if (
    !(pointerTarget instanceof Element)
    || !pointerTarget.closest('.sigma-ui-scroll-area-scrollbar')
  ) {
    return;
  }

  requestAnimationFrame(() => {
    if (store.isOpen) {
      inputMountRef.value?.querySelector('input')?.focus({ preventScroll: true });
    }
  });
}
</script>

<template>
  <CommandDialog
    v-model:open="dialogOpen"
    command-ignore-filter
    :command-reset-search-term-on-blur="false"
    :command-reset-search-term-on-select="false"
    :accessible-title="t('shortcuts.goToDirectory')"
    :accessible-description="t('dialogs.goToDirectoryDialog.accessibleDescription')"
  >
    <div
      ref="inputMountRef"
      class="go-to-directory-dialog-input-mount"
    >
      <CommandInput
        v-model="query"
        :placeholder="t('dialogs.goToDirectoryDialog.placeholder')"
        @keydown="handleInputKeydown"
      />
    </div>

    <ScrollAreaRoot
      type="auto"
      class="sigma-ui-scroll-area go-to-directory-dialog__scroll-root"
      @pointerdown.capture="restoreInputFocusAfterScrollbarPointerDown"
    >
      <ScrollAreaViewport
        ref="scrollViewportRef"
        class="sigma-ui-scroll-area__viewport go-to-directory-dialog__viewport"
      >
        <template v-if="flatItems.length === 0">
          <div class="go-to-directory-dialog__empty">
            {{ t('dialogs.goToDirectoryDialog.noMatchingFolders') }}
          </div>
        </template>
        <template v-else>
          <div
            v-for="group in renderedGroupsWithIndices"
            :key="group.id"
            class="go-to-directory-dialog__group"
          >
            <div class="go-to-directory-dialog__group-heading">
              {{ group.label }}
            </div>
            <div
              v-for="(item, itemOffset) in group.items"
              :key="item.path"
              class="go-to-directory-dialog__row"
              :data-go-to-directory-index="group.firstIndex + itemOffset"
              :data-selected="(group.firstIndex + itemOffset) === selectedIndex ? true : undefined"
              @mousemove="selectedIndex = group.firstIndex + itemOffset"
              @mousedown.prevent
              @click="confirm(item, $event.ctrlKey || $event.metaKey)"
              @auxclick.prevent="confirm(item, true)"
            >
              <FileBrowserEntryIcon
                :entry="item.entry"
                :size="18"
                class="go-to-directory-dialog__icon"
              />
              <span class="go-to-directory-dialog__name">
                <template
                  v-for="(segment, segIndex) in splitHighlightSegments(item.name, item.nameIndices)"
                  :key="segIndex"
                >
                  <span :class="{ 'go-to-directory-dialog__match': segment.isMatch }">{{ segment.text }}</span>
                </template>
              </span>
              <span
                v-if="item.displayPath !== item.name"
                class="go-to-directory-dialog__path"
              >
                {{ item.displayPath }}
              </span>
            </div>
          </div>
        </template>
      </ScrollAreaViewport>
      <ScrollBar orientation="vertical" />
      <ScrollAreaCorner />
    </ScrollAreaRoot>

    <Separator />

    <div class="go-to-directory-dialog__hints">
      <div class="go-to-directory-dialog__hint-block">
        <span class="go-to-directory-dialog__hint-key">{{ hintKeyLabels.navigate }}</span>
        <span class="go-to-directory-dialog__hint-label">{{ t('settings.addressBar.hints.navigate') }}</span>
      </div>
      <div class="go-to-directory-dialog__hint-block">
        <span class="go-to-directory-dialog__hint-key">{{ hintKeyLabels.open }}</span>
        <span class="go-to-directory-dialog__hint-label">{{ t('dialogs.goToDirectoryDialog.hints.open') }}</span>
      </div>
      <div class="go-to-directory-dialog__hint-block">
        <span class="go-to-directory-dialog__hint-key">{{ hintKeyLabels.close }}</span>
        <span class="go-to-directory-dialog__hint-label">{{ t('settings.addressBar.hints.close') }}</span>
      </div>
    </div>
  </CommandDialog>
</template>

<style>
.sigma-ui-command-dialog:has(.go-to-directory-dialog__scroll-root) {
  max-width: 560px;
}

.go-to-directory-dialog__scroll-root {
  display: flex;
  min-height: 0;
  max-height: min(360px, 55vh);
  flex-direction: column;
  padding: 4px 0;
}

.go-to-directory-dialog__viewport {
  max-height: inherit;
  overscroll-behavior: contain;
}

.go-to-directory-dialog__empty {
  padding: 1.5rem 0.75rem;
  color: hsl(var(--muted-foreground));
  font-size: var(--text-sm);
  text-align: center;
}

.go-to-directory-dialog__group-heading {
  padding: 0.5rem 1rem 0.25rem;
  color: hsl(var(--muted-foreground));
  font-size: 0.75rem;
  font-weight: 500;
}

.go-to-directory-dialog__row {
  display: flex;
  min-height: 36px;
  align-items: center;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  margin: 0 6px;
  cursor: default;
  font-size: 13px;
  gap: 10px;
  user-select: none;
}

.go-to-directory-dialog__row:hover,
.go-to-directory-dialog__row[data-selected="true"] {
  background-color: hsl(var(--accent) / 60%);
}

.go-to-directory-dialog__icon {
  flex-shrink: 0;
}

.go-to-directory-dialog__name {
  flex-shrink: 0;
  color: hsl(var(--foreground));
  font-weight: 500;
}

.go-to-directory-dialog__match {
  color: hsl(var(--primary));
  font-weight: 600;
}

.go-to-directory-dialog__path {
  overflow: hidden;
  min-width: 0;
  flex: 1;
  color: hsl(var(--muted-foreground));
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.go-to-directory-dialog__hints {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  padding: 8px 16px;
  color: hsl(var(--muted-foreground));
  font-size: 11px;
  gap: 16px;
}

.go-to-directory-dialog__hint-block {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.go-to-directory-dialog__hint-key {
  padding: 1px 4px;
  border: 1px solid hsl(var(--border));
  border-radius: var(--radius-xs);
  background-color: hsl(var(--muted));
  color: hsl(var(--foreground));
  font-size: 10px;
  font-weight: 500;
  line-height: 1;
}

.go-to-directory-dialog__hint-label {
  color: hsl(var(--muted-foreground));
}
</style>
