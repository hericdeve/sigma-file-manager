// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

import type { DirEntry } from '@/types/dir-entry';
import {
  arePathsEquivalent,
  isDestinationInsideAnySourceDirectory,
  normalizePathForComparison,
} from '@/utils/file-operation-paths';
import { fuzzyMatch } from '@/utils/fuzzy-match';
import normalizePath, {
  getParentDirectory,
  getPathDisplayName,
  getPathDisplayValue,
} from '@/utils/normalize-path';
import { isVirtualDirectoryPath } from '@/utils/virtual-path-constants';

export interface MoveDestination {
  path: string;
  name: string;
  displayPath: string;
  entry: DirEntry;
  nameIndices: number[];
}

export interface MoveDestinationGroup {
  id: string;
  label: string;
  items: MoveDestination[];
}

export function createMoveDestination(entry: DirEntry): MoveDestination {
  const path = normalizePath(entry.path);
  const name = entry.name || getPathDisplayName(path) || path;
  const displayPath = getPathDisplayValue(path);
  const nameIndices: number[] = [];

  return {
    path,
    name,
    displayPath,
    entry,
    nameIndices,
  };
}

export function isMoveDestinationAllowed(
  destinationPath: string,
  sources: DirEntry[],
): boolean {
  if (isVirtualDirectoryPath(destinationPath)) {
    return false;
  }

  const isCurrentParentOfAnySource = sources.some(source =>
    arePathsEquivalent(getParentDirectory(source.path), destinationPath),
  );

  if (isCurrentParentOfAnySource) {
    return false;
  }

  const sourcePaths = sources.map(source => source.path);
  const sourceIsDir = sources.map(source => source.is_dir);

  if (
    isDestinationInsideAnySourceDirectory(
      destinationPath,
      sourcePaths,
      sourceIsDir,
    )
  ) {
    return false;
  }

  return true;
}

export function rankMoveDestinations(
  query: string,
  destinations: MoveDestination[],
): MoveDestination[] {
  const scoredDestinations: {
    destination: MoveDestination;
    score: number;
  }[] = [];

  for (const destination of destinations) {
    const nameMatch = fuzzyMatch(query, destination.name);

    if (nameMatch) {
      scoredDestinations.push({
        destination: {
          ...destination,
          nameIndices: nameMatch.indices,
        },
        score: nameMatch.score + 1000,
      });
      continue;
    }

    const pathMatch = fuzzyMatch(query, destination.displayPath);

    if (pathMatch) {
      scoredDestinations.push({
        destination: {
          ...destination,
          nameIndices: [],
        },
        score: pathMatch.score,
      });
    }
  }

  scoredDestinations.sort((a, b) => {
    if (b.score !== a.score) {
      return b.score - a.score;
    }

    return a.destination.name.localeCompare(b.destination.name, undefined, {
      numeric: true,
      sensitivity: 'base',
    });
  });

  return scoredDestinations.map(item => item.destination);
}

export function dedupeAcrossGroups(
  groups: MoveDestinationGroup[],
): MoveDestinationGroup[] {
  const seenPaths = new Set<string>();
  const result: MoveDestinationGroup[] = [];

  for (const group of groups) {
    const items: MoveDestination[] = [];

    for (const item of group.items) {
      const key = normalizePathForComparison(item.path);

      if (!seenPaths.has(key)) {
        seenPaths.add(key);
        items.push(item);
      }
    }

    if (items.length > 0) {
      result.push({
        id: group.id,
        label: group.label,
        items,
      });
    }
  }

  return result;
}
