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