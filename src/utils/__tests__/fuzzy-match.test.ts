// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

import { describe, it, expect } from 'vitest';
import { fuzzyMatch, splitHighlightSegments } from '@/utils/fuzzy-match';

describe('fuzzy-match', () => {
  describe('fuzzyMatch', () => {
    it('returns empty indices and score 0 for empty query', () => {
      const match = fuzzyMatch('', 'any text');
      expect(match).toEqual({
        score: 0,
        indices: [],
      });
    });

    it('returns empty indices and score 0 for whitespace-only query', () => {
      const match = fuzzyMatch('   ', 'any text');
      expect(match).toEqual({
        score: 0,
        indices: [],
      });
    });

    it('returns null for empty text with non-empty query', () => {
      expect(fuzzyMatch('a', '')).toBeNull();
    });

    it('returns null when query is not a subsequence', () => {
      expect(fuzzyMatch('xyz', 'alphabet')).toBeNull();
      expect(fuzzyMatch('projx', 'projects')).toBeNull();
    });

    it('matches case-insensitively', () => {
      const match = fuzzyMatch('PRJ', 'my projects');
      expect(match).not.toBeNull();
    });

    it('returns strictly ascending indices that spell out the query', () => {
      const text = 'Projects';
      const query = 'prj';
      const match = fuzzyMatch(query, text);
      expect(match).not.toBeNull();
      const indices = match!.indices;

      expect(indices.length).toBe(query.length);

      for (let i = 0; i < indices.length - 1; i++) {
        expect(indices[i]).toBeLessThan(indices[i + 1]);
      }

      const reconstructed = indices.map(idx => text[idx].toLowerCase()).join('');
      expect(reconstructed).toBe(query.toLowerCase());
      expect(indices).toEqual([0, 1, 3]);
    });

    it('ranks prefix match higher than interior match', () => {
      const prefixMatch = fuzzyMatch('doc', 'Documents');
      const interiorMatch = fuzzyMatch('doc', 'My old docs');
      expect(prefixMatch).not.toBeNull();
      expect(interiorMatch).not.toBeNull();
      expect(prefixMatch!.score).toBeGreaterThan(interiorMatch!.score);
    });

    it('ranks consecutive characters higher than scattered characters', () => {
      const consecutiveMatch = fuzzyMatch('abc', 'abc');
      const scatteredMatch = fuzzyMatch('abc', 'a-b-c');
      expect(consecutiveMatch).not.toBeNull();
      expect(scatteredMatch).not.toBeNull();
      expect(consecutiveMatch!.score).toBeGreaterThan(scatteredMatch!.score);
    });
  });

  describe('splitHighlightSegments', () => {
    it('returns empty array for empty text', () => {
      expect(splitHighlightSegments('', [])).toEqual([]);
      expect(splitHighlightSegments('', [0, 1])).toEqual([]);
    });

    it('returns single unhighlighted segment when indices is empty', () => {
      expect(splitHighlightSegments('Projects', [])).toEqual([
        {
          text: 'Projects',
          isMatch: false,
        },
      ]);
    });

    it('splits and merges consecutive match and non-match segments', () => {
      expect(splitHighlightSegments('Projects', [0, 1, 3])).toEqual([
        {
          text: 'Pr',
          isMatch: true,
        },
        {
          text: 'o',
          isMatch: false,
        },
        {
          text: 'j',
          isMatch: true,
        },
        {
          text: 'ects',
          isMatch: false,
        },
      ]);
    });

    it('handles entire string matched', () => {
      expect(splitHighlightSegments('abc', [0, 1, 2])).toEqual([
        {
          text: 'abc',
          isMatch: true,
        },
      ]);
    });
  });
});
