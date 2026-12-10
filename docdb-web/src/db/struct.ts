import * as utils from "../utils";

export const BASE = import.meta.env.BASE_URL;
export const BASE_DB = `${BASE}db/`
export const SUPPORTED_MANIFEST_VERSION = '0.1.0';

export interface DBManifestBookEntry {
    name: string,
    chunk_count: number,
}

export interface DBManifest {
    version: string,
    generated_at: string,
    books: Array<DBManifestBookEntry>
}

export type Difficulty = "bachelor" | "master";

export interface DBBookIndex {
    chunks: string[];
    course: string;
    description: string;
    language: string;
    name: string;
    symbol_table: Record<string, string>;
    tags: string[];
    authors: string[];
    difficulty: Difficulty;

}


export interface DBChunk {
    blocks: unknown[];
    index: number;
}

export function hasBook(bookID: string, mainfest: DBManifest) {
    return mainfest.books.some(book => book.name === bookID);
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


export function isDBBookIndex(data: unknown): data is DBBookIndex {
    if (typeof data !== "object" || data === null) return false;

    const candidate = data as Record<string, unknown>;

    const descriptionIsValid = typeof candidate.description === "string" || candidate.description == null
    if (!descriptionIsValid) {
        return false;
    }

    // NOTE: This should be refactored to return the errors somehow
    if (!Array.isArray(candidate.authors)) {
        console.warn(`book index must have authors list`);
        return false;
    }

    if (!candidate.authors.every(author => typeof author === "string")) {
        console.warn(`every author ${candidate.authors} must be of type string`);
        return false;
    }

    if (!utils.oneOf(candidate.difficulty, [undefined, null, "bachelor", "master"])) {
        console.warn("Candidate difficulty invalid", candidate.difficulty);
        return false;
    }


    return (
        Array.isArray(candidate.chunks) &&
        candidate.chunks.every((item) => typeof item === "string") &&
        typeof candidate.course === "string" &&
        typeof candidate.language === "string" &&
        typeof candidate.name === "string" &&
        typeof candidate.symbol_table === "object" &&
        candidate.symbol_table !== null &&
        !Array.isArray(candidate.symbol_table) &&
        Object.values(candidate.symbol_table as Record<string, unknown>).every(
            (val) => typeof val === "string"
        ) &&
        Array.isArray(candidate.tags) &&
        candidate.tags.every((item) => typeof item === "string")
    );
}

/*
export function isDBChunk(data: unknown): data is DBChunk {
    if (typeof data !== "object" || data === null) return false;

    const candidate = data as Record<string, unknown>;

    if (!Array.isArray(candidate.blocks)) {
        console.error("The chunk did not contain a blocks array");
        return false;
    }

    if (!candidate.blocks.every(node => isBlockNode(node))) {
        return false; // NOTE TEMPORARY TESTING
    }

    return (
        typeof candidate.index === "number" &&
        Number.isInteger(candidate.index)
    );
}*/
