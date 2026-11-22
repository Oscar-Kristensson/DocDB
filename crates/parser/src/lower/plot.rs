// ── #plot ────────────────────────────────────────────────────────────────
// `#plot` and its children are consumed here, so `validate_func_call` never
// sees them. Every argument check (unknown keys, wrong types, ranges) lives
// in this section.

use crate::ast;
use crate::expr;
use crate::lower::helpers;
use std::collections::HashSet;

/// Names a param may not use: reserved for series variables / constants.
const PLOT_RESERVED: &[&str] = &["x", "y", "z", "t", "u", "v", "pi", "e"];

pub fn lower_plot(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    const CTX: &str = "#plot";
    helpers::check_args(
        CTX,
        &fc.args,
        &[
            "xmin", "xmax", "ymin", "ymax", "zmin", "zmax", "xlabel", "ylabel", "zlabel", "xlog",
            "ylog", "zlog", "caption", "height", "label",
        ],
    )?;

    let x = lower_axis(CTX, &fc.args, "x")?;
    let y = lower_axis(CTX, &fc.args, "y")?;
    let caption = helpers::arg_str(CTX, &fc.args, "caption")?;
    let label = helpers::arg_ident(CTX, &fc.args, "label")?;
    let height = match helpers::named(&fc.args, "height") {
        None => None,
        Some(ast::Value::Int(n)) => match usize::try_from(*n) {
            Ok(h) if h > 0 => Some(h),
            _ => return Err(ast::ParseError::new("#plot: 'height' must be positive")),
        },
        Some(_) => {
            return Err(ast::ParseError::new("#plot: 'height' must be an integer"));
        }
    };

    let body = match fc.bodies {
        Some(mut b) if b.len() == 1 => b.pop().unwrap(),
        _ => return Err(ast::ParseError::new("#plot requires exactly one body")),
    };

    // Pass 1: sort children. Params are lowered now because series need
    // their names to validate expression variables.
    let mut params: Vec<ast::PlotParam> = Vec::new();
    let mut pending: Vec<ast::FuncCall> = Vec::new();
    for block in body {
        let ast::Block::FuncCall(c) = block else {
            return Err(ast::ParseError::new(
                "#plot body may only contain #curve, #points, #surface, #param_surface, #curve3d, #param, #vector3d, #vector_field3d",
            ));
        };
        let name = c.name.0.clone();
        if c.bodies.is_some() {
            return Err(ast::ParseError::new(format!(
                "#{name} inside #plot does not take a body"
            )));
        }
        match name.as_str() {
            "param" => params.push(lower_param(&c)?),
            "curve" | "points" | "surface" | "param_surface" | "curve3d" | "vector"
            | "vector3d" | "vector_field" | "vector_field3d" => pending.push(c),
            other => {
                return Err(ast::ParseError::new(format!(
                    "unknown #plot child #{other}"
                )));
            }
        }
    }

    let mut seen = HashSet::new();
    for p in &params {
        if !seen.insert(p.name.as_str()) {
            return Err(ast::ParseError::new(format!(
                "#plot: duplicate #param '{}'",
                p.name
            )));
        }
    }

    // Dimension: inferred from the children, never mixed.
    let has_3d = pending.iter().any(|c| is_3d_series(&c.name.0));
    let has_2d = pending.iter().any(|c| !is_3d_series(&c.name.0));
    if has_3d && has_2d {
        return Err(ast::ParseError::new(
            "#plot: cannot mix 2D series (#curve, #points) with 3D series (#surface, #param_surface, #curve3d)",
        ));
    }
    let dim: u8 = if has_3d { 3 } else { 2 };

    let z = if has_3d {
        Some(lower_axis(CTX, &fc.args, "z")?)
    } else {
        if ["zmin", "zmax", "zlabel", "zlog"]
            .iter()
            .any(|k| helpers::named(&fc.args, k).is_some())
        {
            return Err(ast::ParseError::new(
                "#plot: 'zmin', 'zmax', 'zlabel' and 'zlog' only apply to 3D plots",
            ));
        }
        None
    };

    // Pass 2: series, in source order.
    let curve_scope = scope(&["x"], &params);
    let mut series = Vec::with_capacity(pending.len());
    for c in &pending {
        series.push(match c.name.0.as_str() {
            "curve" => lower_curve(c, &curve_scope)?,
            "points" => lower_points(c)?,
            "surface" => lower_surface(c, &params, &x, &y)?,
            "param_surface" => lower_param_surface(c, &params)?,
            "curve3d" => lower_curve3d(c, &params)?,
            "vector" => lower_vector(c, &params)?,
            "vector3d" => lower_vector3d(c, &params)?,
            "vector_field" => lower_vector_field(c, &params, &x, &y)?,
            "vector_field3d" => lower_vector_field3d(c, &params, &x, &y, z.as_ref())?,
            other => {
                return Err(ast::ParseError::new(format!(
                    "unknown #plot child #{other}"
                )));
            }
        });
    }

    if series.is_empty() {
        return Err(ast::ParseError::new(
            "#plot needs at least one #curve, #points, #surface, #param_surface, #vector3d, #vector_field3d or #curve3d",
        ));
    }
    let needs_x_range = series
        .iter()
        .any(|s| matches!(s, ast::Series::Function { domain: None, .. }));
    if needs_x_range && (x.min.is_none() || x.max.is_none()) {
        return Err(ast::ParseError::new(
            "#plot: a #curve without 'from'/'to' needs both 'xmin' and 'xmax' on the #plot",
        ));
    }

    Ok(ast::Block::Plot(ast::Plot {
        dim,
        x,
        y,
        z,
        series,
        params,
        caption,
        height,
        id: None,
        label,
    }))
}

