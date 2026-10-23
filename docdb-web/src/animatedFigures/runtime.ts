// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

export type Cleanup = () => void;

export interface FigureMeta {
    /** CSS aspect-ratio, e.g. "4 / 3". Applied to the host to avoid layout shift. */
    aspectRatio?: string;
}

export interface FigureContext {
    host: HTMLElement;
    root: ShadowRoot;
    svg: SVGSVGElement;
    signal: AbortSignal;                                // aborted on unmount
    reducedMotion: boolean;
    frame(cb: (t: number, dt: number) => void): void;   // rAF loop, auto-cancelled
    onCleanup(fn: Cleanup): void;
}

export type FigureSetup = (ctx: FigureContext) => void | Cleanup;

/** What a figure.ts module may export: a default setup function and optional meta. */
export interface FigureModule {
    default: FigureSetup;
    meta?: FigureMeta;
}

/** Loader description for one figure. Passed to registerFigure(). */
export interface FigureDef {
    svg:       () => Promise<string>;
    css?:      () => Promise<string>       | undefined;
    script?:   () => Promise<FigureModule> | undefined;
    aspectRatio?: string;
}

// ---------------------------------------------------------------------------
// Registry: figures must be registered explicitly via registerFigure()
// ---------------------------------------------------------------------------

const registry = new Map<string, FigureDef>();

/**
 * Registers a figure
 */
export function registerFigure(name: string, def: FigureDef): void {
    if (registry.has(name)) console.warn(`Figure "${name}" registered twice; overriding`);
    registry.set(name, def);
}


export function getFigureDefinition(name: string) : FigureDef | undefined {
    return registry.get(name);
}

export function hasFigure(name: string) {
    return registry.has(name);
}
