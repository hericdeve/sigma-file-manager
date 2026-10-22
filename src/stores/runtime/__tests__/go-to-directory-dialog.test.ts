// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

import { beforeEach, describe, expect, it } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { useGoToDirectoryDialogStore } from '@/stores/runtime/go-to-directory-dialog';

describe('useGoToDirectoryDialogStore', () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it('starts closed', () => {
    const store = useGoToDirectoryDialogStore();
    expect(store.isOpen).toBe(false);
  });

  it('opens and closes', () => {
    const store = useGoToDirectoryDialogStore();
    store.open();
    expect(store.isOpen).toBe(true);

    store.close();
    expect(store.isOpen).toBe(false);
  });

  it('toggles open state', () => {
    const store = useGoToDirectoryDialogStore();
    expect(store.isOpen).toBe(false);

    store.toggle();
    expect(store.isOpen).toBe(true);

    store.toggle();
    expect(store.isOpen).toBe(false);
  });
});