/// `axis` is "x" or "y"; reads `{axis}min`, `{axis}max`, `{axis}label`, `{axis}log`.
fn lower_axis(ctx: &str, args: &[ast::Arg], axis: &str) -> Result<ast::Axis, ast::ParseError> {
    let min = helpers::arg_f64(ctx, args, &format!("{axis}min"))?;
    let max = helpers::arg_f64(ctx, args, &format!("{axis}max"))?;
    let label = helpers::arg_str(ctx, args, &format!("{axis}label"))?;
    let log = helpers::arg_bool(ctx, args, &format!("{axis}log"))?.unwrap_or(false);

    if let (Some(lo), Some(hi)) = (min, max) {
        if lo >= hi {
            return Err(ast::ParseError::new(format!(
                "{ctx}: {axis}min ({lo}) must be less than {axis}max ({hi})"
            )));
        }
    }
    if log {
        for (n, v) in [("min", min), ("max", max)] {
            if let Some(v) = v {
                if v <= 0.0 {
                    return Err(ast::ParseError::new(format!(
                        "{ctx}: {axis}{n} must be positive on a log axis"
                    )));
                }
            }
        }
    }
    Ok(ast::Axis {
        min,
        max,
        label,
        log,
    })
}

/// `#curve(expr: "a*sin(x)", from: 0, to: 6, color: blue, dashed: true, ...)`
fn lower_curve(c: &ast::FuncCall, allowed: &[&str]) -> Result<ast::Series, ast::ParseError> {
    const CTX: &str = "#curve";
    helpers::check_args(
        CTX,
        &c.args,
        &[
            "expr", "from", "to", "color", "width", "dashed", "dotted", "opacity", "legend",
        ],
    )?;

    let src = helpers::arg_str(CTX, &c.args, "expr")?
        .ok_or_else(|| ast::ParseError::new("#curve requires an 'expr' argument"))?;
    let expr = expr::Expr::parse(&src).map_err(|e| {
        ast::ParseError::new(format!("#curve: invalid expr \"{src}\": {}", e.message))
    })?;
    expr.validate(allowed)
        .map_err(|e| ast::ParseError::new(format!("#curve: {}", e.message)))?;

    let domain = match (
        helpers::arg_f64(CTX, &c.args, "from")?,
        helpers::arg_f64(CTX, &c.args, "to")?,
    ) {
        (None, None) => None,
        (Some(a), Some(b)) if a < b => Some((a, b)),
        (Some(a), Some(b)) => {
            return Err(ast::ParseError::new(format!(
                "#curve: 'from' ({a}) must be less than 'to' ({b})"
            )));
        }
        _ => {
            return Err(ast::ParseError::new(
                "#curve: 'from' and 'to' must be given together",
            ));
        }
    };

    Ok(ast::Series::Function {
        expr,
        domain,
        style: lower_style(CTX, &c.args)?,
    })
}

