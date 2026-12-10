import { BASE_DB, SUPPORTED_MANIFEST_VERSION, isDBBookIndex, isDBManifest, type DBBookIndex, type DBChunk, type DBManifest } from "./struct";
import { validateChunk } from "./ast";
import * as utils from "../utils"

export class NetworkError extends Error {
    constructor(url: string, cause: unknown) {
        super(`Network error fetching ${url}`, { cause });
        this.name = "NetworkError";
    }
}

export class HttpError extends Error {
    status: number;

    constructor(url: string, status: number) {
        super(`HTTP ${status} fetching ${url}`);
        this.name = "HttpError";
        this.status = status;
    }
}

export class ValidationError extends Error {
    details?: unknown;

    constructor(what: string, details?: unknown) {
        super(`Invalid data: ${what}`);
        this.name = "ValidationError";
        this.details = details;
    }
}


export class ManifestVersionError extends Error {
  constructor(public found: string, public supported: string) {
    super(
      `This site understands DB format ${supported}, but the database is ` +
      `format ${found}. Rebuild the DB with \`docdb build\` or update the site.`
    );
  }
}

const sleep = (ms: number) => new Promise(r => setTimeout(r, ms));

/**
 *
 * @param url The fetch url
 * @param retries How many times the fetch will be retried if it fails
 * @returns - The loaded JSON or error
 */
async function fetchJson(url: string, retries = 2): Promise<unknown> {
    for (let attempt = 0; ; attempt++) {
        try {
            let res: Response;
            try {
                res = await fetch(url);
            } catch (e) {
                throw new NetworkError(url, e); // offline, DNS, etc.
            }

            if (!res.ok) throw new HttpError(url, res.status);
            return await res.json();
        } catch (e) {
            // Only retry transient failures: network errors and 5xx
            const transient =
                e instanceof NetworkError ||
                (e instanceof HttpError && e.status >= 500);

            if (!transient || attempt >= retries) throw e;
            await sleep(500 * 2 ** attempt); // 500ms, 1s, ...
        }
    }
}

export async function loadManifest(): Promise<DBManifest> {
    const json = await fetchJson(`${BASE_DB}manifest.json`);
    if (!isDBManifest(json)) throw new ValidationError("manifest");

    if (!utils.compatibleVersions(json.version, SUPPORTED_MANIFEST_VERSION)) {
        throw new ManifestVersionError(json.version, SUPPORTED_MANIFEST_VERSION);
    }
    return json;
}

export async function loadBookIndex(book: string): Promise<DBBookIndex> {
    const json = await fetchJson(`${BASE_DB}books/${book}/index.json`);
    if (!isDBBookIndex(json)) throw new ValidationError(`book index for ${book}`);
    return json;
}

export async function loadChunk(book: string, hash: string): Promise<DBChunk> {
    const json = await fetchJson(`${BASE_DB}books/${book}/chunks/${hash}`);
    const result = validateChunk(json);
    if (!result.ok) {
        console.log(result);
        throw new ValidationError(`chunk ${hash} in book ${book}`, result.errors);
    }
    return result.data!;
}

export function currentLabel(): string | null {
    // /#/getting-started -> "getting-started"
    return location.hash.replace(/^#\/?/, '') || null;
}
