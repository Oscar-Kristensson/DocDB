import { describe, it, expect } from 'vitest';
import { isDBManifestBookEntry, isDBManifest } from './struct';

describe('isDBManifestBookEntry', () => {
  it('accepts a valid entry', () => {
    expect(isDBManifestBookEntry({ name: 'kemi', chunk_count: 3 })).toBe(true);
  });

  it('accepts zero chunk_count', () => {
    expect(isDBManifestBookEntry({ name: 'kemi', chunk_count: 0 })).toBe(true);
  });

  it('rejects negative chunk_count', () => {
    expect(isDBManifestBookEntry({ name: 'kemi', chunk_count: -1 })).toBe(false);
  });

  it('rejects non-integer chunk_count', () => {
    expect(isDBManifestBookEntry({ name: 'kemi', chunk_count: 1.5 })).toBe(false);
  });

  it('rejects chunk_count as a string', () => {
    expect(isDBManifestBookEntry({ name: 'kemi', chunk_count: '3' })).toBe(false);
  });

  it('rejects missing name', () => {
    expect(isDBManifestBookEntry({ chunk_count: 3 })).toBe(false);
  });

  it('rejects non-string name', () => {
    expect(isDBManifestBookEntry({ name: 42, chunk_count: 3 })).toBe(false);
  });

  it('rejects null', () => {
    expect(isDBManifestBookEntry(null)).toBe(false);
  });

  it('rejects non-object primitives', () => {
    expect(isDBManifestBookEntry('kemi')).toBe(false);
    expect(isDBManifestBookEntry(42)).toBe(false);
    expect(isDBManifestBookEntry(undefined)).toBe(false);
  });

  it('rejects arrays (typeof array is object, but shape is wrong)', () => {
    expect(isDBManifestBookEntry([])).toBe(false);
  });
});

describe('isDBManifest', () => {
  const validEntry = { name: 'kemi', chunk_count: 3 };

  it('accepts a valid manifest', () => {
    const manifest = {
      version: '1.0.0',
      generated_at: '2026-08-23T00:00:00Z',
      books: [validEntry],
    };
    expect(isDBManifest(manifest)).toBe(true);
  });

  it('accepts an empty books array', () => {
    const manifest = {
      version: '1.0.0',
      generated_at: '2026-08-23T00:00:00Z',
      books: [],
    };
    expect(isDBManifest(manifest)).toBe(true);
  });

  it('rejects when books is missing', () => {
    expect(
      isDBManifest({ version: '1.0.0', generated_at: '2026-08-23T00:00:00Z' })
    ).toBe(false);
  });

  it('rejects when books is not an array', () => {
    expect(
      isDBManifest({
        version: '1.0.0',
        generated_at: '2026-08-23T00:00:00Z',
        books: {},
      })
    ).toBe(false);
  });

  it('rejects when one book entry is invalid', () => {
    const manifest = {
      version: '1.0.0',
      generated_at: '2026-08-23T00:00:00Z',
      books: [validEntry, { name: 'bad', chunk_count: -1 }],
    };
    expect(isDBManifest(manifest)).toBe(false);
  });

  it('rejects missing version', () => {
    const manifest = {
      generated_at: '2026-08-23T00:00:00Z',
      books: [validEntry],
    };
    expect(isDBManifest(manifest)).toBe(false);
  });

  it('rejects missing generated_at', () => {
    const manifest = {
      version: '1.0.0',
      books: [validEntry],
    };
    expect(isDBManifest(manifest)).toBe(false);
  });

  it('rejects null', () => {
    expect(isDBManifest(null)).toBe(false);
  });

  it('rejects non-object primitives', () => {
    expect(isDBManifest('manifest')).toBe(false);
    expect(isDBManifest(42)).toBe(false);
  });
});