/// `#points(points: "0,0; 1,2; 2,4", marker: square, color: red)`
/// `marker: none` draws no marker (reserved for future line sugar).
fn lower_points(c: &ast::FuncCall) -> Result<ast::Series, ast::ParseError> {
    const CTX: &str = "#points";
    helpers::check_args(
        CTX,
        &c.args,
        &["points", "marker", "color", "opacity", "legend"],
    )?;

    let src = helpers::arg_str(CTX, &c.args, "points")?
        .ok_or_else(|| ast::ParseError::new("#points requires a 'points' argument"))?;
    let points = parse_points(CTX, &src)?;

    let marker = match helpers::arg_word(CTX, &c.args, "marker")? {
        None => Some(ast::Marker::Circle),
        Some(m) => match m.to_lowercase().as_str() {
            "circle" => Some(ast::Marker::Circle),
            "square" => Some(ast::Marker::Square),
            "cross" => Some(ast::Marker::Cross),
            "triangle" => Some(ast::Marker::Triangle),
            "none" => None,
            other => {
                return Err(ast::ParseError::new(format!(
                    "#points: unknown marker '{other}': expected circle, square, cross, triangle, none"
                )));
            }
        },
    };

    let mut style = lower_style(CTX, &c.args)?;
    style.marker = marker;
    Ok(ast::Series::Points { points, style })
}

fn is_3d_series(name: &str) -> bool {
    matches!(
        name,
        "surface" | "param_surface" | "curve3d" | "vector3d" | "vector_field3d"
    )
}

/// Variables a series' expressions may use: its own coordinate variables
/// plus the names of the declared params.
fn scope<'a>(base: &[&'a str], params: &'a [ast::PlotParam]) -> Vec<&'a str> {
    base.iter()
        .copied()
        .chain(params.iter().map(|p| p.name.as_str()))
        .collect()
}

/// Required string arg parsed as an `Expr` and checked against `allowed`.
fn expr_arg(
    ctx: &str,
    args: &[ast::Arg],
    key: &str,
    allowed: &[&str],
) -> Result<expr::Expr, ast::ParseError> {
    let src = helpers::arg_str(ctx, args, key)?
        .ok_or_else(|| ast::ParseError::new(format!("{ctx} requires an '{key}' argument")))?;
    let e = expr::Expr::parse(&src).map_err(|e| {
        ast::ParseError::new(format!("{ctx}: invalid {key} \"{src}\": {}", e.message))
    })?;
    e.validate(allowed)
        .map_err(|e| ast::ParseError::new(format!("{ctx}: {}", e.message)))?;
    Ok(e)
}

/// `(lo, hi)` from two keys, each falling back to `fallback` (the plot axis)
/// when absent. Both must end up known, with lo < hi.
fn range_arg(
    ctx: &str,
    args: &[ast::Arg],
    lo_key: &str,
    hi_key: &str,
    fallback: (Option<f64>, Option<f64>),
) -> Result<(f64, f64), ast::ParseError> {
    let lo = helpers::arg_f64(ctx, args, lo_key)?.or(fallback.0);
    let hi = helpers::arg_f64(ctx, args, hi_key)?.or(fallback.1);
    match (lo, hi) {
        (Some(lo), Some(hi)) if lo < hi => Ok((lo, hi)),
        (Some(lo), Some(hi)) => Err(ast::ParseError::new(format!(
            "{ctx}: '{lo_key}' ({lo}) must be less than '{hi_key}' ({hi})"
        ))),
        _ => Err(ast::ParseError::new(format!(
            "{ctx} needs both '{lo_key}' and '{hi_key}'"
        ))),
    }
}

