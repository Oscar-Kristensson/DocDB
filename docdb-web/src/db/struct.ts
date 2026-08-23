export const BASE = import.meta.env.BASE_URL;
export const BASE_DB = `${BASE}db/`

export interface DBManifestBookEntry {
    name: string,
    chunk_count: number,
}

export interface DBManifest {
    version: string,
    generated_at: string,
    books: Array<DBManifestBookEntry>
}

// Validation

export function isDBManifestBookEntry(data: unknown): data is DBManifestBookEntry {
    if (typeof data !== "object" || data === null) return false;

    const candidate = data as Record<string, unknown>;
    return (
        typeof candidate.name === "string" &&
        typeof candidate.chunk_count === "number" &&
        Number.isInteger(candidate.chunk_count) &&
        candidate.chunk_count >= 0
    );
}

export function isDBManifest(data: unknown): data is DBManifest {
    if (typeof data !== "object" || data === null) return false;

    const candidate = data as Record<string, unknown>;

    if (!Array.isArray(candidate.books)) return false;

    for (const book of candidate.books) {
        if (!isDBManifestBookEntry(book)) return false;
    }

    return (
        typeof candidate.version === "string" &&
        typeof candidate.generated_at === "string"
    );
}