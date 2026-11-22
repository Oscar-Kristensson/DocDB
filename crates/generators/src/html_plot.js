// Plot renderer for HtmlGen output. Upgrades every [data-plot] element:
// parses the spec (see plot_json.rs for the schema), samples it with a small
// tree-walking evaluator (no eval / new Function), draws it with Plotly and
// adds a slider per #param. Plotly is fetched lazily, only once a plot
// scrolls into view. If anything fails, the .plot-fallback content stays.
// The evaluator must stay in sync with Expr::eval in expr.rs.
//
//
// This output target is not thoroughly checked or validated and might be
// refactored completely (for example replacing plotly entirely).
//
// [data-plot] Element ──► IntersectionObserver ──► Lazy-Load Plotly ──► Mount & Parse JSON
//                                                                       │
//                ┌───────────────────────<──────────────────────────────┘
//                ▼
//       [AST Evaluator] ──► Sample with linspace() & breakJumps() ──► Build Traces & Layout
//                                                                       │
//                ┌───────────────────────<──────────────────────────────┘
//                ▼
//       [Interactive Sliders] ◄── Bind Param Inputs ──► Render with Plotly.react()
//
//
(function () {
    "use strict";

    // Partial bundles: cartesian for 2D, gl3d (scatter3d + surface) for 3D.
    var PLOTLY_2D_URL = "https://cdn.plot.ly/plotly-cartesian-2.35.2.min.js";
    var PLOTLY_3D_URL = "https://cdn.plot.ly/plotly-gl3d-2.35.2.min.js";
    var GRID = 50; // surface resolution (GRID x GRID) at rest
    var GRID_DRAG = 25; // while a slider is being dragged
    var CURVE3D_SAMPLES = 400;
    // Browsers allow only ~8-16 live WebGL contexts per page. A 3D plot that
    // is further than this from the viewport is purged (context released) and
    // redrawn when it comes back.
    var PURGE_MARGIN = "600px";
    var DEFAULT_HEIGHT = 360;
    var SAMPLES = 400;
    var JUMP_FRACTION = 0.5; // break a line when it jumps by > this * y-span
    var CONFIG = {
        responsive: true,
        displaylogo: false,
        scrollZoom: true,
        toImageButtonOptions: {
            format: "svg", // one of png, svg, jpeg, webp, full-json
            filename: "custom_image",
            height: 500,
            width: 700,
            scale: 1, // Multiply title/legend/axis/canvas sizes by this factor
        },
    };

    var FUNCS = {
        sin: Math.sin,
        cos: Math.cos,
        tan: Math.tan,
        asin: Math.asin,
        acos: Math.acos,
        atan: Math.atan,
        atan2: Math.atan2,
        sinh: Math.sinh,
        cosh: Math.cosh,
        tanh: Math.tanh,
        exp: Math.exp,
        ln: Math.log,
        log10: Math.log10,
        log2: Math.log2,
        sqrt: Math.sqrt,
        abs: Math.abs,
        floor: Math.floor,
        ceil: Math.ceil,
        min: Math.min,
        max: Math.max,
    };
    var DASH = { solid: "solid", dashed: "dash", dotted: "dot" };
    var MARKER = {
        circle: "circle",
        square: "square",
        cross: "cross",
        triangle: "triangle-up",
    };
    var FILL = {
        to_self: "toself",
        to_axis: "tozeroy",
        to_previous: "tonexty",
    };
    var THREE_D = {
        surface: true,
        param_surface: true,
        curve3d: true,
        vector3d: true,
        vector_field3d: true,
    };
    var VECTOR_2D = { vector: true, vector_field: true };
    // ── Expression evaluator ────────────────────────────────────────────────
    function evalExpr(n, env) {
        switch (n.op) {
            case "num":
                return n.value;
            case "var":
                if (n.name === "pi") return Math.PI;
                if (n.name === "e") return Math.E;
                return n.name in env ? env[n.name] : NaN;
            case "unary": {
                var a = evalExpr(n.arg, env);
                return n.operator === "-" ? -a : a;
            }
            case "bin": {
                var l = evalExpr(n.left, env),
                    r = evalExpr(n.right, env);
                switch (n.operator) {
                    case "+":
                        return l + r;
                    case "-":
                        return l - r;
                    case "*":
                        return l * r;
                    case "/":
                        return l / r;
                    case "^":
                        return Math.pow(l, r);
                    default:
                        return NaN;
                }
            }
            case "call": {
                if (!Object.prototype.hasOwnProperty.call(FUNCS, n.name))
                    return NaN;
                var args = n.args.map(function (x) {
                    return evalExpr(x, env);
                });
                return FUNCS[n.name].apply(null, args);
            }
            default:
                return NaN;
        }
    }

    // ── Sampling ────────────────────────────────────────────────────────────
    function linspace(lo, hi, n) {
        var out = [];
        for (var i = 0; i < n; i++) out.push(lo + ((hi - lo) * i) / (n - 1));
        return out;
    }

    function finite(v) {
        return typeof v === "number" && isFinite(v) ? v : null;
    }

    function finiteSpan(ys) {
        var lo = Infinity,
            hi = -Infinity;
        ys.forEach(function (y) {
            if (y !== null) {
                if (y < lo) lo = y;
                if (y > hi) hi = y;
            }
        });
        return hi > lo ? hi - lo : 0;
    }

    // Insert gaps (null) where a line jumps across a pole such as tan(x), 1/x.
    function breakJumps(xs, ys, span) {
        if (!(span > 0)) return { x: xs, y: ys };
        var ox = [],
            oy = [];
        for (var i = 0; i < xs.length; i++) {
            if (
                i > 0 &&
                ys[i] !== null &&
                ys[i - 1] !== null &&
                Math.abs(ys[i] - ys[i - 1]) > JUMP_FRACTION * span
            ) {
                ox.push(xs[i]);
                oy.push(null);
            }
            ox.push(xs[i]);
            oy.push(ys[i]);
        }
        return { x: ox, y: oy };
    }

    function withVar(env, name, value) {
        var local = Object.create(null);
        for (var k in env) local[k] = env[k];
        local[name] = value;
        return local;
    }

    function hexToRgba(hex, alpha) {
        var m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex);
        if (!m) return hex;
        return (
            "rgba(" +
            parseInt(m[1], 16) +
            "," +
            parseInt(m[2], 16) +
            "," +
            parseInt(m[3], 16) +
            "," +
            alpha +
            ")"
        );
    }

    function applyStyle(trace, st) {
        st = st || {};
        trace.type = "scatter";
        trace.connectgaps = false;
        if (trace.mode === "markers") {
            trace.marker = { symbol: MARKER[st.marker] || "circle", size: 8 };
            if (st.color) trace.marker.color = st.color;
        } else {
            trace.line = { dash: DASH[st.dash || "solid"] };
            if (st.color) trace.line.color = st.color;
            if (st.width) trace.line.width = st.width;
        }
        if (st.opacity != null) trace.opacity = st.opacity;
        if (st.fill && FILL[st.fill]) {
            trace.fill = FILL[st.fill];
            if (st.color) trace.fillcolor = hexToRgba(st.color, 0.2);
        }
        if (st.legend) {
            trace.name = st.legend;
            trace.showlegend = true;
        } else {
            trace.showlegend = false;
        }
        return trace;
    }

    function buildTraces(spec, env) {
        var traces = [];
        spec.series.forEach(function (s) {
            var t = null;
            if (s.kind === "function") {
                var lo = s.domain ? s.domain[0] : spec.x.min;
                var hi = s.domain ? s.domain[1] : spec.x.max;
                if (lo == null || hi == null) return;
                var xs = linspace(lo, hi, SAMPLES);
                var ys = xs.map(function (x) {
                    return finite(evalExpr(s.expr, withVar(env, "x", x)));
                });
                var span =
                    spec.y.min != null && spec.y.max != null
                        ? spec.y.max - spec.y.min
                        : finiteSpan(ys);
                var d = breakJumps(xs, ys, span);
                t = { x: d.x, y: d.y, mode: "lines" };
            } else if (s.kind === "parametric") {
                var ts = linspace(s.t[0], s.t[1], SAMPLES);
                var px = [],
                    py = [];
                ts.forEach(function (tv) {
                    var e = withVar(env, "t", tv);
                    var xv = finite(evalExpr(s.x, e)),
                        yv = finite(evalExpr(s.y, e));
                    if (xv === null || yv === null) {
                        px.push(null);
                        py.push(null);
                    } else {
                        px.push(xv);
                        py.push(yv);
                    }
                });
                t = { x: px, y: py, mode: "lines" };
            } else if (s.kind === "points") {
                t = {
                    x: s.points.map(function (p) {
                        return p[0];
                    }),
                    y: s.points.map(function (p) {
                        return p[1];
                    }),
                    mode: s.style && s.style.marker ? "markers" : "lines",
                };
            } else if (VECTOR_2D[s.kind]) {
                traces.push(vectorRangeTrace(vectorSegments(s, env)));
                return;
            } else {
                return;
            }
            traces.push(applyStyle(t, s.style));
        });
        return traces;
    }

    // ── 3D sampling ─────────────────────────────────────────────────────────
    // One env object is reused and mutated inside the loops (withVar would
    // copy the env for every grid point).
    function localEnv(env, names) {
        var e = withVar(env, names[0], 0);
        for (var i = 1; i < names.length; i++) e[names[i]] = 0;
        return e;
    }

    function applyStyle3D(trace, st) {
        st = st || {};
        if (trace.type === "surface") {
            trace.colorscale = st.color
                ? [
                      [0, st.color],
                      [1, st.color],
                  ]
                : "Viridis";
            trace.showscale = false;
        } else {
            trace.line = {
                dash: DASH[st.dash || "solid"],
                width: st.width || 4,
            };
            if (st.color) trace.line.color = st.color;
        }
        if (st.opacity != null) trace.opacity = st.opacity;
        if (st.legend) {
            trace.name = st.legend;
            trace.showlegend = true;
        } else {
            trace.showlegend = false;
        }
        return trace;
    }

    function buildTraces3D(spec, env, n) {
        var traces = [];
        spec.series.forEach(function (s) {
            var t = null,
                i,
                j;
            if (s.kind === "surface") {
                var xs = linspace(s.x[0], s.x[1], n),
                    ys = linspace(s.y[0], s.y[1], n);
                var e = localEnv(env, ["x", "y"]);
                var z = ys.map(function (y) {
                    e.y = y;
                    return xs.map(function (x) {
                        e.x = x;
                        return finite(evalExpr(s.expr, e));
                    });
                });
                t = { type: "surface", x: xs, y: ys, z: z };
            } else if (s.kind === "param_surface") {
                var us = linspace(s.u[0], s.u[1], n),
                    vs = linspace(s.v[0], s.v[1], n);
                var pe = localEnv(env, ["u", "v"]);
                var X = [],
                    Y = [],
                    Z = [];
                for (j = 0; j < n; j++) {
                    var rx = [],
                        ry = [],
                        rz = [];
                    pe.v = vs[j];
                    for (i = 0; i < n; i++) {
                        pe.u = us[i];
                        rx.push(finite(evalExpr(s.x, pe)));
                        ry.push(finite(evalExpr(s.y, pe)));
                        rz.push(finite(evalExpr(s.z, pe)));
                    }
                    X.push(rx);
                    Y.push(ry);
                    Z.push(rz);
                }
                t = { type: "surface", x: X, y: Y, z: Z };
            } else if (s.kind === "curve3d") {
                var ts = linspace(s.t[0], s.t[1], CURVE3D_SAMPLES);
                var ce = localEnv(env, ["t"]);
                var cx = [],
                    cy = [],
                    cz = [];
                ts.forEach(function (tv) {
                    ce.t = tv;
                    cx.push(finite(evalExpr(s.x, ce)));
                    cy.push(finite(evalExpr(s.y, ce)));
                    cz.push(finite(evalExpr(s.z, ce)));
                });
                t = { type: "scatter3d", mode: "lines", x: cx, y: cy, z: cz };
            } else if (s.kind === "vector3d" || s.kind === "vector_field3d") {
                pushVectors3D(traces, vectorSegments(s, env), s.style);
                return;
            } else {
                return; // 2D series in a 3D plot: ignored (lowering rejects it)
            }
            traces.push(applyStyle3D(t, s.style));
        });
        return traces;
    }

    // ── Vectors ─────────────────────────────────────────────────────────────
    // Every vector kind is reduced to segments {x0,y0,z0,x1,y1,z1}; 2D ones
    // are then drawn as annotations, 3D ones as a line + a cone trace.
    function singleSegment(s, env, three) {
        var x0 = evalExpr(s.x, env),
            y0 = evalExpr(s.y, env),
            z0 = three ? evalExpr(s.z, env) : 0,
            dx = evalExpr(s.dx, env),
            dy = evalExpr(s.dy, env),
            dz = three ? evalExpr(s.dz, env) : 0;
        if (![x0, y0, z0, dx, dy, dz].every(isFinite)) return [];
        if (dx === 0 && dy === 0 && dz === 0) return [];
        return [
            { x0: x0, y0: y0, z0: z0, x1: x0 + dx, y1: y0 + dy, z1: z0 + dz },
        ];
    }

    function fieldSegments(s, env, three) {
        var xs = linspace(s.x[0], s.x[1], s.nx),
            ys = linspace(s.y[0], s.y[1], s.ny),
            zs = three ? linspace(s.z[0], s.z[1], s.nz) : [0];
        var e = localEnv(env, three ? ["x", "y", "z"] : ["x", "y"]);
        var raw = [],
            maxMag = 0,
            i,
            j,
            k;
        for (k = 0; k < zs.length; k++) {
            for (j = 0; j < ys.length; j++) {
                for (i = 0; i < xs.length; i++) {
                    e.x = xs[i];
                    e.y = ys[j];
                    if (three) e.z = zs[k];
                    var u = finite(evalExpr(s.dx, e)),
                        v = finite(evalExpr(s.dy, e)),
                        w = three ? finite(evalExpr(s.dz, e)) : 0;
                    if (u === null || v === null || w === null) continue;
                    var m = Math.sqrt(u * u + v * v + w * w);
                    if (m > maxMag) maxMag = m;
                    if (m === 0) continue;
                    raw.push({ p: [xs[i], ys[j], zs[k]], d: [u, v, w] });
                }
            }
        }
        var cell = Math.min(
            (s.x[1] - s.x[0]) / (s.nx - 1),
            (s.y[1] - s.y[0]) / (s.ny - 1),
        );
        if (three) cell = Math.min(cell, (s.z[1] - s.z[0]) / (s.nz - 1));
        var scale =
            s.scale != null ? s.scale : maxMag > 0 ? (0.9 * cell) / maxMag : 0;
        return raw.map(function (r) {
            return {
                x0: r.p[0],
                y0: r.p[1],
                z0: r.p[2],
                x1: r.p[0] + r.d[0] * scale,
                y1: r.p[1] + r.d[1] * scale,
                z1: r.p[2] + r.d[2] * scale,
            };
        });
    }

    function vectorSegments(s, env) {
        switch (s.kind) {
            case "vector":
                return singleSegment(s, env, false);
            case "vector3d":
                return singleSegment(s, env, true);
            case "vector_field":
                return fieldSegments(s, env, false);
            case "vector_field3d":
                return fieldSegments(s, env, true);
            default:
                return [];
        }
    }

    function hasVectors2D(spec) {
        return spec.series.some(function (s) {
            return VECTOR_2D[s.kind];
        });
    }

    // Annotations don't take part in autorange, so an invisible marker trace
    // carries the arrow end points.
    function vectorRangeTrace(segs) {
        var x = [],
            y = [];
        segs.forEach(function (g) {
            x.push(g.x0, g.x1);
            y.push(g.y0, g.y1);
        });
        return {
            type: "scatter",
            mode: "markers",
            x: x,
            y: y,
            marker: { size: 1, opacity: 0 },
            hoverinfo: "skip",
            showlegend: false,
        };
    }

    function buildAnnotations(spec, env, color) {
        var out = [];
        spec.series.forEach(function (s) {
            if (!VECTOR_2D[s.kind]) return;
            var st = s.style || {};
            vectorSegments(s, env).forEach(function (g) {
                var a = {
                    x: g.x1,
                    y: g.y1,
                    ax: g.x0,
                    ay: g.y0,
                    xref: "x",
                    yref: "y",
                    axref: "x",
                    ayref: "y",
                    showarrow: true,
                    text: "",
                    arrowhead: 2,
                    arrowsize: 1,
                    arrowwidth: st.width || 2,
                    arrowcolor: st.color || color,
                };
                if (st.opacity != null) a.opacity = st.opacity;
                out.push(a);
            });
        });
        return out;
    }

    // 3D: one line trace for all shafts + one cone trace for all heads.
    // Cones get unit directions so every head has the same absolute size.
    function pushVectors3D(traces, segs, st) {
        if (!segs.length) return;
        st = st || {};
        var color = st.color || "#1f77b4";
        var sx = [],
            sy = [],
            sz = [];
        var tx = [],
            ty = [],
            tz = [];
        var ux = [],
            uy = [],
            uz = [];
        var total = 0;
        segs.forEach(function (g) {
            var dx = g.x1 - g.x0,
                dy = g.y1 - g.y0,
                dz = g.z1 - g.z0;
            var len = Math.sqrt(dx * dx + dy * dy + dz * dz);
            sx.push(g.x0, g.x1, null);
            sy.push(g.y0, g.y1, null);
            sz.push(g.z0, g.z1, null);
            tx.push(g.x1);
            ty.push(g.y1);
            tz.push(g.z1);
            ux.push(dx / len);
            uy.push(dy / len);
            uz.push(dz / len);
            total += len;
        });
        var shaft = applyStyle3D(
            { type: "scatter3d", mode: "lines", x: sx, y: sy, z: sz },
            {
                color: color,
                width: st.width || (segs.length > 1 ? 2 : 4),
                dash: st.dash,
                opacity: st.opacity,
                legend: st.legend,
            },
        );
        var cone = {
            type: "cone",
            x: tx,
            y: ty,
            z: tz,
            u: ux,
            v: uy,
            w: uz,
            anchor: "tip",
            sizemode: "absolute",
            sizeref: (0.2 * total) / segs.length,
            colorscale: [
                [0, color],
                [1, color],
            ],
            showscale: false,
            showlegend: false,
            hoverinfo: "skip",
        };
        if (st.opacity != null) cone.opacity = st.opacity;
        traces.push(shaft, cone);
    }

    // ── Layout ──────────────────────────────────────────────────────────────
    // Only applies a fixed range when both ends are given (Plotly can't take a
    // half-open range reliably); otherwise the axis autoranges.
    function axisLayout(a) {
        var out = {
            gridcolor: "rgba(128,128,128,0.25)",
            zerolinecolor: "rgba(128,128,128,0.5)",
            linecolor: "rgba(128,128,128,0.5)",
            automargin: true,
        };
        if (a.label) out.title = { text: a.label };
        if (a.log) {
            out.type = "log";
            if (a.min != null && a.max != null)
                out.range = [Math.log10(a.min), Math.log10(a.max)];
        } else if (a.min != null && a.max != null) {
            out.range = [a.min, a.max];
        }
        return out;
    }

    function buildLayout(spec, color, height, traces, annotations) {
        var named = traces.some(function (t) {
            return t.showlegend;
        });
        var layout = {
            height: height,
            autosize: true,
            margin: { l: 55, r: 20, t: 20, b: 45 },
            paper_bgcolor: "rgba(0,0,0,0)",
            plot_bgcolor: "rgba(0,0,0,0)",
            font: { color: color },
            xaxis: axisLayout(spec.x),
            yaxis: axisLayout(spec.y),
            showlegend: named,
            dragmode: "pan",
            annotations: annotations || [],
        };
        // Arrow directions are only true with equal axis scaling.
        if (spec.equal || hasVectors2D(spec)) {
            layout.yaxis.scaleanchor = "x";
            layout.yaxis.scaleratio = 1;
        }
        return layout;
    }

    function sceneAxis(a, defaultTitle) {
        var out = axisLayout(a || {});
        delete out.automargin; // not a scene-axis property
        out.showbackground = false;
        if (!out.title) out.title = { text: defaultTitle };
        return out;
    }

    function buildLayout3D(spec, color, height) {
        var named = spec.series.some(function (s) {
            return s.style && s.style.legend;
        });
        return {
            height: height,
            autosize: true,
            margin: { l: 0, r: 0, t: 0, b: 0 },
            paper_bgcolor: "rgba(0,0,0,0)",
            font: { color: color },
            uirevision: "keep", // keep the camera when sliders trigger Plotly.react
            showlegend: named,
            scene: {
                xaxis: sceneAxis(spec.x, "x"),
                yaxis: sceneAxis(spec.y, "y"),
                zaxis: sceneAxis(spec.z, "z"),
                aspectmode: spec.equal ? "data" : "cube",
            },
        };
    }

    // ── Sliders ─────────────────────────────────────────────────────────────
    function fmt(v) {
        return String(Number(v.toFixed(3)));
    }

    function buildControls(spec, env, onChange, coarseWhileDragging) {
        if (!spec.params.length) return null;
        var box = document.createElement("div");
        box.className = "plot-controls";
        spec.params.forEach(function (p) {
            var row = document.createElement("label");
            row.className = "plot-param";
            var name = document.createElement("span");
            name.textContent = p.name;
            var input = document.createElement("input");
            input.type = "range";
            input.min = p.min;
            input.max = p.max;
            input.step = "any";
            input.value = p.default;
            var out = document.createElement("output");
            out.textContent = fmt(p.default);
            env[p.name] = p.default;
            input.addEventListener("input", function () {
                var v = parseFloat(input.value);
                env[p.name] = v;
                out.textContent = fmt(v);
                onChange(!coarseWhileDragging);
            });
            if (coarseWhileDragging) {
                // full-resolution redraw once the slider is released
                input.addEventListener("change", function () {
                    onChange(true);
                });
            }
            row.appendChild(name);
            row.appendChild(input);
            row.appendChild(out);
            box.appendChild(row);
        });
        return box;
    }

    // ── Mount ───────────────────────────────────────────────────────────────
    function mount(el, Plotly, spec) {
        var threeD = is3D(spec);
        var height =
            parseInt(el.getAttribute("data-plot-height"), 10) || DEFAULT_HEIGHT;
        var env = Object.create(null);
        var graph = document.createElement("div");
        var pending = false;
        var fine = true; // false while a 3D slider is being dragged
        var live = true; // false while the Plotly graph is purged (3D only)
        var camera = null; // last 3D camera, restored after a purge

        var config = CONFIG;
        if (threeD) {
            // WebGL scenes can't be exported as SVG
            config = Object.assign({}, CONFIG, {
                toImageButtonOptions: Object.assign(
                    {},
                    CONFIG.toImageButtonOptions,
                    { format: "png" },
                ),
            });
        }

        function draw() {
            pending = false;
            if (!live) return; // purged: restore() redraws
            var color = getComputedStyle(el).color;
            if (threeD) {
                var layout3d = buildLayout3D(spec, color, height);
                if (camera) layout3d.scene.camera = camera;
                Plotly.react(
                    graph,
                    buildTraces3D(spec, env, fine ? GRID : GRID_DRAG),
                    layout3d,
                    config,
                );
            } else {
                var traces = buildTraces(spec, env);
                var annotations = buildAnnotations(spec, env, color);
                Plotly.react(
                    graph,
                    traces,
                    buildLayout(spec, color, height, traces, annotations),
                    config,
                );
            }
        }

        /**
         * asynchronously updates the graph
         * @param {boolean} [final] false = low-res (3D slider drag)
         */
        function schedule(final) {
            fine = final !== false;
            if (!pending) {
                pending = true;
                requestAnimationFrame(draw);
            }
        }

        var controls = buildControls(spec, env, schedule, threeD); // fills env defaults
        el.textContent = ""; // removes .plot-fallback
        el.appendChild(graph);
        if (controls) el.appendChild(controls);
        el.setAttribute("data-plot-status", "ready");
        draw();

        if (threeD) {
            // Releases the WebGL context but keeps the DOM, sliders and
            // slider values. The graph div keeps its height so the page
            // doesn't jump.
            var purge = function () {
                if (!live) return;
                live = false;
                var l = graph.layout;
                camera =
                    (l && l.scene && l.scene.camera) ||
                    (graph._fullLayout &&
                        graph._fullLayout.scene &&
                        graph._fullLayout.scene.camera) ||
                    camera;
                graph.style.height = (graph.offsetHeight || height) + "px";
                Plotly.purge(graph);
                el.setAttribute("data-plot-status", "purged");
            };
            var restore = function () {
                if (live) return;
                live = true;
                graph.style.height = "";
                el.setAttribute("data-plot-status", "ready");
                draw();
            };
            el.__plotCtl = { purge: purge, restore: restore };
        }

        // Redraws the plot on panning or zooming
        // Helper function to process axis range changes
        function handleAxisChange(eventData) {
            var xMin = eventData["xaxis.range[0]"];
            var xMax = eventData["xaxis.range[1]"];
            var yMin = eventData["yaxis.range[0]"];
            var yMax = eventData["yaxis.range[1]"];

            var rangeChanged = false;

            // 1. Capture X-axis pan/zoom
            if (xMin != null && xMax != null) {
                if (spec.x.min !== xMin || spec.x.max !== xMax) {
                    spec.x.min = xMin;
                    spec.x.max = xMax;
                    rangeChanged = true;
                }
            }

            // 2. Capture Y-axis pan/zoom (prevents snapping/collapsing)
            if (yMin != null && yMax != null) {
                if (!spec.y) spec.y = {};
                if (spec.y.min !== yMin || spec.y.max !== yMax) {
                    spec.y.min = yMin;
                    spec.y.max = yMax;
                    rangeChanged = true;
                }
            }

            // 3. Handle double-click autorange reset for both axes
            if (eventData["xaxis.autorange"] || eventData["yaxis.autorange"]) {
                delete spec.x.min;
                delete spec.x.max;
                if (spec.y) {
                    delete spec.y.min;
                    delete spec.y.max;
                }
                rangeChanged = true;
            }

            // Only redraw if the user actually changed the viewport bounds
            if (rangeChanged) {
                schedule();
            }
        }

        // Bind both real-time dragging and final release events
        // graph.on("plotly_relayouting", handleAxisChange);
        if (!threeD) graph.on("plotly_relayout", handleAxisChange);
    }

    // ── Lazy loading ────────────────────────────────────────────────────────
    var loaders = {};
    function loadPlotly(url) {
        if (!loaders[url]) {
            loaders[url] = new Promise(function (resolve, reject) {
                var s = document.createElement("script");
                s.src = url;
                s.async = true;
                // each bundle overwrites window.Plotly, so capture it right
                // after its script has run
                s.onload = function () {
                    resolve(window.Plotly);
                };
                s.onerror = function () {
                    delete loaders[url];
                    reject(new Error("Plotly failed to load"));
                };
                document.head.appendChild(s);
            });
        }
        return loaders[url];
    }

    function parseSpec(el) {
        try {
            var spec = JSON.parse(el.getAttribute("data-plot"));
            return spec && Array.isArray(spec.series) ? spec : null;
        } catch (e) {
            return null;
        }
    }

    function is3D(spec) {
        return (
            spec.dim === 3 ||
            spec.series.some(function (s) {
                return THREE_D[s.kind];
            })
        );
    }

    function init() {
        var els = document.querySelectorAll("[data-plot]");
        if (!els.length) return;
        // Watches mounted 3D plots with a wide margin: far away -> purge,
        // back within the margin -> redraw.
        var ioFar = null;
        if ("IntersectionObserver" in window) {
            ioFar = new IntersectionObserver(
                function (entries) {
                    entries.forEach(function (e) {
                        var ctl = e.target.__plotCtl;
                        if (!ctl) return;
                        if (e.isIntersecting) ctl.restore();
                        else ctl.purge();
                    });
                },
                { rootMargin: PURGE_MARGIN },
            );
        }
        function activate(el) {
            var spec = parseSpec(el);
            if (!spec) return;
            loadPlotly(is3D(spec) ? PLOTLY_3D_URL : PLOTLY_2D_URL)
                .then(function (P) {
                    mount(el, P, spec);
                    if (ioFar && el.__plotCtl) ioFar.observe(el);
                })
                .catch(function () {});
        }
        if ("IntersectionObserver" in window) {
            var io = new IntersectionObserver(
                function (entries) {
                    entries.forEach(function (e) {
                        if (e.isIntersecting) {
                            io.unobserve(e.target);
                            activate(e.target);
                        }
                    });
                },
                { rootMargin: "200px" },
            );
            els.forEach(function (el) {
                io.observe(el);
            });
        } else {
            els.forEach(activate);
        }
    }

    if (document.readyState === "loading")
        document.addEventListener("DOMContentLoaded", init);
    else init();
})();
