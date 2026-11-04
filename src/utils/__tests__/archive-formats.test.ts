// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

import { describe, it, expect } from 'vitest';
import { isSupportedArchiveFileName, getArchiveStem } from '../archive-formats';

describe('archive-formats', () => {
  it('identifies supported archive files', () => {
    expect(isSupportedArchiveFileName('test.zip')).toBe(true);
    expect(isSupportedArchiveFileName('test.tar.gz')).toBe(true);
    expect(isSupportedArchiveFileName('test.tgz')).toBe(true);
    expect(isSupportedArchiveFileName('test.tar.xz')).toBe(true);
    expect(isSupportedArchiveFileName('test.txz')).toBe(true);
    expect(isSupportedArchiveFileName('test.tar.bz2')).toBe(true);
    expect(isSupportedArchiveFileName('test.tbz2')).toBe(true);
    expect(isSupportedArchiveFileName('test.tar')).toBe(true);
    expect(isSupportedArchiveFileName('test.7z')).toBe(true);
    expect(isSupportedArchiveFileName('TEST.TAR.GZ')).toBe(true);
    expect(isSupportedArchiveFileName('test.txt')).toBe(false);
    expect(isSupportedArchiveFileName('test.tar.gz.bak')).toBe(false);
  });

  it('correctly extracts stems from archive filenames', () => {
    expect(getArchiveStem('my-archive.zip')).toBe('my-archive');
    expect(getArchiveStem('my-archive.tar.gz')).toBe('my-archive');
    expect(getArchiveStem('my-archive.tar.xz')).toBe('my-archive');
    expect(getArchiveStem('my-archive.tar.bz2')).toBe('my-archive');
    expect(getArchiveStem('my-archive.tgz')).toBe('my-archive');
    expect(getArchiveStem('my-archive.7z')).toBe('my-archive');
    expect(getArchiveStem('MY-ARCHIVE.TAR.GZ')).toBe('MY-ARCHIVE');
    expect(getArchiveStem('plain-file.txt')).toBe('plain-file');
  });
});
