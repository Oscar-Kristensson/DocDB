import { BASE_DB, isDBBookIndex, type DBBookIndex, type DBChunk, type DBManifest } from "./struct";
import { isDBManifest } from "./struct";
import { validateChunk } from "./ast";

export type Manifest = Record<string, string>; // label -> hash


export async function loadManifest(): Promise<DBManifest> {
    const res = await fetch(`${BASE_DB}manifest.json`);
    if (!res.ok) throw new Error('manifest fetch failed');

    const json = await res.json();

    
    if (!isDBManifest(json)) throw new Error('The mainfest is not valid');

    return json;
}

export async function loadBookIndex(book: string): Promise<DBBookIndex> {
    const res = await fetch(`${BASE_DB}books/${book}/index.json`);
    if (!res.ok) throw new Error(`book index for ${book} fetch failed`);

    const json = await res.json();
    console.log(json);
    
    
    
    if (!isDBBookIndex(json)) throw new Error(`The book index for ${book} is not valid`);

    return json;
}

export async function loadChunk(book: string, hash: string): Promise<DBChunk> {
    const res = await fetch(`${BASE_DB}books/${book}/chunks/${hash}`);
    if (!res.ok) throw new Error(`chunk ${hash} not found`);

    const json = await res.json();
    
    if (!validateChunk(json)) throw new Error(`The chunk ${hash} for the book ${book} is not valid`);

    return json;
}

export function currentLabel(): string | null {
    // /#/getting-started -> "getting-started"
    return location.hash.replace(/^#\/?/, '') || null;
}