# Move to... modal (Obsidian-style fuzzy folder picker)

## Context
Add a "Move to..." item to the item context menu (file-browser right-click, dir-entry right-click, status-bar actions dropdown). It opens a centered modal with a search field and a folder list. Typing fuzzy-filters the folders. Enter or click moves the selected file(s)/folder(s) to the chosen folder.
Sigma has no single vault root, so the list is contextual when the query is empty and also searches the global-search index (all indexed folders on disk) when a query is typed.
Decided with the user: (1) contextual list + global index; (2) no typed-absolute-path support.
UI is built from the existing `CommandDialog`/`CommandInput` shell (same look as the address-bar editor and command palette).

## Approach

Steps 1-3 can be done in any order. Step 4 needs 1-3, step 5 needs 4, step 6 needs 4. Every step leaves the tree compiling.

### 1. Pure helpers (no deps on Vue/stores)

**1a. New file `src/utils/fuzzy-match.ts`** (no equivalent exists; `grep -ri fuzzy src --include=*.ts` only hits unrelated code).
```ts
export interface FuzzyMatch { score: number; indices: number[] }
export function fuzzyMatch(query: string, text: string): FuzzyMatch | null
export function splitHighlightSegments(text: string, indices: number[]): { text: string; isMatch: boolean }[]
```
`fuzzyMatch` algorithm (exact):
- `q` = query with all whitespace removed, lowercased. If `q === ''` return `{ score: 0, indices: [] }`.
- Compare per UTF-16 unit: `text[i].toLowerCase() === q[j]`.
- Forward pass: greedy scan left-to-right matching `q[0..]`; if not all matched return `null`; remember `endIndex` (index of the last matched char).
- Backward pass: starting at `endIndex`, scan right-to-left matching `q` reversed to get the tightest window; collect `indices` ascending.
- Score = sum over matched positions `k` with text index `idx`:
  - `+16` per matched char
  - `+24` if `k > 0 && idx === indices[k-1] + 1` (consecutive)
  - else if `k > 0`: `-Math.min(idx - indices[k-1] - 1, 10)` (gap)
  - `+16` if `idx === 0` or `text[idx-1]` is one of `/ \ - _ .` or space (word start)
  - else `+12` if `text[idx-1]` is lowercase and `text[idx]` is uppercase (camelCase hump)
  - after the loop: `+24` if `indices[0] === 0`; `-Math.min(indices[0], 20)`; `+100` if `text.length === q.length` and all chars match; `-(text.length - indices.length) * 0.1`.
- `splitHighlightSegments` merges consecutive chars into segments; `indices = []` returns `[{ text, isMatch: false }]`; empty `text` returns `[]`.

**1b. New file `src/components/move-to-dialog/move-to-destinations.ts`**
```ts
import type { DirEntry } from '@/types/dir-entry';
export interface MoveDestination { path: string; name: string; displayPath: string; entry: DirEntry; nameIndices: number[] }
export interface MoveDestinationGroup { id: string; label: string; items: MoveDestination[] }
export function createMoveDestination(entry: DirEntry): MoveDestination
export function isMoveDestinationAllowed(destinationPath: string, sources: DirEntry[]): boolean
export function rankMoveDestinations(query: string, destinations: MoveDestination[]): MoveDestination[]
export function dedupeAcrossGroups(groups: MoveDestinationGroup[]): MoveDestinationGroup[]
```
- `createMoveDestination`: `path = normalizePath(entry.path)`; `name = entry.name || getPathDisplayName(path) || path`; `displayPath = getPathDisplayValue(path)`; `nameIndices = []`. Imports from `@/utils/normalize-path` (`normalizePath` is the default export).
- `isMoveDestinationAllowed` returns `false` when ANY of:
  - `isVirtualDirectoryPath(destinationPath)` (`@/utils/virtual-path-constants`);
  - `sources.some(source => arePathsEquivalent(getParentDirectory(source.path), destinationPath))` — moving to the current parent makes `performCopyMoveWithConflicts` toast "cannot move to same directory" and abort the whole job;
  - `isDestinationInsideAnySourceDirectory(destinationPath, paths, sources.map(source => source.is_dir))` — covers moving a folder into itself/descendant.
  Helpers come from `@/utils/file-operation-paths` and `@/utils/normalize-path` (`getParentDirectory`). Otherwise `true`.
