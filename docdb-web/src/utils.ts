export function randint(min: number, max: number): number {
    const minCeiled = Math.ceil(min);
    const maxFloored = Math.floor(max);
    return Math.floor(Math.random() * (maxFloored - minCeiled + 1)) + minCeiled;
}


export function max<T>(a:T , b: T): T {
    if (a > b) return a;
    else return b;
}
export function min<T>(a:T , b: T): T {
    if (a < b) return a;
    else return b;
}

export function oneOf(value: any, allowedValues: any[]): boolean {
    for (let i = 0; i < allowedValues.length; i++) {
        if (value === allowedValues[i]) {
            return true;
        }
    }

    return false;
}

export function capitalizeFirstLetter(word: string): string {
  return word.charAt(0).toUpperCase() + word.slice(1);
}


export function compatibleVersions(found: string, supported: string): boolean {
  const [fMaj, fMin] = found.split('.').map(Number);
  const [sMaj, sMin] = supported.split('.').map(Number);
  if (Number.isNaN(fMaj) || Number.isNaN(fMin)) return false;
  if (fMaj !== sMaj) return false;
  return sMaj === 0 ? fMin === sMin : fMin <= sMin; // 0.x: minor is breaking
}
