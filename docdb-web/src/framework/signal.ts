let currentEffect: ReactiveEffect | null = null;

// Define these first so Signal can reference them clearly.
type SubscriberSet = Set<ReactiveEffect>;

class ReactiveEffect {
    private fn: () => void;

    public deps: Set<SubscriberSet> = new Set<SubscriberSet>();
    public active: boolean = true;

    constructor(fn: () => void) {
        this.fn = fn;
        this.run();
    }

    run(): void {
        if (!this.active) return;
        this.cleanup();

        currentEffect = this;
        try {
        this.fn();
        } finally {
        currentEffect = null;
        }
    }

    cleanup(): void {
        for (const depSet of this.deps) {
        depSet.delete(this);
        }
        this.deps.clear();
    }
}

class Signal<T> {
    #value: T;
    // Fix #1: this IS a SubscriberSet (Set<ReactiveEffect>), not a Set<SubscriberSet>.
    #subscribers: SubscriberSet = new Set<ReactiveEffect>();

    constructor(initialValue: T) {
        this.#value = initialValue;
    }

    get value(): T {
        if (currentEffect) {
        this.#subscribers.add(currentEffect);
        currentEffect.deps.add(this.#subscribers);
        }
        return this.#value;
    }

    set value(next: T | ((prev: T) => T)) {
        this.#value = typeof next === 'function'
        ? (next as (prev: T) => T)(this.#value)
        : next;
        [...this.#subscribers].forEach(effect => effect.run());
    }
}



export function signal<T>(initialValue: T) { return new Signal<T>(initialValue); }
export function effect(fn: () => void) { return new ReactiveEffect(fn); }