/// `#surface(expr: "sin(x)*cos(y)", xmin: 0, xmax: 6, ymin: 0, ymax: 6, color: blue)`
/// z = f(x, y). `xmin`/`xmax`/`ymin`/`ymax` fall back to the #plot's axis ranges.
fn lower_surface(
    c: &ast::FuncCall,
    params: &[ast::PlotParam],
    px: &ast::Axis,
    py: &ast::Axis,
) -> Result<ast::Series, ast::ParseError> {
    const CTX: &str = "#surface";
    helpers::check_args(
        CTX,
        &c.args,
        &[
            "expr", "xmin", "xmax", "ymin", "ymax", "color", "opacity", "legend",
        ],
    )?;
    let allowed = scope(&["x", "y"], params);
    let expr = expr_arg(CTX, &c.args, "expr", &allowed)?;
    let x = range_arg(CTX, &c.args, "xmin", "xmax", (px.min, px.max))?;
    let y = range_arg(CTX, &c.args, "ymin", "ymax", (py.min, py.max))?;
    Ok(ast::Series::Surface {
        expr,
        x,
        y,
        style: lower_style(CTX, &c.args)?,
    })
}

/// `#param_surface(x: "cos(u)*sin(v)", y: "sin(u)*sin(v)", z: "cos(v)",
///                 umin: 0, umax: 6, vmin: 0, vmax: 3)`
fn lower_param_surface(
    c: &ast::FuncCall,
    params: &[ast::PlotParam],
) -> Result<ast::Series, ast::ParseError> {
    const CTX: &str = "#param_surface";
    helpers::check_args(
        CTX,
        &c.args,
        &[
            "x", "y", "z", "umin", "umax", "vmin", "vmax", "color", "opacity", "legend",
        ],
    )?;
    let allowed = scope(&["u", "v"], params);
    let x = expr_arg(CTX, &c.args, "x", &allowed)?;
    let y = expr_arg(CTX, &c.args, "y", &allowed)?;
    let z = expr_arg(CTX, &c.args, "z", &allowed)?;
    let u = range_arg(CTX, &c.args, "umin", "umax", (None, None))?;
    let v = range_arg(CTX, &c.args, "vmin", "vmax", (None, None))?;
    Ok(ast::Series::ParamSurface {
        x,
        y,
        z,
        u,
        v,
        style: lower_style(CTX, &c.args)?,
    })
}

/// `#curve3d(x: "cos(t)", y: "sin(t)", z: "t", tmin: 0, tmax: 12, color: red)`
fn lower_curve3d(
    c: &ast::FuncCall,
    params: &[ast::PlotParam],
) -> Result<ast::Series, ast::ParseError> {
    const CTX: &str = "#curve3d";
    helpers::check_args(
        CTX,
        &c.args,
        &[
            "x", "y", "z", "tmin", "tmax", "color", "width", "dashed", "dotted", "opacity",
            "legend",
        ],
    )?;
    let allowed = scope(&["t"], params);
    let x = expr_arg(CTX, &c.args, "x", &allowed)?;
    let y = expr_arg(CTX, &c.args, "y", &allowed)?;
    let z = expr_arg(CTX, &c.args, "z", &allowed)?;
    let t = range_arg(CTX, &c.args, "tmin", "tmax", (None, None))?;
    Ok(ast::Series::Curve3D {
        x,
        y,
        z,
        t,
        style: lower_style(CTX, &c.args)?,
    })
}

/// `#param(name: "a", min: 0, max: 3, default: 1)`; `default` falls back to `min`.
fn lower_param(c: &ast::FuncCall) -> Result<ast::PlotParam, ast::ParseError> {
    const CTX: &str = "#param";
    helpers::check_args(CTX, &c.args, &["name", "min", "max", "default"])?;

    let name = helpers::arg_word(CTX, &c.args, "name")?
        .ok_or_else(|| ast::ParseError::new("#param requires a 'name' argument"))?;
    let valid_ident = name
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    if !valid_ident {
        return Err(ast::ParseError::new(format!(
            "#param: '{name}' is not a valid name (letters, digits, underscore; no leading digit)"
        )));
    }
    if PLOT_RESERVED.contains(&name.as_str()) || expr::FUNCS.iter().any(|(f, _)| *f == name) {
        return Err(ast::ParseError::new(format!(
            "#param: '{name}' is reserved (a variable, constant or function name)"
        )));
    }

    let min = helpers::arg_f64(CTX, &c.args, "min")?
        .ok_or_else(|| ast::ParseError::new("#param requires a 'min' argument"))?;
    let max = helpers::arg_f64(CTX, &c.args, "max")?
        .ok_or_else(|| ast::ParseError::new("#param requires a 'max' argument"))?;
    if min >= max {
        return Err(ast::ParseError::new(format!(
            "#param '{name}': min ({min}) must be less than max ({max})"
        )));
    }
    let default = helpers::arg_f64(CTX, &c.args, "default")?.unwrap_or(min);
    if default < min || default > max {
        return Err(ast::ParseError::new(format!(
            "#param '{name}': default ({default}) must lie in [{min}, {max}]"
        )));
    }
    Ok(ast::PlotParam {
        name,
        min,
        max,
        default,
    })
}

