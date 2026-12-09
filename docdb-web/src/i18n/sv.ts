// sv.ts
import type { Strings } from "./en";
import type { TheoremKind } from "../db/ast";
import type { Difficulty } from "../db/struct";

export const sv: Strings = {
    loading: (name: string) => `Laddar in ${name}`,
    figure: "Figur",
    table: "Tabell",
    bachelor: "kandidat",
    theoremKind: (type: TheoremKind) => {
        switch (type) {
            case "theorem":     return "Sats";
            case "lemma":       return "Lemma";
            case "corollary":   return "Följdsats";
            case "proposition": return "Proposition";
            case "claim":       return "Påstående";
        }
    },


    difficulty: (level: Difficulty) => {
        switch (level) {
            case "bachelor": return "kandidat";
            case "master": return "master";

        }
    },
    failedToLoadImage: "Inladdningen av bilden misslyckades",
    by: "av",
    theorem: "sats"
};
