// en.ts
import type { TheoremKind } from "../db/ast";
import type { Difficulty } from "../db/struct";

export interface Strings {
    loading: (name: string) => string;
    figure: string;
    table: string;
    bachelor: string;
    theoremKind: (type: TheoremKind) => string;
    difficulty: (level: Difficulty) => string;
    failedToLoadImage: string;
    by: string;
    theorem: string;

}

export const en: Strings = {
    loading: (name: string) => `Loading ${name}`,
    figure: "Figure",
    table: "Table",
    bachelor: "bachelor",
    theoremKind: (type: TheoremKind) => type,
    difficulty: (level: Difficulty) => level,
    failedToLoadImage: "Failed to load image",
    by: "by",
    theorem: "theorem"
};
