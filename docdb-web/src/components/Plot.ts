import { h } from "../framework";
import { PlaceholderFigure } from "./Placeholders";
import type { PlotBlockT, SeriesT, StyleT, AxisT, ExprNodeT } from "../db/ast";
import "../styles/plot.css";

// ─────────────────────────────────────────────────────────────────────────────
// Lazy Plotly loading (only fetched when a plot is actually on the page)
// ─────────────────────────────────────────────────────────────────────────────

let plotlyPromise: Promise<any> | null = null;

function loadPlotly(): Promise<any> {
    if (!plotlyPromise) {
        plotlyPromise = import("plotly.js-dist-min")
            .then((m: any) => m.default ?? m)
            .catch((err) => {
                plotlyPromise = null; // allow retry on next plot
                throw err;
            });
    }
    return plotlyPromise;
}

// ─────────────────────────────────────────────────────────────────────────────
// Expression tree evaluator (mirrors parser::expr::Expr::eval)
// Unbound variables / domain errors give NaN, never throw.
// ─────────────────────────────────────────────────────────────────────────────

type Vars = Record<string, number>;
type Fn = (v: Vars) => number;

const MATH_FUNCS: Record<string, (...a: number[]) => number> = {
    sin: Math.sin, cos: Math.cos, tan: Math.tan,
    asin: Math.asin, acos: Math.acos, atan: Math.atan, atan2: Math.atan2,
    sinh: Math.sinh, cosh: Math.cosh, tanh: Math.tanh,
    exp: Math.exp, ln: Math.log, log10: Math.log10, log2: Math.log2,
    sqrt: Math.sqrt, abs: Math.abs, floor: Math.floor, ceil: Math.ceil,
    min: Math.min, max: Math.max,
};

