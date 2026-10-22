// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

export interface ParsedRgba {
  r: number;
  g: number;
  b: number;
  a?: number;
}

export function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rNorm = r / 255;
  const gNorm = g / 255;
  const bNorm = b / 255;

  const max = Math.max(rNorm, gNorm, bNorm);
  const min = Math.min(rNorm, gNorm, bNorm);
  const delta = max - min;

  let h = 0;
  let s = 0;
  const l = (max + min) / 2;

  if (delta !== 0) {
    s = l > 0.5 ? delta / (2 - max - min) : delta / (max + min);

    switch (max) {
      case rNorm:
        h = ((gNorm - bNorm) / delta + (gNorm < bNorm ? 6 : 0)) / 6;
        break;
      case gNorm:
        h = ((bNorm - rNorm) / delta + 2) / 6;
        break;
      case bNorm:
        h = ((rNorm - gNorm) / delta + 4) / 6;
        break;
    }
  }

  const hDeg = Math.round(h * 360 * 10) / 10;
  const sPct = Math.round(s * 100 * 10) / 10;
  const lPct = Math.round(l * 100 * 10) / 10;

  return [hDeg, sPct, lPct];
}

export function parseHexColor(hex: string): ParsedRgba | null {
  const clean = hex.trim().replace(/^#/, '');

  if (clean.length === 3 || clean.length === 4) {
    const r = parseInt(clean[0] + clean[0], 16);
    const g = parseInt(clean[1] + clean[1], 16);
    const b = parseInt(clean[2] + clean[2], 16);
    const a = clean.length === 4 ? parseInt(clean[3] + clean[3], 16) / 255 : undefined;

    if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) {
      return null;
    }

    return {
      r,
      g,
      b,
      a,
    };
  }

  if (clean.length === 6 || clean.length === 8) {
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    const a = clean.length === 8 ? parseInt(clean.slice(6, 8), 16) / 255 : undefined;

    if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) {
      return null;
    }

    return {
      r,
      g,
      b,
      a,
    };
  }

  return null;
}

export function parseRgbColor(rgb: string): ParsedRgba | null {
  const match = rgb.trim().match(/^rgba?\(\s*([0-9.]+)\s*[, ]\s*([0-9.]+)\s*[, ]\s*([0-9.]+)(?:\s*[/,]\s*([0-9.%]+))?\s*\)$/i);

  if (!match) {
    return null;
  }

  const r = parseFloat(match[1]);
  const g = parseFloat(match[2]);
  const b = parseFloat(match[3]);
  let a: number | undefined;

  if (match[4] !== undefined) {
    if (match[4].endsWith('%')) {
      a = parseFloat(match[4]) / 100;
    }
    else {
      a = parseFloat(match[4]);
    }
  }

  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) {
    return null;
  }

  return {
    r,
    g,
    b,
    a,
  };
}

export function parseHslColor(hsl: string): {
  h: number;
  s: number;
  l: number;
  a?: number;
} | null {
  const match = hsl.trim().match(/^hsla?\(\s*([0-9.]+)(?:deg)?\s*[, ]\s*([0-9.]+)%\s*[, ]\s*([0-9.]+)%(?:\s*[/,]\s*([0-9.%]+))?\s*\)$/i);

  if (!match) {
    return null;
  }

  const h = parseFloat(match[1]);
  const s = parseFloat(match[2]);
  const l = parseFloat(match[3]);
  let a: number | undefined;

  if (match[4] !== undefined) {
    if (match[4].endsWith('%')) {
      a = parseFloat(match[4]) / 100;
    }
    else {
      a = parseFloat(match[4]);
    }
  }

  if (Number.isNaN(h) || Number.isNaN(s) || Number.isNaN(l)) {
    return null;
  }

  return {
    h,
    s,
    l,
    a,
  };
}

export function calculateLuminance(r: number, g: number, b: number): number {
  const rNorm = r / 255;
  const gNorm = g / 255;
  const bNorm = b / 255;

  function toLinear(c: number): number {
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  }

  return 0.2126 * toLinear(rNorm) + 0.7152 * toLinear(gNorm) + 0.0722 * toLinear(bNorm);
}

export function normalizeThemeVariable(value: string): string {
  const trimmed = value.trim();

  // 1. Hex color
  if (trimmed.startsWith('#')) {
    const parsed = parseHexColor(trimmed);

    if (parsed) {
      const [h, s, l] = rgbToHsl(parsed.r, parsed.g, parsed.b);

      if (parsed.a !== undefined && parsed.a < 1) {
        const roundedAlpha = Math.round(parsed.a * 100) / 100;
        return `${h} ${s}% ${l}% / ${roundedAlpha}`;
      }

      return `${h} ${s}% ${l}%`;
    }
  }

  // 2. rgb(...) or rgba(...)
  if (trimmed.startsWith('rgb(') || trimmed.startsWith('rgba(')) {
    const parsed = parseRgbColor(trimmed);

    if (parsed) {
      const [h, s, l] = rgbToHsl(parsed.r, parsed.g, parsed.b);

      if (parsed.a !== undefined && parsed.a < 1) {
        const roundedAlpha = Math.round(parsed.a * 100) / 100;
        return `${h} ${s}% ${l}% / ${roundedAlpha}`;
      }

      return `${h} ${s}% ${l}%`;
    }
  }

  // 3. hsl(...) or hsla(...)
  if (trimmed.startsWith('hsl(') || trimmed.startsWith('hsla(')) {
    const parsed = parseHslColor(trimmed);

    if (parsed) {
      if (parsed.a !== undefined && parsed.a < 1) {
        const roundedAlpha = Math.round(parsed.a * 100) / 100;
        return `${parsed.h} ${parsed.s}% ${parsed.l}% / ${roundedAlpha}`;
      }

      return `${parsed.h} ${parsed.s}% ${parsed.l}%`;
    }
  }

  return trimmed;
}

export function resolveBaseTheme(
  baseTheme?: string,
  backgroundVariable?: string,
): 'light' | 'dark' {
  if (baseTheme === 'light' || baseTheme === 'dark') {
    return baseTheme;
  }

  if (backgroundVariable) {
    const trimmed = backgroundVariable.trim();

    // Check hex
    if (trimmed.startsWith('#')) {
      const parsed = parseHexColor(trimmed);

      if (parsed) {
        return calculateLuminance(parsed.r, parsed.g, parsed.b) < 0.5 ? 'dark' : 'light';
      }
    }

    // Check rgb
    if (trimmed.startsWith('rgb')) {
      const parsed = parseRgbColor(trimmed);

      if (parsed) {
        return calculateLuminance(parsed.r, parsed.g, parsed.b) < 0.5 ? 'dark' : 'light';
      }
    }

    // Check hsl or raw space-separated HSL channels (e.g. "225 10% 16%")
    const hslMatch = trimmed.match(/(?:hsla?\(\s*)?[0-9.]+(?:deg)?\s*[, ]\s*[0-9.]+%?\s*[, ]\s*([0-9.]+)%/i);

    if (hslMatch) {
      const lightness = parseFloat(hslMatch[1]);
      return lightness < 50 ? 'dark' : 'light';
    }
  }

  return 'dark';
}
