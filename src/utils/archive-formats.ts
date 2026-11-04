// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

export const ARCHIVE_COMPOUND_EXTENSIONS = [
  '.tar.gz',
  '.tar.xz',
  '.tar.bz2',
  '.tgz',
  '.txz',
  '.tbz2',
  '.tar',
  '.zip',
  '.7z',
] as const;

export function isSupportedArchiveFileName(fileName: string): boolean {
  const lower = fileName.toLowerCase();
  return ARCHIVE_COMPOUND_EXTENSIONS.some(ext => lower.endsWith(ext));
}

export function getArchiveStem(fileName: string): string {
  const lower = fileName.toLowerCase();

  for (const ext of ARCHIVE_COMPOUND_EXTENSIONS) {
    if (lower.endsWith(ext)) {
      const stem = fileName.slice(0, -ext.length);

      if (stem.length > 0) {
        return stem;
      }
    }
  }

  const lastDot = fileName.lastIndexOf('.');

  if (lastDot > 0) {
    return fileName.slice(0, lastDot);
  }

  return fileName;
}
