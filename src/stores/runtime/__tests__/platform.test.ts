// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

import {
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { canUseDefaultFileManager, usePlatformStore } from '@/stores/runtime/platform';

const invokeMock = vi.hoisted(() => vi.fn());
const initPlatformInfoMock = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}));

vi.mock('@/utils/platform-info', () => ({
  initPlatformInfo: initPlatformInfoMock,
}));

describe('platform capabilities', () => {
  it('allows the default file manager integration for direct Windows installations', () => {
    expect(canUseDefaultFileManager('windows', true)).toBe(true);
  });

  it('disables the default file manager integration when the backend reports it unavailable', () => {
    expect(canUseDefaultFileManager('windows', false)).toBe(false);
  });

  it('disables the default file manager integration on other platforms', () => {
    expect(canUseDefaultFileManager('linux', true)).toBe(false);
    expect(canUseDefaultFileManager('macos', true)).toBe(false);
  });
});

describe('usePlatformStore', () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    invokeMock.mockReset();
    initPlatformInfoMock.mockReset();
  });

  it('disables client decorations when running in a tiling window manager', async () => {
    initPlatformInfoMock.mockResolvedValue({
      os: 'linux',
      arch: 'x64',
      pathSeparator: '/',
      isWindows: false,
      isMacos: false,
      isLinux: true,
      isTilingWindowManager: true,
    });
    invokeMock.mockResolvedValue(false);

    const platformStore = usePlatformStore();
    await platformStore.init();

    expect(platformStore.isTilingWindowManager).toBe(true);
    expect(platformStore.shouldShowClientDecorations).toBe(false);
  });

  it('enables client decorations when not running in a tiling window manager', async () => {
    initPlatformInfoMock.mockResolvedValue({
      os: 'linux',
      arch: 'x64',
      pathSeparator: '/',
      isWindows: false,
      isMacos: false,
      isLinux: true,
      isTilingWindowManager: false,
    });
    invokeMock.mockResolvedValue(false);

    const platformStore = usePlatformStore();
    await platformStore.init();

    expect(platformStore.isTilingWindowManager).toBe(false);
    expect(platformStore.shouldShowClientDecorations).toBe(true);
  });
});
