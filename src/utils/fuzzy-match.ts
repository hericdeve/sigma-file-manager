// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

export interface FuzzyMatch {
  score: number;
  indices: number[];
}

const WORD_SEPARATORS: Record<string, true> = {
  '/': true,
  '\\': true,
  '-': true,
  '_': true,
  '.': true,
  ' ': true,
};

export function fuzzyMatch(query: string, text: string): FuzzyMatch | null {
  const q = query.replace(/\s+/g, '').toLowerCase();

  if (q === '') {
    return {
      score: 0,
      indices: [],
    };
  }

  if (text.length === 0) {
    return null;
  }

  const lowerText = text.toLowerCase();

  // Forward pass: greedy scan left-to-right matching q[0..]
  let qIdx = 0;
  let endIndex = -1;

  for (let i = 0; i < text.length && qIdx < q.length; i++) {
    if (lowerText[i] === q[qIdx]) {
      qIdx++;

      if (qIdx === q.length) {
        endIndex = i;
        break;
      }
    }
  }

  if (qIdx < q.length || endIndex === -1) {
    return null;
  }

  // Backward pass: starting at endIndex, scan right-to-left matching q reversed
  const indices: number[] = new Array(q.length);
  let matchQIdx = q.length - 1;

  for (let i = endIndex; i >= 0 && matchQIdx >= 0; i--) {
    if (lowerText[i] === q[matchQIdx]) {
      indices[matchQIdx] = i;
      matchQIdx--;
    }
  }

  // Scoring
  let score = 0;

  for (let k = 0; k < indices.length; k++) {
    const idx = indices[k];

    // +16 per matched char
    score += 16;

    if (k > 0 && idx === indices[k - 1] + 1) {
      // +24 if consecutive
      score += 24;
    }
    else if (k > 0) {
      // gap penalty
      score -= Math.min(idx - indices[k - 1] - 1, 10);
    }

    if (idx === 0 || WORD_SEPARATORS[text[idx - 1]]) {
      // +16 word start
      score += 16;
    }
    else if (
      text[idx - 1] >= 'a'
      && text[idx - 1] <= 'z'
      && text[idx] >= 'A'
      && text[idx] <= 'Z'
    ) {
      // +12 camelCase hump
      score += 12;
    }
  }

  if (indices[0] === 0) {
    score += 24;
  }

  score -= Math.min(indices[0], 20);

  if (text.length === q.length) {
    score += 100;
  }

  score -= (text.length - indices.length) * 0.1;

  return {
    score,
    indices,
  };
}

export function splitHighlightSegments(
  text: string,
  indices: number[],
): {
  text: string;
  isMatch: boolean;
}[] {
  if (text.length === 0) {
    return [];
  }

  if (indices.length === 0) {
    return [{
      text,
      isMatch: false,
    }];
  }

  const matchSet = new Set(indices);
  const segments: {
    text: string;
    isMatch: boolean;
  }[] = [];
  let currentMatch = matchSet.has(0);
  let start = 0;

  for (let i = 1; i < text.length; i++) {
    const isMatch = matchSet.has(i);

    if (isMatch !== currentMatch) {
      segments.push({
        text: text.slice(start, i),
        isMatch: currentMatch,
      });
      start = i;
      currentMatch = isMatch;
    }
  }

  segments.push({
    text: text.slice(start),
    isMatch: currentMatch,
  });
  return segments;
}