/// color / width / dashed / dotted / opacity / legend. Callers gate which
/// keys are legal via `check_args`; absent keys leave the field at default.
fn lower_style(ctx: &str, args: &[ast::Arg]) -> Result<ast::Style, ast::ParseError> {
    let color = match helpers::arg_word(ctx, args, "color")? {
        Some(s) => Some(parse_color(ctx, &s)?),
        None => None,
    };
    let width = helpers::arg_f64(ctx, args, "width")?;
    if width.is_some_and(|w| w <= 0.0) {
        return Err(ast::ParseError::new(format!(
            "{ctx}: 'width' must be positive"
        )));
    }
    let dashed = helpers::arg_bool(ctx, args, "dashed")?.unwrap_or(false);
    let dotted = helpers::arg_bool(ctx, args, "dotted")?.unwrap_or(false);
    let dash = match (dashed, dotted) {
        (true, true) => {
            return Err(ast::ParseError::new(format!(
                "{ctx}: 'dashed' and 'dotted' are mutually exclusive"
            )));
        }
        (true, false) => ast::Dash::Dashed,
        (false, true) => ast::Dash::Dotted,
        (false, false) => ast::Dash::Solid,
    };
    let opacity = helpers::arg_f64(ctx, args, "opacity")?;
    if opacity.is_some_and(|o| !(0.0..=1.0).contains(&o)) {
        return Err(ast::ParseError::new(format!(
            "{ctx}: 'opacity' must be between 0 and 1"
        )));
    }
    let legend = helpers::arg_str(ctx, args, "legend")?;
    Ok(ast::Style {
        color,
        width,
        dash,
        opacity,
        legend,
        ..Default::default()
    })
}

/// Palette name or `#rgb` / `#rrggbb` → normalized lowercase `#rrggbb`.
pub fn parse_color(ctx: &str, s: &str) -> Result<ast::Color, ast::ParseError> {
    let s = s.trim().to_lowercase();
    let palette = match s.as_str() {
        "red" => Some("#d62728"),
        "blue" => Some("#1f77b4"),
        "green" => Some("#2ca02c"),
        "orange" => Some("#ff7f0e"),
        "purple" => Some("#9467bd"),
        "black" => Some("#000000"),
        "gray" | "grey" => Some("#7f7f7f"),
        _ => None,
    };
    if let Some(hex) = palette {
        return Ok(ast::Color(hex.to_string()));
    }
    if let Some(h) = s.strip_prefix('#') {
        if h.chars().all(|c| c.is_ascii_hexdigit()) {
            match h.len() {
                6 => return Ok(ast::Color(format!("#{h}"))),
                3 => {
                    let e: String = h.chars().flat_map(|c| [c, c]).collect();
                    return Ok(ast::Color(format!("#{e}")));
                }
                _ => {}
            }
        }
    }
    Err(ast::ParseError::new(format!(
        "{ctx}: unknown color '{s}': use red, blue, green, orange, purple, black, gray or a quoted \"#rrggbb\""
    )))
}

