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
import FileBrowserConflictDialog from '@/modules/navigator/components/file-browser/file-browser-conflict-dialog.vue';
import FileBrowserTopLevelConflictDialog from '@/modules/navigator/components/file-browser/file-browser-top-level-conflict-dialog.vue';
import { createAddressBarFallbackEntry } from '@/modules/navigator/components/file-browser/address-bar-editor-utils';
import { useMoveToDialogStore } from '@/stores/runtime/move-to-dialog';
import { useDirEntryActions } from '@/composables/use-dir-entry-actions';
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
import {
  getSharedSourceDirectory,
  getParentPath,
} from '@/utils/file-operation-paths';
import normalizePath, { getParentDirectory, getPathDisplayName } from '@/utils/normalize-path';
import { isVirtualDirectoryPath } from '@/utils/virtual-path-constants';
import { splitHighlightSegments } from '@/utils/fuzzy-match';
import {
  createMoveDestination,
  isMoveDestinationAllowed,
  rankMoveDestinations,
  dedupeAcrossGroups,
  type MoveDestination,
  type MoveDestinationGroup,
} from './move-to-destinations';
import type { DirEntry } from '@/types/dir-entry';

const store = useMoveToDialogStore();
const {
  moveItemsTo,
  conflictDialogState,
  handleConflictResolution,
  handleConflictCancel,
  topLevelNameConflictDialogState,
  handleTopLevelNameConflictRename,
  handleTopLevelNameConflictMerge,
  handleTopLevelNameConflictCancel,
} = useDirEntryActions();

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
let isMoving = false;
let openRequestId = 0;
let indexRequestId = 0;
let directPathRequestId = 0;

const inputMountRef = shallowRef<HTMLElement | null>(null);
const scrollViewportRef = shallowRef<ComponentPublicInstance | HTMLElement | null>(null);

