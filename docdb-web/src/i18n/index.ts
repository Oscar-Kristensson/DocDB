import { en, type Strings } from "./en";
import { sv } from "./sv";

const dictionaries: Record<string, Strings> = { en, sv };
export type Locale = keyof typeof dictionaries;

const DEFAULT_LANG: Locale = "en";
let langPreference: Locale | null = null;


function readLangPreferenceFromBrowser(): Locale | null {
    for (const lang of navigator.languages) {
        // Extract the primary language code (e.g., "sv-SE" becomes "sv")
        const primaryLang = lang.split('-')[0];

        // Check if your dictionaries support this language
        if (primaryLang in dictionaries) {
            return primaryLang as Locale;
        }
    }

    return null; // Return null if no matching language is found
}



function readLangPreferenceFromStorage(): Locale | null {
    const value = localStorage.getItem("langPreference");
    if (typeof value !== "string") return null;

    if (!(value in dictionaries)) return null;

    return value as Locale;
}

export function setLangPreference(lang: Locale) {
    localStorage.setItem("langPreference", lang);
    langPreference = lang;
}

export function getLangPreference(): Locale {
    if (langPreference !== null) return langPreference;

    let pref = readLangPreferenceFromStorage();
    if (pref !== null) {
        langPreference = pref;
        return pref;
    }

    pref = readLangPreferenceFromBrowser();
    if (pref !== null) {
        langPreference = pref;
        return pref;
    }

    return DEFAULT_LANG;

}

export function t<K extends keyof Strings>(key: K, lang?: Locale): Strings[K] {
    const currentLang = lang ?? getLangPreference();
    return (dictionaries[currentLang]?.[key] ?? dictionaries[DEFAULT_LANG]?.[key] ?? en[key]) as Strings[K];
}