/// `"0,0; 1,2; 2,4"` → points. A trailing `;` is allowed.
fn parse_points(ctx: &str, src: &str) -> Result<Vec<(f64, f64)>, ast::ParseError> {
    let mut out = Vec::new();
    for (i, seg) in src.split(';').enumerate() {
        if seg.trim().is_empty() {
            continue;
        }
        let bad = || {
            ast::ParseError::new(format!(
                "{ctx}: point {} ('{}') must look like 'x,y'",
                i + 1,
                seg.trim()
            ))
        };
        let (a, b) = seg.split_once(',').ok_or_else(bad)?;
        let parse = |t: &str| t.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        match (parse(a), parse(b)) {
            (Some(x), Some(y)) => out.push((x, y)),
            _ => return Err(bad()),
        }
    }
    if out.is_empty() {
        return Err(ast::ParseError::new(format!("{ctx}: 'points' is empty")));
    }
    Ok(out)
}

// ── Vectors and vector fields ─────────────────────────────────────────────

/// A number or a quoted expression. `default` is used when the key is absent;
/// without one the key is required.
fn scalar_arg(
    ctx: &str,
    args: &[ast::Arg],
    key: &str,
    allowed: &[&str],
    default: Option<f64>,
) -> Result<expr::Expr, ast::ParseError> {
    match helpers::named(args, key) {
        None => default
            .map(expr::Expr::Num)
            .ok_or_else(|| ast::ParseError::new(format!("{ctx} requires a '{key}' argument"))),
        Some(ast::Value::Int(n)) => Ok(expr::Expr::Num(*n as f64)),
        Some(ast::Value::Float(f)) if f.is_finite() => Ok(expr::Expr::Num(*f)),
        Some(ast::Value::Str(_)) => expr_arg(ctx, args, key, allowed),
        Some(_) => Err(ast::ParseError::new(format!(
            "{ctx}: '{key}' must be a number or a quoted expression"
        ))),
    }
}

/// Optional integer in `min..=max`, `default` when absent.
fn count_arg(
    ctx: &str,
    args: &[ast::Arg],
    key: &str,
    default: usize,
    min: usize,
    max: usize,
) -> Result<usize, ast::ParseError> {
    match helpers::named(args, key) {
        None => Ok(default),
        Some(ast::Value::Int(n)) => match usize::try_from(*n) {
            Ok(v) if (min..=max).contains(&v) => Ok(v),
            _ => Err(ast::ParseError::new(format!(
                "{ctx}: '{key}' must be between {min} and {max}"
            ))),
        },
        Some(_) => Err(ast::ParseError::new(format!(
            "{ctx}: '{key}' must be an integer"
        ))),
    }
}

fn scale_arg(ctx: &str, args: &[ast::Arg]) -> Result<Option<f64>, ast::ParseError> {
    let s = helpers::arg_f64(ctx, args, "scale")?;
    if s.is_some_and(|v| v <= 0.0) {
        return Err(ast::ParseError::new(format!(
            "{ctx}: 'scale' must be positive"
        )));
    }
    Ok(s)
}

/// `#vector(x: 0, y: 0, dx: "a*2", dy: 1, color: red, width: 3)`
/// 2D arrows are drawn as Plotly annotations, which cannot be dashed or
/// appear in the legend, so 'dashed', 'dotted' and 'legend' are rejected.
fn lower_vector(
    c: &ast::FuncCall,
    params: &[ast::PlotParam],
) -> Result<ast::Series, ast::ParseError> {
    const CTX: &str = "#vector";
    helpers::check_args(
        CTX,
        &c.args,
        &["x", "y", "dx", "dy", "color", "width", "opacity"],
    )?;
    let allowed = scope(&[], params); // params only: no x/t on a single vector
    Ok(ast::Series::Vector {
        x: scalar_arg(CTX, &c.args, "x", &allowed, Some(0.0))?,
        y: scalar_arg(CTX, &c.args, "y", &allowed, Some(0.0))?,
        dx: scalar_arg(CTX, &c.args, "dx", &allowed, None)?,
        dy: scalar_arg(CTX, &c.args, "dy", &allowed, None)?,
        style: lower_style(CTX, &c.args)?,
    })
}