const hintKeyLabels = {
  navigate: 'Up/Down',
  moveHere: 'Enter',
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

const placeholder = computed(() => {
  if (store.entries.length === 1) {
    return t('dialogs.moveToDialog.placeholderSingle', {
      name: store.entries[0]?.name || '',
    });
  }

  return t('dialogs.moveToDialog.placeholderMultiple', {
    count: store.entries.length,
  });
});

const userDirectoryDestinations = computed<MoveDestination[]>(() => {
  return userDirectories.value
    .map((directory) => {
      const customTitle = directory.customTitle?.trim();
      const name = customTitle
        || (directory.titleKey ? t(directory.titleKey) : getPathDisplayName(directory.path))
        || directory.path;
      const entry = createAddressBarFallbackEntry(directory.path, false);
      entry.name = name;
      return createMoveDestination(entry);
    })
    .filter(dest => isMoveDestinationAllowed(dest.path, store.entries));
});

const driveDestinations = computed<MoveDestination[]>(() => {
  return sharedDrives.value
    .map(drive => createMoveDestination(driveInfoToDirEntry(drive)))
    .filter(dest => isMoveDestinationAllowed(dest.path, store.entries));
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

  const paths = store.entries.map(entry => entry.path);

  if (paths.length === 0) {
    siblingDestinations.value = [];
    parentDestination.value = [];
    historyDestinations.value = [];
    favoriteDestinations.value = [];
    taggedDestinations.value = [];
    return;
  }

  const anchorDirectory = getSharedSourceDirectory(paths) ?? getParentDirectory(paths[0]);

  try {
    const dirContents = await resolveDirectoryContents(anchorDirectory, {
      includeShortcutTargets: false,
      includeHardLinkCounts: false,
    });

    if (currentRequestId === openRequestId) {
      siblingDestinations.value = dirContents.entries
        .filter(entry => entry.is_dir && isMoveDestinationAllowed(entry.path, store.entries))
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

  if (
    parentPath
    && !isVirtualDirectoryPath(parentPath)
    && isMoveDestinationAllowed(parentPath, store.entries)
  ) {
    parentDestination.value = [
      createMoveDestination(createAddressBarFallbackEntry(parentPath, false)),
    ];
  }
  else {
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
    .filter(path => validDirectoryPaths.has(path) && isMoveDestinationAllowed(path, store.entries))
    .map(path => createMoveDestination(createAddressBarFallbackEntry(path, false)));

  favoriteDestinations.value = favoritePaths
    .filter(path => validDirectoryPaths.has(path) && isMoveDestinationAllowed(path, store.entries))
    .map(path => createMoveDestination(createAddressBarFallbackEntry(path, false)));

  taggedDestinations.value = taggedPaths
    .filter(path => validDirectoryPaths.has(path) && isMoveDestinationAllowed(path, store.entries))
    .map(path => createMoveDestination(createAddressBarFallbackEntry(path, false)));
});

const renderedGroups = computed<MoveDestinationGroup[]>(() => {
  const trimmed = query.value.trim();

  if (trimmed === '') {
    return dedupeAcrossGroups([
      {
        id: 'nearby',
        label: t('dialogs.moveToDialog.nearbyFolders'),
        items: siblingDestinations.value.filter(dest => !dest.entry.is_hidden),
      },
      {
        id: 'parent',
        label: t('dialogs.moveToDialog.parentFolder'),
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
    label: t('dialogs.moveToDialog.matches'),
    items: rankedMatches,
  };

  const rankedIndexed = rankMoveDestinations(trimmed, indexedDestinations.value);
  const indexedGroup: MoveDestinationGroup = {
    id: 'indexed',
    label: t('dialogs.moveToDialog.indexedFolders'),
    items: rankedIndexed.length > 0 ? rankedIndexed : indexedDestinations.value,
  };

  const candidateGroups: MoveDestinationGroup[] = [];

  if (directPathDestination.value) {
    candidateGroups.push({
      id: 'direct-path',
      label: t('dialogs.moveToDialog.matches'),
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
      .filter(entry => entry.is_dir && isMoveDestinationAllowed(entry.path, store.entries))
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
      && isMoveDestinationAllowed(resolved, store.entries)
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

    const row = viewport.querySelector<HTMLElement>(`[data-move-to-index="${selectedIndex.value}"]`);
    row?.scrollIntoView({ block: 'nearest' });
  });
}

async function confirm(destination: MoveDestination): Promise<void> {
  if (isMoving) {
    return;
  }

  isMoving = true;
  const sources = [...store.entries];
  store.close();

  try {
    await moveItemsTo(sources, destination.path);
  }
  finally {
    isMoving = false;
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
      void confirm(item);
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
    :accessible-title="t('fileBrowser.actions.moveTo')"
    :accessible-description="t('dialogs.moveToDialog.accessibleDescription')"
  >
    <div
      ref="inputMountRef"
      class="move-to-dialog-input-mount"
    >
      <CommandInput
        v-model="query"
        :placeholder="placeholder"
        @keydown="handleInputKeydown"
      />
    </div>

    <ScrollAreaRoot
      type="auto"
      class="sigma-ui-scroll-area move-to-dialog__scroll-root"
      @pointerdown.capture="restoreInputFocusAfterScrollbarPointerDown"
    >
      <ScrollAreaViewport
        ref="scrollViewportRef"
        class="sigma-ui-scroll-area__viewport move-to-dialog__viewport"
      >
        <template v-if="flatItems.length === 0">
          <div class="move-to-dialog__empty">
            {{ t('dialogs.moveToDialog.noMatchingFolders') }}
          </div>
        </template>
        <template v-else>
          <div
            v-for="group in renderedGroupsWithIndices"
            :key="group.id"
            class="move-to-dialog__group"
          >
            <div class="move-to-dialog__group-heading">
              {{ group.label }}
            </div>
            <div
              v-for="(item, itemOffset) in group.items"
              :key="item.path"
              class="move-to-dialog__row"
              :data-move-to-index="group.firstIndex + itemOffset"
              :data-selected="(group.firstIndex + itemOffset) === selectedIndex ? true : undefined"
              @mousemove="selectedIndex = group.firstIndex + itemOffset"
              @mousedown.prevent
              @click="confirm(item)"
            >
              <FileBrowserEntryIcon
                :entry="item.entry"
                :size="18"
                class="move-to-dialog__icon"
              />
              <span class="move-to-dialog__name">
                <template
                  v-for="(segment, segIndex) in splitHighlightSegments(item.name, item.nameIndices)"
                  :key="segIndex"
                >
                  <span :class="{ 'move-to-dialog__match': segment.isMatch }">{{ segment.text }}</span>
                </template>
              </span>
              <span
                v-if="item.displayPath !== item.name"
                class="move-to-dialog__path"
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

    <div class="move-to-dialog__hints">
      <div class="move-to-dialog__hint-block">
        <span class="move-to-dialog__hint-key">{{ hintKeyLabels.navigate }}</span>
        <span class="move-to-dialog__hint-label">{{ t('settings.addressBar.hints.navigate') }}</span>
      </div>
      <div class="move-to-dialog__hint-block">
        <span class="move-to-dialog__hint-key">{{ hintKeyLabels.moveHere }}</span>
        <span class="move-to-dialog__hint-label">{{ t('dialogs.moveToDialog.hints.moveHere') }}</span>
      </div>
      <div class="move-to-dialog__hint-block">
        <span class="move-to-dialog__hint-key">{{ hintKeyLabels.close }}</span>
        <span class="move-to-dialog__hint-label">{{ t('settings.addressBar.hints.close') }}</span>
      </div>
    </div>
  </CommandDialog>

  <FileBrowserConflictDialog
    v-model:open="conflictDialogState.isOpen"
    :conflicts="conflictDialogState.conflicts"
    :operation-type="conflictDialogState.operationType || 'copy'"
    :is-checking-conflicts="conflictDialogState.isCheckingConflicts"
    @resolve="handleConflictResolution"
    @cancel="handleConflictCancel"
  />

  <FileBrowserTopLevelConflictDialog
    v-model:open="topLevelNameConflictDialogState.isOpen"
    :conflicts="topLevelNameConflictDialogState.conflicts"
    @rename="handleTopLevelNameConflictRename"
    @merge="handleTopLevelNameConflictMerge"
    @cancel="handleTopLevelNameConflictCancel"
  />
</template>

<style>
.sigma-ui-command-dialog:has(.move-to-dialog__scroll-root) {
  max-width: 560px;
}

.move-to-dialog__scroll-root {
  display: flex;
  min-height: 0;
  max-height: min(360px, 55vh);
  flex-direction: column;
  padding: 4px 0;
}

.move-to-dialog__viewport {
  max-height: inherit;
  overscroll-behavior: contain;
}

.move-to-dialog__empty {
  padding: 1.5rem 0.75rem;
  color: hsl(var(--muted-foreground));
  font-size: var(--text-sm);
  text-align: center;
}

.move-to-dialog__group-heading {
  padding: 0.5rem 1rem 0.25rem;
  color: hsl(var(--muted-foreground));
  font-size: 0.75rem;
  font-weight: 500;
}

.move-to-dialog__row {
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

.move-to-dialog__row[data-selected] {
  background-color: hsl(var(--secondary));
}

.move-to-dialog__icon {
  flex-shrink: 0;
  color: hsl(var(--primary));
}

.move-to-dialog__name {
  overflow: hidden;
  flex: 0 1 auto;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.move-to-dialog__path {
  overflow: hidden;
  min-width: 0;
  flex: 1 1 0;
  color: hsl(var(--muted-foreground));
  font-size: 0.75rem;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.move-to-dialog__match {
  color: hsl(var(--primary));
  font-weight: 600;
}

.move-to-dialog__hints {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  padding: 0.5rem 0.75rem;
  color: hsl(var(--muted-foreground));
  font-size: 11px;
  gap: 8px;
}

.move-to-dialog__hint-block {
  display: flex;
  height: 20px;
  align-items: center;
  border-radius: var(--radius-sm);
  gap: 2px;
}

.move-to-dialog__hint-label {
  display: flex;
  height: 100%;
  align-items: center;
  padding: 0.075rem 0;
  line-height: 1.2;
}

.move-to-dialog__hint-key {
  display: flex;
  height: 100%;
  flex-shrink: 0;
  align-items: center;
  padding: 0.0625rem 0.3125rem;
  border-radius: calc(var(--radius-sm) - 1px);
  background-color: hsl(var(--muted));
  color: hsl(var(--foreground));
  font-size: 0.6875rem;
}
</style>
