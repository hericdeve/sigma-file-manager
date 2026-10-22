// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

import { describe, expect, it } from 'vitest';
import {
  parseHexColor,
  parseRgbColor,
  parseHslColor,
  rgbToHsl,
  calculateLuminance,
  normalizeThemeVariable,
  resolveBaseTheme,
} from '@/modules/themes/color-utils';

describe('color-utils', () => {
  describe('parseHexColor', () => {
    it('parses 3-digit and 6-digit hex colors', () => {
      expect(parseHexColor('#fff')).toEqual({
        r: 255,
        g: 255,
        b: 255,
        a: undefined,
      });
      expect(parseHexColor('#000')).toEqual({
        r: 0,
        g: 0,
        b: 0,
        a: undefined,
      });
      expect(parseHexColor('#58a6ff')).toEqual({
        r: 88,
        g: 166,
        b: 255,
        a: undefined,
      });
    });

    it('parses 4-digit and 8-digit hex colors with alpha', () => {
      expect(parseHexColor('#ffff')).toEqual({
        r: 255,
        g: 255,
        b: 255,
        a: 1,
      });
      const withAlpha = parseHexColor('#58a6ff80');
      expect(withAlpha?.r).toBe(88);
      expect(withAlpha?.g).toBe(166);
      expect(withAlpha?.b).toBe(255);
      expect(Math.round((withAlpha?.a ?? 0) * 100) / 100).toBe(0.5);
    });

    it('returns null for invalid hex', () => {
      expect(parseHexColor('not-a-hex')).toBeNull();
      expect(parseHexColor('#12')).toBeNull();
      expect(parseHexColor('#12345')).toBeNull();
    });
  });

  describe('rgbToHsl', () => {
    it('converts rgb channels to HSL degrees and percentages', () => {
      expect(rgbToHsl(255, 0, 0)).toEqual([0, 100, 50]);
      expect(rgbToHsl(0, 255, 0)).toEqual([120, 100, 50]);
      expect(rgbToHsl(0, 0, 255)).toEqual([240, 100, 50]);
      expect(rgbToHsl(0, 0, 0)).toEqual([0, 0, 0]);
      expect(rgbToHsl(255, 255, 255)).toEqual([0, 0, 100]);
    });
  });

  describe('parseRgbColor and parseHslColor', () => {
    it('parses rgb and rgba strings', () => {
      expect(parseRgbColor('rgb(255, 0, 128)')).toEqual({
        r: 255,
        g: 0,
        b: 128,
        a: undefined,
      });
      expect(parseRgbColor('rgba(255, 0, 128, 0.5)')).toEqual({
        r: 255,
        g: 0,
        b: 128,
        a: 0.5,
      });
    });

    it('parses hsl strings', () => {
      expect(parseHslColor('hsl(212, 100%, 67%)')).toEqual({
        h: 212,
        s: 100,
        l: 67,
        a: undefined,
      });
      expect(parseHslColor('hsla(212, 100%, 67%, 0.8)')).toEqual({
        h: 212,
        s: 100,
        l: 67,
        a: 0.8,
      });
    });
  });

  describe('calculateLuminance', () => {
    it('calculates correct relative luminance', () => {
      expect(calculateLuminance(0, 0, 0)).toBe(0);
      expect(calculateLuminance(255, 255, 255)).toBe(1);
      expect(calculateLuminance(88, 166, 255)).toBeGreaterThan(0.3);
    });
  });

  describe('normalizeThemeVariable', () => {
    it('converts hex colors to space-separated HSL channels', () => {
      expect(normalizeThemeVariable('#58a6ff')).toBe('212 100% 67.3%');
      expect(normalizeThemeVariable('#010409')).toBe('217.5 80% 2%');
    });

    it('converts hex colors with alpha to HSL channels with slash alpha', () => {
      expect(normalizeThemeVariable('#58a6ff80')).toBe('212 100% 67.3% / 0.5');
    });

    it('converts rgb/rgba syntax to HSL channels', () => {
      expect(normalizeThemeVariable('rgb(255, 0, 0)')).toBe('0 100% 50%');
      expect(normalizeThemeVariable('rgba(0, 0, 255, 0.5)')).toBe('240 100% 50% / 0.5');
    });

    it('strips hsl/hsla wrappers into space-separated format', () => {
      expect(normalizeThemeVariable('hsl(211, 100%, 67%)')).toBe('211 100% 67%');
      expect(normalizeThemeVariable('hsla(211, 100%, 67%, 0.8)')).toBe('211 100% 67% / 0.8');
    });

    it('preserves already space-separated HSL values and non-color strings', () => {
      expect(normalizeThemeVariable('225 10% 16%')).toBe('225 10% 16%');
      expect(normalizeThemeVariable('12px')).toBe('12px');
      expect(normalizeThemeVariable('0.5rem')).toBe('0.5rem');
    });
  });

  describe('resolveBaseTheme', () => {
    it('respects explicit light or dark setting', () => {
      expect(resolveBaseTheme('dark', '#ffffff')).toBe('dark');
      expect(resolveBaseTheme('light', '#000000')).toBe('light');
    });

    it('auto-detects base theme from background hex luminance', () => {
      expect(resolveBaseTheme('auto', '#010409')).toBe('dark');
      expect(resolveBaseTheme('auto', '#ffffff')).toBe('light');
    });

    it('auto-detects base theme from space-separated HSL lightness', () => {
      expect(resolveBaseTheme('auto', '225 10% 16%')).toBe('dark');
      expect(resolveBaseTheme('auto', '220 14% 98%')).toBe('light');
    });
  });
});
