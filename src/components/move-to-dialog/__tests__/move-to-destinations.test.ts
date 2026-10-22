// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

import {
  describe, it, expect, vi, beforeEach, afterEach,
} from 'vitest';
import type { DirEntry } from '@/types/dir-entry';
import {
  createMoveDestination,
  isMoveDestinationAllowed,
  rankMoveDestinations,
  dedupeAcrossGroups,
  type MoveDestinationGroup,
} from '@/components/move-to-dialog/move-to-destinations';
import * as pathComparisonCache from '@/utils/path-comparison-volume-cache';
import { LOCATIONS_VIRTUAL_PATH } from '@/utils/virtual-path-constants';

function createMockDirEntry(path: string, isDir: boolean = true, name?: string): DirEntry {
  const finalName = name || path.replace(/\\/g, '/').split('/').filter(Boolean).pop() || path;
  return {
    name: finalName,
    ext: isDir ? null : 'txt',
    mime: null,
    path,
    size: 0,
    item_count: null,
    modified_time: 0,
    accessed_time: 0,
    created_time: 0,
    is_file: !isDir,
    is_dir: isDir,
    is_symlink: false,
    is_hidden: false,
  };
}

describe('move-to-destinations', () => {
  beforeEach(() => {
    vi.spyOn(pathComparisonCache, 'shouldFoldPathCaseForComparison').mockReturnValue(false);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  describe('createMoveDestination', () => {
    it('creates destination with normalized path and default nameIndices', () => {
      const entry = createMockDirEntry('C:\\Users\\Documents', true);
      const dest = createMoveDestination(entry);
      expect(dest.path).toBe('C:/Users/Documents');
      expect(dest.name).toBe('Documents');
      expect(dest.nameIndices).toEqual([]);
      expect(dest.entry).toBe(entry);
    });
  });

  describe('isMoveDestinationAllowed', () => {
    it('disallows virtual location path', () => {
      const sources = [createMockDirEntry('/home/user/file.txt', false)];
      expect(isMoveDestinationAllowed(LOCATIONS_VIRTUAL_PATH, sources)).toBe(false);
    });

    it('disallows current parent directory of any source', () => {
      const sources = [
        createMockDirEntry('/home/user/file.txt', false),
        createMockDirEntry('/home/user/image.png', false),
      ];
      expect(isMoveDestinationAllowed('/home/user', sources)).toBe(false);
      expect(isMoveDestinationAllowed('/home/user/', sources)).toBe(false);
    });

    it('disallows source directory itself and its descendants when moving directory', () => {
      const sources = [createMockDirEntry('/home/user/my-folder', true)];
      expect(isMoveDestinationAllowed('/home/user/my-folder', sources)).toBe(false);
      expect(isMoveDestinationAllowed('/home/user/my-folder/subfolder', sources)).toBe(false);
      expect(isMoveDestinationAllowed('/home/user/my-folder/subfolder/deep', sources)).toBe(false);
    });

    it('allows sibling folder and grandparent directory', () => {
      const sources = [createMockDirEntry('/home/user/file.txt', false)];
      expect(isMoveDestinationAllowed('/home/user/sibling-folder', sources)).toBe(true);
      expect(isMoveDestinationAllowed('/home', sources)).toBe(true);
    });
  });

  describe('rankMoveDestinations', () => {
    it('prioritizes name match over displayPath-only match', () => {
      const nameMatchDest = createMoveDestination(createMockDirEntry('/alpha/beta/project', true, 'project'));
      const pathMatchDest = createMoveDestination(createMockDirEntry('/project/sub/data', true, 'data'));

      const ranked = rankMoveDestinations('project', [pathMatchDest, nameMatchDest]);

      expect(ranked.length).toBe(2);
      expect(ranked[0].path).toBe('/alpha/beta/project');
      expect(ranked[0].nameIndices.length).toBeGreaterThan(0);
      expect(ranked[1].path).toBe('/project/sub/data');
      expect(ranked[1].nameIndices).toEqual([]);
    });

    it('drops destinations that do not match the query', () => {
      const dest1 = createMoveDestination(createMockDirEntry('/tmp/alpha', true));
      const dest2 = createMoveDestination(createMockDirEntry('/tmp/beta', true));

      const ranked = rankMoveDestinations('alpha', [dest1, dest2]);

      expect(ranked.length).toBe(1);
      expect(ranked[0].path).toBe('/tmp/alpha');
    });

    it('sets nameIndices for name matches and leaves input destinations unmodified', () => {
      const original = createMoveDestination(createMockDirEntry('/tmp/Projects', true));
      expect(original.nameIndices).toEqual([]);

      const ranked = rankMoveDestinations('prj', [original]);

      expect(ranked.length).toBe(1);
      expect(ranked[0].nameIndices).toEqual([0, 1, 3]);
      expect(original.nameIndices).toEqual([]);
    });
  });

  describe('dedupeAcrossGroups', () => {
    it('removes duplicate paths appearing in later groups or earlier in same group', () => {
      const destA = createMoveDestination(createMockDirEntry('/tmp/folderA', true));
      const destB = createMoveDestination(createMockDirEntry('/tmp/folderB', true));
      const destADuplicate = createMoveDestination(createMockDirEntry('/tmp/folderA', true));
      const destC = createMoveDestination(createMockDirEntry('/tmp/folderC', true));

      const groups: MoveDestinationGroup[] = [
        {
          id: 'group1',
          label: 'Group 1',
          items: [destA, destB, destADuplicate],
        },
        {
          id: 'group2',
          label: 'Group 2',
          items: [destA, destC],
        },
      ];

      const deduped = dedupeAcrossGroups(groups);

      expect(deduped.length).toBe(2);
      expect(deduped[0].items.map(d => d.path)).toEqual(['/tmp/folderA', '/tmp/folderB']);
      expect(deduped[1].items.map(d => d.path)).toEqual(['/tmp/folderC']);
    });

    it('removes groups that become empty after deduplication', () => {
      const destA = createMoveDestination(createMockDirEntry('/tmp/folderA', true));

      const groups: MoveDestinationGroup[] = [
        {
          id: 'group1',
          label: 'Group 1',
          items: [destA],
        },
        {
          id: 'group2',
          label: 'Group 2',
          items: [destA],
        },
      ];

      const deduped = dedupeAcrossGroups(groups);

      expect(deduped.length).toBe(1);
      expect(deduped[0].id).toBe('group1');
    });
  });
});