/// `#vector3d(x: 0, y: 0, z: 0, dx: 1, dy: 1, dz: "a", color: green, dashed: true)`
fn lower_vector3d(
    c: &ast::FuncCall,
    params: &[ast::PlotParam],
) -> Result<ast::Series, ast::ParseError> {
    const CTX: &str = "#vector3d";
    helpers::check_args(
        CTX,
        &c.args,
        &[
            "x", "y", "z", "dx", "dy", "dz", "color", "width", "dashed", "dotted", "opacity",
            "legend",
        ],
    )?;
    let allowed = scope(&[], params);
    Ok(ast::Series::Vector3D {
        x: scalar_arg(CTX, &c.args, "x", &allowed, Some(0.0))?,
        y: scalar_arg(CTX, &c.args, "y", &allowed, Some(0.0))?,
        z: scalar_arg(CTX, &c.args, "z", &allowed, Some(0.0))?,
        dx: scalar_arg(CTX, &c.args, "dx", &allowed, None)?,
        dy: scalar_arg(CTX, &c.args, "dy", &allowed, None)?,
        dz: scalar_arg(CTX, &c.args, "dz", &allowed, None)?,
        style: lower_style(CTX, &c.args)?,
    })
}

/// `#vector_field(dx: "-y", dy: "x", nx: 12, ny: 12, scale: 0.3, color: blue)`
/// `xmin`/`xmax`/`ymin`/`ymax` fall back to the #plot's axis ranges.
fn lower_vector_field(
    c: &ast::FuncCall,
    params: &[ast::PlotParam],
    px: &ast::Axis,
    py: &ast::Axis,
) -> Result<ast::Series, ast::ParseError> {
    const CTX: &str = "#vector_field";
    helpers::check_args(
        CTX,
        &c.args,
        &[
            "dx", "dy", "xmin", "xmax", "ymin", "ymax", "nx", "ny", "scale", "color", "width",
            "opacity",
        ],
    )?;
    let allowed = scope(&["x", "y"], params);
    Ok(ast::Series::VectorField {
        dx: scalar_arg(CTX, &c.args, "dx", &allowed, None)?,
        dy: scalar_arg(CTX, &c.args, "dy", &allowed, None)?,
        x: range_arg(CTX, &c.args, "xmin", "xmax", (px.min, px.max))?,
        y: range_arg(CTX, &c.args, "ymin", "ymax", (py.min, py.max))?,
        nx: count_arg(CTX, &c.args, "nx", 12, 2, 25)?,
        ny: count_arg(CTX, &c.args, "ny", 12, 2, 25)?,
        scale: scale_arg(CTX, &c.args)?,
        style: lower_style(CTX, &c.args)?,
    })
}

/// `#vector_field3d(dx: "y", dy: "-x", dz: 0, nx: 5, ny: 5, nz: 5)`
fn lower_vector_field3d(
    c: &ast::FuncCall,
    params: &[ast::PlotParam],
    px: &ast::Axis,
    py: &ast::Axis,
    pz: Option<&ast::Axis>,
) -> Result<ast::Series, ast::ParseError> {
    const CTX: &str = "#vector_field3d";
    helpers::check_args(
        CTX,
        &c.args,
        &[
            "dx", "dy", "dz", "xmin", "xmax", "ymin", "ymax", "zmin", "zmax", "nx", "ny", "nz",
            "scale", "color", "width", "opacity",
        ],
    )?;
    let allowed = scope(&["x", "y", "z"], params);
    let zf = pz.map(|a| (a.min, a.max)).unwrap_or((None, None));
    Ok(ast::Series::VectorField3D {
        dx: scalar_arg(CTX, &c.args, "dx", &allowed, None)?,
        dy: scalar_arg(CTX, &c.args, "dy", &allowed, None)?,
        dz: scalar_arg(CTX, &c.args, "dz", &allowed, None)?,
        x: range_arg(CTX, &c.args, "xmin", "xmax", (px.min, px.max))?,
        y: range_arg(CTX, &c.args, "ymin", "ymax", (py.min, py.max))?,
        z: range_arg(CTX, &c.args, "zmin", "zmax", zf)?,
        nx: count_arg(CTX, &c.args, "nx", 6, 2, 12)?,
        ny: count_arg(CTX, &c.args, "ny", 6, 2, 12)?,
        nz: count_arg(CTX, &c.args, "nz", 6, 2, 12)?,
        scale: scale_arg(CTX, &c.args)?,
        style: lower_style(CTX, &c.args)?,
    })
}