function compile(n: ExprNodeT): Fn {
    switch (n.op) {
        case "num": {
            const c = n.value;
            return () => c;
        }
        case "var": {
            const name = n.name;
            if (name === "pi") return () => Math.PI;
            if (name === "e") return () => Math.E;
            return (v) => v[name] ?? NaN;
        }
        case "unary": {
            const a = compile(n.arg);
            return n.operator === "-" ? (v) => -a(v) : a;
        }
        case "bin": {
            const l = compile(n.left);
            const r = compile(n.right);
            switch (n.operator) {
                case "+": return (v) => l(v) + r(v);
                case "-": return (v) => l(v) - r(v);
                case "*": return (v) => l(v) * r(v);
                case "/": return (v) => l(v) / r(v);
                case "^": return (v) => Math.pow(l(v), r(v));
                default: return () => NaN;
            }
        }
        case "call": {
            const f = MATH_FUNCS[n.name];
            if (!f) return () => NaN;
            const args = n.args.map(compile);
            return (v) => f(...args.map((a) => a(v)));
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────

const N_2D = 400;       // samples for 2D curves
const N_SURF = 60;      // grid resolution per axis for surfaces
const N_PSURF = 40;     // grid resolution per axis for parametric surfaces
const N_CURVE3D = 400;
const DEFAULT_COLOR = "#1f77b4";
const PT_TO_PX = 4 / 3;

const DASH = { dashed: "dash", dotted: "dot" } as const;
const FILL = { to_self: "toself", to_axis: "tozeroy", to_previous: "tonexty" } as const;
const SYMBOL = { circle: "circle", square: "square", cross: "x", triangle: "triangle-up" } as const;

const fin = (v: number): number | null => (Number.isFinite(v) ? v : null);

function linspace(lo: number, hi: number, n: number): number[] {
    if (n <= 1) return [lo];
    return Array.from({ length: n }, (_, i) => lo + ((hi - lo) * i) / (n - 1));
}

const solidScale = (c: string) => [[0, c], [1, c]];

function lineStyle(s: StyleT) {
    return {
        color: s.color,
        width: (s.width ?? 1.5) * PT_TO_PX,
        dash: s.dash ? DASH[s.dash] : "solid",
    };
}

function traceCommon(s: StyleT) {
    return {
        name: s.legend ?? "",
        showlegend: !!s.legend,
        opacity: s.opacity,
        fill: s.fill ? FILL[s.fill] : undefined,
    };
}

function arrowAnnotation(x0: number, y0: number, x1: number, y1: number, s: StyleT) {
    return {
        x: x1, y: y1, ax: x0, ay: y0,
        xref: "x", yref: "y", axref: "x", ayref: "y",
        showarrow: true, text: "",
        arrowhead: 2, arrowsize: 1,
        arrowwidth: (s.width ?? 1.5) * PT_TO_PX,
        arrowcolor: s.color ?? DEFAULT_COLOR,
    };
}

/** Invisible markers so autorange accounts for arrows (annotations are ignored by autorange). */
function rangeProbe(xs: number[], ys: number[]) {
    return {
        type: "scatter", mode: "markers", x: xs, y: ys,
        marker: { opacity: 0 }, hoverinfo: "skip", showlegend: false,
    };
}

// ─────────────────────────────────────────────────────────────────────────────
// Series -> Plotly traces
// ─────────────────────────────────────────────────────────────────────────────

interface Built {
    data: any[];
    annotations: any[];
}

function buildTraces(block: PlotBlockT, vars: Vars): Built {
    const data: any[] = [];
    const annotations: any[] = [];
    const xLo = block.x.min ?? -10;
    const xHi = block.x.max ?? 10;

    for (const s of block.series) {
        const env: Vars = { ...vars };

        switch (s.kind) {
            case "function": {
                const f = compile(s.expr);
                const [lo, hi] = s.domain ?? [xLo, xHi];
                const xs = linspace(lo, hi, N_2D);
                const ys = xs.map((x) => { env.x = x; return fin(f(env)); });
                data.push({
                    type: "scatter", mode: "lines", x: xs, y: ys, connectgaps: false,
                    ...traceCommon(s.style), line: lineStyle(s.style),
                });
                break;
            }

            case "parametric": {
                const fx = compile(s.x), fy = compile(s.y);
                const ts = linspace(s.t[0], s.t[1], N_2D);
                const xs: (number | null)[] = [];
                const ys: (number | null)[] = [];
                for (const t of ts) {
                    env.t = t;
                    xs.push(fin(fx(env)));
                    ys.push(fin(fy(env)));
                }
                data.push({
                    type: "scatter", mode: "lines", x: xs, y: ys, connectgaps: false,
                    ...traceCommon(s.style), line: lineStyle(s.style),
                });
                break;
            }

            case "points": {
                data.push({
                    type: "scatter", mode: "markers",
                    x: s.points.map((p) => p[0]),
                    y: s.points.map((p) => p[1]),
                    ...traceCommon({ ...s.style, fill: undefined }),
                    marker: {
                        symbol: SYMBOL[s.style.marker ?? "circle"],
                        color: s.style.color,
                        size: 8,
                    },
                });
                break;
            }

            case "surface": {
                const f = compile(s.expr);
                const xs = linspace(s.x[0], s.x[1], N_SURF);
                const ys = linspace(s.y[0], s.y[1], N_SURF);
                const z = ys.map((y) => xs.map((x) => { env.x = x; env.y = y; return fin(f(env)); }));
                data.push({
                    type: "surface", x: xs, y: ys, z,
                    showscale: false, opacity: s.style.opacity,
                    ...(s.style.color ? { colorscale: solidScale(s.style.color) } : {}),
                    name: s.style.legend ?? "", showlegend: !!s.style.legend,
                });
                break;
            }

            case "param_surface": {
                const fx = compile(s.x), fy = compile(s.y), fz = compile(s.z);
                const us = linspace(s.u[0], s.u[1], N_PSURF);
                const vs = linspace(s.v[0], s.v[1], N_PSURF);
                const X: (number | null)[][] = [], Y: (number | null)[][] = [], Z: (number | null)[][] = [];
                for (const v of vs) {
                    const rx: (number | null)[] = [], ry: (number | null)[] = [], rz: (number | null)[] = [];
                    for (const u of us) {
                        env.u = u; env.v = v;
                        rx.push(fin(fx(env))); ry.push(fin(fy(env))); rz.push(fin(fz(env)));
                    }
                    X.push(rx); Y.push(ry); Z.push(rz);
                }
                data.push({
                    type: "surface", x: X, y: Y, z: Z,
                    showscale: false, opacity: s.style.opacity,
                    ...(s.style.color ? { colorscale: solidScale(s.style.color) } : {}),
                    name: s.style.legend ?? "", showlegend: !!s.style.legend,
                });
                break;
            }

            case "curve3d": {
                const fx = compile(s.x), fy = compile(s.y), fz = compile(s.z);
                const ts = linspace(s.t[0], s.t[1], N_CURVE3D);
                const xs: (number | null)[] = [], ys: (number | null)[] = [], zs: (number | null)[] = [];
                for (const t of ts) {
                    env.t = t;
                    xs.push(fin(fx(env))); ys.push(fin(fy(env))); zs.push(fin(fz(env)));
                }
                data.push({
                    type: "scatter3d", mode: "lines", x: xs, y: ys, z: zs,
                    opacity: s.style.opacity,
                    name: s.style.legend ?? "", showlegend: !!s.style.legend,
                    line: { color: s.style.color, width: (s.style.width ?? 1.5) * PT_TO_PX * 2 },
                });
                break;
            }

            case "vector": {
                const [x0, y0, dx, dy] = [s.x, s.y, s.dx, s.dy].map((e) => compile(e)(env));
                if (![x0, y0, dx, dy].every(Number.isFinite)) break;
                annotations.push(arrowAnnotation(x0, y0, x0 + dx, y0 + dy, s.style));
                data.push(rangeProbe([x0, x0 + dx], [y0, y0 + dy]));
                break;
            }

            case "vector_field": {
                const fdx = compile(s.dx), fdy = compile(s.dy);
                const xs = linspace(s.x[0], s.x[1], s.nx);
                const ys = linspace(s.y[0], s.y[1], s.ny);
                const pts: [number, number, number, number][] = [];
                let maxLen = 0;
                for (const y of ys) {
                    for (const x of xs) {
                        env.x = x; env.y = y;
                        const dx = fdx(env), dy = fdy(env);
                        if (!Number.isFinite(dx) || !Number.isFinite(dy)) continue;
                        pts.push([x, y, dx, dy]);
                        maxLen = Math.max(maxLen, Math.hypot(dx, dy));
                    }
                }
                const cellX = s.nx > 1 ? Math.abs(s.x[1] - s.x[0]) / (s.nx - 1) : Math.abs(s.x[1] - s.x[0]);
                const cellY = s.ny > 1 ? Math.abs(s.y[1] - s.y[0]) / (s.ny - 1) : Math.abs(s.y[1] - s.y[0]);
                const cell = Math.min(cellX, cellY) || 1;
                // scale == null -> auto-fit the longest arrow to ~90% of a grid cell
                const k = s.scale ?? (maxLen > 0 ? (0.9 * cell) / maxLen : 1);
                const px: number[] = [], py: number[] = [];
                for (const [x, y, dx, dy] of pts) {
                    annotations.push(arrowAnnotation(x, y, x + k * dx, y + k * dy, s.style));
                    px.push(x, x + k * dx);
                    py.push(y, y + k * dy);
                }
                data.push(rangeProbe(px, py));
                break;
            }

            case "vector3d": {
                const [x0, y0, z0, dx, dy, dz] = [s.x, s.y, s.z, s.dx, s.dy, s.dz].map((e) => compile(e)(env));
                if (![x0, y0, z0, dx, dy, dz].every(Number.isFinite)) break;
                const len = Math.hypot(dx, dy, dz);
                if (len === 0) break;
                const color = s.style.color ?? DEFAULT_COLOR;
                const [hx, hy, hz] = [x0 + dx, y0 + dy, z0 + dz];
                // shaft
                data.push({
                    type: "scatter3d", mode: "lines",
                    x: [x0, hx], y: [y0, hy], z: [z0, hz],
                    line: { color, width: (s.style.width ?? 1.5) * PT_TO_PX * 2 },
                    showlegend: false, hoverinfo: "skip",
                });
                // arrow head: unit direction, so sizeref (absolute) == head size in data units
                data.push({
                    type: "cone", x: [hx], y: [hy], z: [hz],
                    u: [dx / len], v: [dy / len], w: [dz / len],
                    anchor: "tip", sizemode: "absolute", sizeref: len * 0.25,
                    colorscale: solidScale(color), showscale: false, hoverinfo: "skip",
                    name: s.style.legend ?? "", showlegend: false,
                });
                break;
            }

            case "vector_field3d": {
                const fdx = compile(s.dx), fdy = compile(s.dy), fdz = compile(s.dz);
                const xs = linspace(s.x[0], s.x[1], s.nx);
                const ys = linspace(s.y[0], s.y[1], s.ny);
                const zs = linspace(s.z[0], s.z[1], s.nz);
                const X: number[] = [], Y: number[] = [], Z: number[] = [];
                const U: number[] = [], V: number[] = [], W: number[] = [];
                for (const z of zs) for (const y of ys) for (const x of xs) {
                    env.x = x; env.y = y; env.z = z;
                    const u = fdx(env), v = fdy(env), w = fdz(env);
                    if (![u, v, w].every(Number.isFinite)) continue;
                    X.push(x); Y.push(y); Z.push(z);
                    U.push(u); V.push(v); W.push(w);
                }
                data.push({
                    type: "cone", x: X, y: Y, z: Z, u: U, v: V, w: W,
                    anchor: "tail",
                    // heuristic: null scale -> Plotly's relative sizing; otherwise absolute
                    sizemode: s.scale == null ? "scaled" : "absolute",
                    sizeref: s.scale ?? 1,
                    showscale: false,
                    ...(s.style.color ? { colorscale: solidScale(s.style.color) } : {}),
                    opacity: s.style.opacity,
                    name: s.style.legend ?? "", showlegend: !!s.style.legend,
                });
                break;
            }

            default: {
                const _exhaustive: never = s;
                console.warn("Unsupported plot series", _exhaustive);
            }
        }
    }

    return { data, annotations };
}

// ─────────────────────────────────────────────────────────────────────────────
// Layout
// ─────────────────────────────────────────────────────────────────────────────

function buildLayout(block: PlotBlockT, annotations: any[], el: HTMLElement): any {
    const color = getComputedStyle(el).color || "#222";
    const grid = "rgba(128,128,128,0.25)";

    const axis = (a: AxisT | null) => {
        let range: [number, number] | undefined;
        if (a && a.min != null && a.max != null) {
            if (!a.log) range = [a.min, a.max];
            else if (a.min > 0 && a.max > 0) range = [Math.log10(a.min), Math.log10(a.max)]; // Plotly wants log10 units
        }
        return {
            title: a?.label ? { text: a.label } : undefined,
            type: a?.log ? "log" : "linear",
            range,
            color,
            gridcolor: grid,
            zerolinecolor: "rgba(128,128,128,0.5)",
        };
    };

    const layout: any = {
        autosize: true,
        uirevision: "keep", // keep zoom/camera when sliders redraw
        paper_bgcolor: "rgba(0,0,0,0)",
        plot_bgcolor: "rgba(0,0,0,0)",
        font: { color },
        showlegend: block.series.some((s: SeriesT) => !!s.style.legend),
    };

    if (block.dim === 3) {
        layout.margin = { l: 0, r: 0, t: 0, b: 0 };
        layout.scene = { xaxis: axis(block.x), yaxis: axis(block.y), zaxis: axis(block.z) };
    } else {
        layout.margin = { l: 55, r: 20, t: 20, b: 50 };
        layout.xaxis = axis(block.x);
        layout.yaxis = axis(block.y);
        layout.annotations = annotations;
    }
    return layout;
}

// ─────────────────────────────────────────────────────────────────────────────
// Parameter sliders
// ─────────────────────────────────────────────────────────────────────────────

const fmt = (v: number) => String(Number(v.toFixed(3)));

function ParamSlider(
    p: PlotBlockT["params"][number],
    onChange: (name: string, value: number) => void
): HTMLElement {
    const out = h("span", { class: "plot-param-value" }, [fmt(p.default)]);
    const input = h("input", {
        type: "range",
        min: p.min,
        max: p.max,
        step: (p.max - p.min) / 200 || 0.01,
        value: p.default,
    }) as HTMLInputElement;

    input.addEventListener("input", () => {
        const v = Number(input.value);
        out.textContent = fmt(v);
        onChange(p.name, v);
    });

    return h("label", { class: "plot-param" }, [
        h("span", { class: "plot-param-name" }, [p.name]),
        input,
        out,
    ]);
}

// ─────────────────────────────────────────────────────────────────────────────
// Component
// ─────────────────────────────────────────────────────────────────────────────

export function Plot(block: PlotBlockT): HTMLElement {
    const height = block.height ?? (block.dim === 3 ? 480 : 380);

    const attrs: Record<string, string> = { class: "plot-figure" };
    if (block.id) attrs.id = block.id;

    const caption = block.caption ? h("figcaption", {}, [block.caption]) : null;
    const figure = h("figure", attrs, [PlaceholderFigure(height, !!block.caption)]);

    const plotDiv = h("div", { class: "plot-canvas" });
    plotDiv.style.width = "100%";
    plotDiv.style.height = `${height}px`;

    const vars: Vars = {};
    for (const p of block.params) vars[p.name] = p.default;

    loadPlotly()
        .then((Plotly) => {
            const controls = block.params.length
                ? h("div", { class: "plot-controls" }, block.params.map((p) =>
                    ParamSlider(p, (name, value) => {
                        vars[name] = value;
                        schedule();
                    })))
                : null;

            figure.replaceChildren(
                plotDiv,
                ...(controls ? [controls] : []),
                ...(caption ? [caption] : [])
            );

            const config = { responsive: true, displaylogo: false };
            const draw = () => {
                const { data, annotations } = buildTraces(block, vars);
                const layout = buildLayout(block, annotations, plotDiv);
                return Plotly.react(plotDiv, data, layout, config);
            };

            let pending = false;
            function schedule() {
                if (pending) return;
                pending = true;
                requestAnimationFrame(() => {
                    pending = false;
                    draw();
                });
            }

            draw();

            if (typeof ResizeObserver !== "undefined") {
                new ResizeObserver(() => Plotly.Plots.resize(plotDiv)).observe(plotDiv);
            }
        })
        .catch((err) => {
            console.error("Failed to render plot", err);
            // TODO: replace with an i18n key (e.g. "failedToRenderPlot")
            figure.classList.add("error");
            figure.replaceChildren(h("div", { class: "plot-error" }, ["Failed to render plot"]));
        });

    return figure;
}
