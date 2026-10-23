import { type DBChunk } from "../db/struct";

export interface ChunkStore {
    getChunk(book: string, id: string): Promise<DBChunk>;
    prefetch?(book: string, id: string): void;
    invalidate?(book: string, id: string): void;
    invalidateBook?(book: string): void;
}

// JSON-encoding the tuple avoids ambiguity if a book or id ever
// contains the separator character (e.g. "a:b" + "c" vs "a" + "b:c").
function cacheKey(book: string, id: string): string {
    return JSON.stringify([book, id]);
}

export function createChunkStore(
    fetcher: (book: string, id: string) => Promise<DBChunk>
): ChunkStore {
    const cache = new Map<string, DBChunk>();
    const inFlight = new Map<string, Promise<DBChunk>>();

    async function getChunk(book: string, id: string): Promise<DBChunk> {
        const key = cacheKey(book, id);

        const cached = cache.get(key);
        if (cached) return cached;

        const pending = inFlight.get(key);
        if (pending) return pending;

        const promise = fetcher(book, id)
            .then(data => {
                // Only populate the cache if this request is still the current
                // one (it may have been invalidated while in flight).
                if (inFlight.get(key) === promise) {
                    cache.set(key, data);
                    inFlight.delete(key);
                }
                return data;
            })
            .catch(err => {
                if (inFlight.get(key) === promise) {
                    inFlight.delete(key); // allow retry on next call
                }
                throw err;
            });

        inFlight.set(key, promise);
        return promise;
    }

    function prefetch(book: string, id: string): void {
        const key = cacheKey(book, id);
        if (!cache.has(key) && !inFlight.has(key)) {
            getChunk(book, id).catch(() => {
                // swallow — prefetch failures shouldn't surface until actually needed
            });
        }
    }

    function invalidate(book: string, id: string): void {
        const key = cacheKey(book, id);
        cache.delete(key);
        inFlight.delete(key);
    }

    function invalidateBook(book: string): void {
        // Keys are JSON-encoded [book, id] tuples, so match on the parsed book.
        for (const key of [...cache.keys()]) {
            if (JSON.parse(key)[0] === book) cache.delete(key);
        }
        for (const key of [...inFlight.keys()]) {
            if (JSON.parse(key)[0] === book) inFlight.delete(key);
        }
    }

    return { getChunk, prefetch, invalidate, invalidateBook };
}