- `rankMoveDestinations(query, destinations)`: for each destination compute `nameMatch = fuzzyMatch(query, name)`; if present `score = nameMatch.score + 1000`, `nameIndices = nameMatch.indices`; else `pathMatch = fuzzyMatch(query, displayPath)`; if present `score = pathMatch.score`, `nameIndices = []`; else drop. Sort by score desc, ties by `name.localeCompare(other.name, undefined, { numeric: true, sensitivity: 'base' })`. Return new objects (`{ ...destination, nameIndices }`), do not mutate input.
- `dedupeAcrossGroups`: walk groups in order, drop items whose `normalizePathForComparison(path)` was seen in an earlier group (or earlier in the same group), drop groups left empty.

### 2. Runtime store `src/stores/runtime/move-to-dialog.ts`
Copy the setup-store style of `src/stores/runtime/drop-overlay.ts`.
```ts
export const useMoveToDialogStore = defineStore('moveToDialog', () => {
  const isOpen = ref(false);
  const entries = shallowRef<DirEntry[]>([]);
  function open(sourceEntries: DirEntry[]) { if (sourceEntries.length === 0) return; entries.value = [...sourceEntries]; isOpen.value = true; }
  function close() { isOpen.value = false; }
  return { isOpen, entries, open, close };
});
```
`entries` is intentionally NOT cleared on close (the dialog's close animation still reads it).

### 3. New action `'move-to'` wired through menus and policy
- `src/modules/navigator/components/file-browser/types.ts` line 41: append `| 'move-to'` to `ContextMenuAction`.
- `src/modules/navigator/components/file-browser/utils/context-menu-action-visibility.ts`: add to `CONTEXT_MENU_ITEMS` `{ action: 'move-to', selectionTypes: ['single', 'multiple'], entryTypes: ['file', 'directory'] }` (right after the `'cut'` entry).
- `src/utils/entry-action-policy.ts`: add `'move-to'` to BOTH `VIRTUAL_LOCATION_BLOCKED_ACTIONS` and `SYSTEM_MOUNT_ROOT_BLOCKED_ACTIONS` (same treatment as `'cut'`; this also hides it when `disableDestructiveActions` is set).
- `src/modules/navigator/components/file-browser/file-browser-actions-menu.vue`: import `FolderOutputIcon` from `@lucide/vue` (add to the existing import list at lines 11-26). Insert between `<FileBrowserArchiveSubmenu …/>` (ends line 367) and the `quick-view` item (line 368):
  ```vue
  <component :is="menuItemComponent" v-if="isActionVisible('move-to')" @select="emitAction('move-to')">
    <FolderOutputIcon :size="16" />
    <span>{{ t('fileBrowser.actions.moveTo') }}</span>
  </component>
  ```
  (format the attributes one per line like the neighbouring items).
- Action routing (all three menu consumers already forward unknown actions, no change needed in `file-browser-context-menu.vue`, `file-browser-status-bar.vue`, `dir-entry-context-menu.vue`):
  - `src/modules/navigator/components/file-browser/composables/use-file-browser-selection.ts`: add `const moveToDialogStore = useMoveToDialogStore();` next to the other stores (line ~64) + import; in `handleContextMenuAction` (switch at line 933) add before `case 'share'`:
    ```ts
    case 'move-to':
      if (entries.length > 0 && canPerformAction('move-to', entries)) {
        moveToDialogStore.open(entries);
      }
      break;
    ```
  - `src/composables/use-dir-entry-actions.ts`: same store import/instance; in `handleContextMenuAction` (switch at line 481) add `case 'move-to': moveToDialogStore.open(entries); break;` after `case 'cut'`. (Policy already hid the item when disallowed.)
- i18n (`src/localization/messages/en.json` only): in `fileBrowser.actions` after `"move": "Move",` (line ~972) add `"moveTo": "Move to..."`. Add a new object right after `dialogs.renameDirItemDialog` (line ~689):
  ```json
  "moveToDialog": {
    "accessibleDescription": "Search for a destination folder and press Enter to move the selected items there.",
    "placeholderSingle": "Move \"{name}\" to...",
    "placeholderMultiple": "Move {count} items to...",
    "nearbyFolders": "Nearby folders",
    "parentFolder": "Parent folder",
    "matches": "Matches",
    "indexedFolders": "Indexed folders",
    "noMatchingFolders": "No matching folders",
    "hints": { "moveHere": "move here" }
  }
  ```
  Then run `npm run sync-i18n` (copies the English strings into the other 16 locale files; this is how the repo keeps locales in sync, vite also does it on save).

### 4. Move execution: `moveItemsTo` in `src/composables/use-dir-entry-actions.ts`
Add (after `pasteSystemClipboardImage`, before `deleteItems`) and export from the returned object:
```ts
async function moveItemsTo(entries: DirEntry[], destinationPath: string): Promise<boolean> {
  const sourcePaths = entries.map(entry => entry.path);
  const result = await performCopyMoveWithConflicts(sourcePaths, destinationPath, 'move');
  if (!result || result.cancelled) return false;
  const sourceDirectoriesToRefresh = [...new Set(sourcePaths.map(path => getParentDirectory(path)))];
  const pathsToRefresh = [destinationPath, ...sourceDirectoriesToRefresh];
  if (result.copiedCount > 0) {
    await dirSizesStore.refreshSizesAfterCopyMove(
      entries.map(entry => ({ path: entry.path, is_dir: entry.is_dir })),
      destinationPath,
      pathsToRefresh,
    );
  }
  if (result.success || result.copiedCount > 0) {
    workspacesStore.handleDirectoryContentsChanged(pathsToRefresh);
  }
  return result.success;
}
```
This mirrors the system-clipboard branch of `pasteItems` (lines 132-171). `performCopyMoveWithConflicts` already handles conflicts dialogs, "same directory"/"into itself" toasts, progress toast, and `userSettingsStore.handlePathRenamed`. Do not touch `pasteItems`.

### 5. The dialog `src/components/move-to-dialog/move-to-dialog.vue` (+ mount)
Mount: in `src/layouts/window/app.vue` import it and add `<MoveToDialog />` directly after `<CommandPalette />`.

Template (follow `address-bar-editor-dialog.vue` lines 1188-1331 for structure, but without virtualization and without collapsible groups):
- `<CommandDialog v-model:open="dialogOpen" command-ignore-filter :command-reset-search-term-on-blur="false" :command-reset-search-term-on-select="false" :accessible-title="t('fileBrowser.actions.moveTo')" :accessible-description="t('dialogs.moveToDialog.accessibleDescription')">` where `dialogOpen` is a computed get/set over `store.isOpen` (set false → `store.close()`).
- `<CommandInput v-model="query" :placeholder="placeholder" @keydown="handleInputKeydown" />`; `placeholder` = single entry → `t('dialogs.moveToDialog.placeholderSingle', { name })` else `t('dialogs.moveToDialog.placeholderMultiple', { count })`.
- `<ScrollAreaRoot type="auto" class="sigma-ui-scroll-area move-to-dialog__scroll-root">` + `<ScrollAreaViewport class="sigma-ui-scroll-area__viewport move-to-dialog__viewport">` + `<ScrollBar orientation="vertical" />` + `<ScrollAreaCorner />` (imports exactly as in the address-bar dialog: `ScrollAreaRoot/Viewport/Corner` from `reka-ui`, `ScrollBar` from `@/components/ui/scroll-area`). Also copy its `@pointerdown.capture` handler idea: on pointerdown inside `.sigma-ui-scroll-area-scrollbar`, `requestAnimationFrame` refocus the input (`getInputElement()` = `document.querySelector('.move-to-dialog-input-mount input')` via a `ref` on a wrapper div around `CommandInput`).
- Inside the viewport: if no rows → `<div class="move-to-dialog__empty">{{ t('dialogs.moveToDialog.noMatchingFolders') }}</div>`; else for each rendered group a `<div class="move-to-dialog__group-heading">{{ group.label }}</div>` followed by rows. Row = `<div class="move-to-dialog__row" :data-move-to-index="index" :data-selected="index === selectedIndex || undefined" @mousemove="selectedIndex = index" @mousedown.prevent @click="confirm(item)">` containing `<FileBrowserEntryIcon :entry="item.entry" :size="18" class="move-to-dialog__icon" />`, `<span class="move-to-dialog__name"><template v-for="segment in splitHighlightSegments(item.name, item.nameIndices)"><span :class="{ 'move-to-dialog__match': segment.isMatch }">{{ segment.text }}</span></template></span>` and `<span v-if="item.displayPath !== item.name" class="move-to-dialog__path">{{ item.displayPath }}</span>`. (`FileBrowserEntryIcon` from `@/modules/navigator/components/file-browser/file-browser-entry-icon.vue`.)
- `<Separator />` (`@/components/ui/separator/separator.vue`) + hint row (`move-to-dialog__hints`, copy the markup/CSS of `.address-bar-editor__hints/__hint-block/__hint-key/__hint-label` under new `move-to-dialog__*` names). Three hints: key `Up/Down` + `t('settings.addressBar.hints.navigate')`; key `Enter` + `t('dialogs.moveToDialog.hints.moveHere')`; key `Escape` + `t('settings.addressBar.hints.close')`. Key labels are string constants in `<script>` (avoids the `no-raw-text` lint rule, same as `hintKeyLabels` in the address-bar dialog).
- Conflict dialogs: render `FileBrowserConflictDialog` and `FileBrowserTopLevelConflictDialog` bound to this component's own `useDirEntryActions()` state, copying `dir-entry-interactive.vue` lines 237-252 verbatim. Required because conflict dialog state is per `useDirEntryActions()` instance.

Script state/behavior:
- `const store = useMoveToDialogStore(); const { moveItemsTo, conflictDialogState, handleConflictResolution, handleConflictCancel, topLevelNameConflictDialogState, handleTopLevelNameConflictRename, handleTopLevelNameConflictMerge, handleTopLevelNameConflictCancel } = useDirEntryActions();`
- Refs: `query`, `selectedIndex` (0), `siblingDestinations`, `parentDestination`, `historyDestinations`, `favoriteDestinations`, `taggedDestinations`, `indexedDestinations` (all `shallowRef<MoveDestination[]>([])`, parent is an array of 0-1), `isMoving` (plain `let`).
- Static candidates, computed from stores each time: user directories (`useUserDirectories()`, name = `customTitle?.trim() || (titleKey ? t(titleKey) : getPathDisplayName(path))`, entry via `createAddressBarFallbackEntry(path, false)`), drives (`sharedDrives` from `@/modules/home/composables/use-drives` → `driveInfoToDirEntry` from `@/utils/virtual-locations`). Drives group label: `platformStore.isWindows ? t('drives') : t('locations')`; user dirs label `t('settings.addressBar.userLocations')`.
- `watch(() => store.isOpen)` on open: reset `query=''`, `selectedIndex=0`, clear `indexedDestinations`; bump `openRequestId`; `void refreshUserDirectories()`; load async (ignore result if `openRequestId` changed):
  1. `anchorDirectory = getSharedSourceDirectory(paths) ?? getParentDirectory(paths[0])` (`@/utils/file-operation-paths`, `@/utils/normalize-path`).
  2. Siblings: `resolveDirectoryContents(anchorDirectory, { includeShortcutTargets: false, includeHardLinkCounts: false })` (`@/utils/virtual-locations`) in try/catch (failure → `[]`); keep `entry.is_dir`, sort by `name.localeCompare(..., { numeric: true, sensitivity: 'base' })`, map through `createMoveDestination`.
  3. Parent: `getParentPath(anchorDirectory)` from `@/utils/normalize-path`; if non-null and not virtual → `createMoveDestination(createAddressBarFallbackEntry(parent, false))`.
  4. Recents/favorites/tagged: build path lists — recents = `userStatsStore.sortedHistory.filter(item => !item.isFile)`, favorites = `userStatsStore.favorites`, tagged = `userStatsStore.taggedItems.filter(item => !item.isFile)`. One `invoke<boolean[]>('paths_are_directories', { paths: [...union] })` (existing Tauri command; returns `false` for missing paths and symlinks to dirs — accepted) and keep only `true` ones, so stale/non-directory entries never appear. Map via `createMoveDestination(createAddressBarFallbackEntry(path, false))`.
- Filtering: every candidate list passes `isMoveDestinationAllowed(path, store.entries)` at compute time.
- `renderedGroups` computed (adds running `firstIndex` per group):
  - `query.trim() === ''`: `dedupeAcrossGroups([` nearby (siblings excluding `entry.is_hidden`; id `nearby`, label `nearbyFolders`), parent (`parent`, `parentFolder`), recent (first 10 allowed; label `settings.addressBar.recent`), favorites (`quickAccess.favorites`), tagged (`quickAccess.tagged`), user dirs, drives `])`.
  - else: pool = `dedupeAcrossGroups` of all candidate lists above (siblings INCLUDING hidden) flattened → `rankMoveDestinations(query, pool)` → group `matches` (label `matches`), then group `indexed` = `indexedDestinations` minus any path already in `matches` (`dedupeAcrossGroups([matches, indexed])` handles it). Empty groups are dropped.
- Index search: `watch(query)` → `selectedIndex = 0`; if trimmed query empty clear `indexedDestinations`; else debounced (`useDebounceFn` from `@vueuse/core`, 150 ms) call, only when `useGlobalSearchStore().indexedItemCount > 0`:
  ```ts
  invoke<DirEntry[]>('global_search_query', { query: trimmed, options: { limit: SEARCH_CONSTANTS.DEFAULT_RESULT_LIMIT, include_files: false, include_directories: true, exact_match: false, typo_tolerance: true, min_score_threshold: null } })
  ```
  (`SEARCH_CONSTANTS` from `@/constants`). Guard with an incrementing `indexRequestId` (drop stale responses); on error set `[]`. Keep `entry.is_dir` only, filter `isMoveDestinationAllowed`, map `createMoveDestination`. Do NOT use `useGlobalSearchStore().executeSearch/results` (shared state of the global-search page). Landing of index results must NOT reset `selectedIndex`; clamp it to `flatCount - 1` via a watcher on the flat count.
- `flatItems` = `renderedGroups.flatMap(group => group.items)`.
- `handleInputKeydown(event)`: ignore if `event.isComposing`; `ArrowDown`/`ArrowUp` → `preventDefault`+`stopPropagation`, wrap-around change of `selectedIndex` (no-op when empty), then `nextTick` → `document.querySelector('[data-move-to-index="N"]')?.scrollIntoView({ block: 'nearest' })` scoped to the viewport element ref; `Enter` → `preventDefault`+`stopPropagation`, `confirm(flatItems[selectedIndex])` if defined; `Escape` → `preventDefault`+`stopPropagation`, `store.close()`. (Same pattern as `handleInputKeydown` in the address-bar dialog, which proves `CommandInput` + own row selection works under `command-ignore-filter`.)
- `confirm(destination)`: if `isMoving` return; `isMoving = true`; `const sources = [...store.entries]`; `store.close()` FIRST (so conflict dialogs are not stacked over this one); `try { await moveItemsTo(sources, destination.path); } finally { isMoving = false; }`.

Styles (`<style>` unscoped, BEM block `move-to-dialog`, property order like sibling files; stylelint BEM pattern enforces the block name):
- `.sigma-ui-command-dialog:has(.move-to-dialog__scroll-root) { max-width: 560px; }` (centered by existing `.sigma-ui-dialog-content` rules; overlay keeps default blur like the command palette).
- `.move-to-dialog__viewport { max-height: min(360px, 55vh); overscroll-behavior: contain; }` and `.move-to-dialog__scroll-root { display: flex; min-height: 0; flex-direction: column; padding: 4px 0; }`. If the list does not scroll in the app, additionally set `max-height: min(360px, 55vh)` on `.move-to-dialog__scroll-root` and `max-height: inherit` on the viewport.
- Row: `display: flex; align-items: center; gap: 10px; min-height: 36px; margin: 0 6px; padding: 0 10px; border-radius: var(--radius-sm); font-size: 13px; cursor: default; user-select: none;`; `[data-selected]` → `background-color: hsl(var(--secondary)); ` (same highlight as `.sigma-ui-command-item[data-highlighted]`).
- `__icon` `flex-shrink: 0; color: hsl(var(--primary));` `__name` ellipsis, `flex: 0 1 auto`, `__path` ellipsis, `flex: 1 1 0; min-width: 0; color: hsl(var(--muted-foreground)); font-size: 0.75rem;` `__match` `color: hsl(var(--primary)); font-weight: 600;` `__group-heading` `padding: 0.5rem 1rem 0.25rem; color: hsl(var(--muted-foreground)); font-size: 0.75rem; font-weight: 500;` `__empty` `padding: 1.5rem 0.75rem; text-align: center; color: hsl(var(--muted-foreground)); font-size: var(--text-sm);` hints = copy of the address-bar hint rules.
- No `backdrop-filter` additions (WebKitGTK flicker issue already fixed elsewhere by avoiding them).

### 6. Tests (new files, vitest; copy header + style of `src/utils/__tests__/file-operation-paths.test.ts`)
- `src/utils/__tests__/fuzzy-match.test.ts`: non-subsequence → `null`; case-insensitive (`fuzzyMatch('PRJ','my projects')` non-null); correct `indices` (`'prj'` in `'Projects'` → `[0,1,3]`... compute from backward pass: assert `indices` strictly ascending and `text[i].toLowerCase()` spells the query); ranking: prefix `fuzzyMatch('doc','Documents')!.score` > `fuzzyMatch('doc','My old docs')!.score`; consecutive > scattered (`'abc'` in `'abc'` vs `'a-b-c'`); `splitHighlightSegments('Projects',[0,1,3])` → segments `Pr`(match) `o`, `j`(match), `ects`.
- `src/components/move-to-dialog/__tests__/move-to-destinations.test.ts` (use `vi.spyOn(pathComparisonCache, 'shouldFoldPathCaseForComparison').mockReturnValue(false)` as in the file-operation-paths test): `isMoveDestinationAllowed` false for current parent of any source, for the source dir itself and its descendant, for `LOCATIONS_VIRTUAL_PATH`; true for a sibling folder and for the grandparent. `rankMoveDestinations`: name match outranks path-only match; dropped when no match; sets `nameIndices`. `dedupeAcrossGroups`: removes later duplicate, removes emptied groups.
- Extend `src/modules/navigator/components/file-browser/utils/__tests__/context-menu-action-visibility.test.ts`: `'move-to'` visible for a normal file on `linux` platform, hidden for `LOCATIONS_VIRTUAL_PATH` and for a protected mount root (`'C:/'` with platform `'windows'`).

## Critical files & anchors
- `src/components/dir-entry-interactive/dir-entry-interactive.vue` lines 237-252: conflict dialog markup to copy into the new dialog.
- `src/modules/navigator/components/file-browser/address-bar-editor-dialog.vue` (`handleInputKeydown`, template 1188-1331, styles 1334-1488): proven `CommandDialog`+`CommandInput`+custom rows pattern to mirror.
- `src/composables/use-copy-move-with-conflicts.ts` `performCopyMoveWithConflicts` (line 50): all move validation/conflict/progress behavior reused as-is.
- `src/modules/navigator/components/file-browser/composables/use-file-browser-selection.ts` `handleContextMenuAction` (line 930): where the file-browser + status-bar path opens the dialog.

## Verification
Prereqs: `npm install` already done; Linux dev run with `npm run tauri:dev` (working dir repo root). Global-search index must have finished scanning for the "Indexed folders" check (Settings → Search → global search → scan).
1. `npm run test:unit:run -- src/utils/__tests__/fuzzy-match.test.ts src/components/move-to-dialog src/modules/navigator/components/file-browser/utils/__tests__/context-menu-action-visibility.test.ts` → all pass.
2. `npm run ts` (vue-tsc) → no errors; `npm run lint:check` → clean.
3. Manual in `npm run tauri:dev`:
   - Create `~/tmp-move-test/{alpha-projects,beta,file.txt}`. Right-click `file.txt` → "Move to..." appears (below Archive submenu) → centered modal, input focused, placeholder `Move "file.txt" to...`, list shows group "Nearby folders" with `alpha-projects` and `beta` (the current folder `tmp-move-test` is NOT listed), then Recent/User locations/drives groups.
   - Type `aprj` → `alpha-projects` listed first under "Matches" with `a`,`p`,`r`,`j` highlighted; Enter → modal closes, progress/moved toast shows, `file.txt` disappears from `tmp-move-test` and is present in `alpha-projects` (browse to confirm).
   - Select 2 items (Ctrl+click) → status-bar actions dropdown also contains "Move to..." and placeholder reads `Move 2 items to...`.
   - Right-click a folder entry on the Home/quick-access panel (dir-entry-interactive path) → "Move to..." works (hidden for a drive root like `/`).
   - Put a same-named file in the destination → conflict dialog appears after the picker closes.
   - Type a folder name that exists deep on disk but not in suggestions → appears under "Indexed folders".
   - Escape closes without moving; Up/Down wraps and keeps selected row scrolled into view; mouse hover moves highlight; modal looks consistent with the command palette (rounded items, same blur overlay).

## Assumptions & contingencies
- Hidden folders are excluded from the empty-query "Nearby folders" only; they are searchable.
- Symlinks to directories are not suggested from recents/favorites/tagged (`paths_are_directories` uses `symlink_metadata`); they remain reachable via siblings/index.
- No keyboard shortcut is added for "Move to...".
- If `ScrollAreaViewport` does not constrain height with `max-height` alone, apply the fallback CSS noted in step 5 (max-height on the root + `inherit` on the viewport).
- If `dedupeAcrossGroups`/`isMoveDestinationAllowed` tests fail on Windows-style path casing, they must use `normalizePathForComparison` (already specified), not raw string compare.
