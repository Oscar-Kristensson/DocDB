// Plot renderer for HtmlGen output. Upgrades every [data-plot] element:
// parses the spec (see plot_json.rs for the schema), samples it with a small
// tree-walking evaluator (no eval / new Function), draws it with Plotly and
// adds a slider per #param. Plotly is fetched lazily, only once a plot
// scrolls into view. If anything fails, the .plot-fallback content stays.
// The evaluator must stay in sync with Expr::eval in expr.rs.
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

    // Cartesian-only bundle (2D). Swap for a custom bundle once 3D is rendered.
    var PLOTLY_URL = "https://cdn.plot.ly/plotly-cartesian-2.35.2.min.js";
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
    var THREE_D = { surface: true, param_surface: true, curve3d: true };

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
        console.log(spec);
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
            } else {
                return;
            }
            traces.push(applyStyle(t, s.style));
        });
        return traces;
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

    function buildLayout(spec, color, height, traces) {
        var named = traces.some(function (t) {
            return t.showlegend;
        });
        return {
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
        };
    }

    // ── Sliders ─────────────────────────────────────────────────────────────
    function fmt(v) {
        return String(Number(v.toFixed(3)));
    }

    function buildControls(spec, env, onChange) {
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
                onChange();
            });
            row.appendChild(name);
            row.appendChild(input);
            row.appendChild(out);
            box.appendChild(row);
        });
        return box;
    }

    // ── Mount ───────────────────────────────────────────────────────────────
    function mount(el, Plotly) {
        var spec;
        try {
            spec = JSON.parse(el.getAttribute("data-plot"));
        } catch (e) {
            return;
        }
        if (!spec || !Array.isArray(spec.series)) return;

        if (
            spec.series.some(function (s) {
                return THREE_D[s.kind];
            })
        ) {
            el.setAttribute("data-plot-status", "unsupported"); // fallback stays
            return;
        }

        var height =
            parseInt(el.getAttribute("data-plot-height"), 10) || DEFAULT_HEIGHT;
        var env = Object.create(null);
        var graph = document.createElement("div");
        var pending = false;

        function draw() {
            pending = false;
            var traces = buildTraces(spec, env);
            var color = getComputedStyle(el).color;
            Plotly.react(
                graph,
                traces,
                buildLayout(spec, color, height, traces),
                CONFIG,
            );
        }

        /**
         * asynchronously updates the graph
         */
        function schedule() {
            if (!pending) {
                pending = true;
                requestAnimationFrame(draw);
            }
        }

        var controls = buildControls(spec, env, schedule); // fills env defaults
        el.textContent = ""; // removes .plot-fallback
        el.appendChild(graph);
        if (controls) el.appendChild(controls);
        el.setAttribute("data-plot-status", "ready");
        draw();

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
        graph.on("plotly_relayout", handleAxisChange);
    }

    // ── Lazy loading ────────────────────────────────────────────────────────
    var plotlyPromise = null;
    function loadPlotly() {
        if (window.Plotly) return Promise.resolve(window.Plotly);
        if (!plotlyPromise) {
            plotlyPromise = new Promise(function (resolve, reject) {
                var s = document.createElement("script");
                s.src = PLOTLY_URL;
                s.async = true;
                s.onload = function () {
                    resolve(window.Plotly);
                };
                s.onerror = function () {
                    plotlyPromise = null;
                    reject(new Error("Plotly failed to load"));
                };
                document.head.appendChild(s);
            });
        }
        return plotlyPromise;
    }

    function init() {
        var els = document.querySelectorAll("[data-plot]");
        if (!els.length) return;
        function activate(el) {
            loadPlotly()
                .then(function (P) {
                    mount(el, P);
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
