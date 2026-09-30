import { type DBChunk } from "../db/struct";

export interface ChunkStore {
    getChunk(book: string, id: string): Promise<DBChunk>;
    prefetch?(book: string, id: string): void;
    invalidate?(book: string, id: string): void;
}

export function createChunkStore(
    fetcher: (book: string, id: string) => Promise<DBChunk>
): ChunkStore {
    const cache = new Map<string, DBChunk>();
    const inFlight = new Map<string, Promise<DBChunk>>();

    async function getChunk(book: string, id: string): Promise<DBChunk> {
        const cached = cache.get(id);
        if (cached) return cached;

        const pending = inFlight.get(id);
        if (pending) return pending;

        const promise = fetcher(book, id)
            .then(data => {
                cache.set(id, data);
                inFlight.delete(id);
                return data;
            })
            .catch(err => {
                inFlight.delete(id); // allow retry on next call
                throw err;
            });

        inFlight.set(id, promise);
        return promise;
    }

    function prefetch(book: string, id: string): void {
        if (!cache.has(id) && !inFlight.has(id)) {
            getChunk(book, id).catch(() => {
                // swallow — prefetch failures shouldn't surface until actually needed
            });
        }
    }

    function invalidate(id: string): void {
        cache.delete(id);
        inFlight.delete(id);
    }

    return { getChunk, prefetch, invalidate };
}