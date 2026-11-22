//! Shared `Plot` -> JSON conversion, used by JsonGen (database chunks) and
//! HtmlGen (`data-plot` attribute) so both emit the identical schema.
//!
//! Schema (unset optional style fields are omitted to keep chunks small):
//! {
//!   "type": "plot",
//!   "dim": 2|3,
//!   "x": {min,max,label,log}, "y": {...}, "z": {min,max,label,log}|null,
//!   "series": [
//!     {"kind":"function","expr":<tree>,"expr_str":"..","domain":[a,b]|null,"style":{..}},
//!     {"kind":"parametric","x":<tree>,"y":<tree>,"x_str":"..","y_str":"..","t":[a,b],"style":{..}},
//!     {"kind":"points","points":[[x,y],..],"style":{..}},
//!     {"kind":"surface","expr":<tree>,"expr_str":"..","x":[a,b],"y":[a,b],"style":{..}},
//!     {"kind":"param_surface","x","y","z" (trees), "*_str", "u":[a,b],"v":[a,b],"style"},
//!     {"kind":"curve3d","x","y","z" (trees), "*_str", "t":[a,b],"style"},
//!     {"kind":"vector","x","y","dx","dy" (trees), "*_str", "style"},
//!     {"kind":"vector3d","x","y","z","dx","dy","dz" (trees), "*_str", "style"},
//!     {"kind":"vector_field","dx","dy" (trees), "*_str", "x":[a,b],"y":[a,b],"nx","ny","scale"|null,"style"},
//!     {"kind":"vector_field3d","dx","dy","dz", "*_str", "x","y","z" ranges, "nx","ny","nz","scale"|null,"style"}
//!   ],
//!   "params": [{name,min,max,default}],
//!   "caption": str|null, "height": n|null, "id": str|null, "label": str|null
//! }
//! style: {color:"#rrggbb", width, dash:"dashed"|"dotted" (absent = solid),
//!         opacity, fill:"to_self"|"to_axis"|"to_previous",
//!         marker:"circle"|"square"|"cross"|"triangle", legend}

use parser::ast;
use serde_json::{Map, Value, json};

pub fn plot_to_json(plot: &ast::Plot) -> Value {
    let series: Vec<Value> = plot.series.iter().map(series_to_json).collect();
    let params: Vec<Value> = plot.params.iter().map(param_to_json).collect();

    json!({
        "type":    "plot",
        "dim":     plot.dim,
        "x":       axis_to_json(&plot.x),
        "y":       axis_to_json(&plot.y),
        "z":       plot.z.as_ref().map(axis_to_json),
        "series":  series,
        "params":  params,
        "caption": plot.caption,
        "height":  plot.height,
        "id":      plot.id.as_ref().map(|n| &n.0),
        "label":   plot.label,
    })
}

fn axis_to_json(a: &ast::Axis) -> Value {
    json!({ "min": a.min, "max": a.max, "label": a.label, "log": a.log })
}

fn param_to_json(p: &ast::PlotParam) -> Value {
    json!({ "name": p.name, "min": p.min, "max": p.max, "default": p.default })
}

fn range(r: (f64, f64)) -> Value {
    json!([r.0, r.1])
}

fn expr_tree(e: &parser::expr::Expr) -> Value {
    serde_json::to_value(e.tree()).unwrap_or(Value::Null)
}

fn series_to_json(s: &ast::Series) -> Value {
    match s {
        ast::Series::Function {
            expr,
            domain,
            style,
        } => json!({
            "kind": "function",
            "expr": expr_tree(expr),
            "expr_str": expr.to_string(),
            "domain": domain.as_ref().map(|d| range(*d)),
            "style": style_to_json(style),
        }),
        ast::Series::Parametric { x, y, t, style } => json!({
            "kind": "parametric",
            "x": expr_tree(x), "y": expr_tree(y),
            "x_str": x.to_string(), "y_str": y.to_string(),
            "t": range(*t),
            "style": style_to_json(style),
        }),
        ast::Series::Points { points, style } => {
            let pts: Vec<Value> = points.iter().map(|(x, y)| json!([x, y])).collect();
            json!({ "kind": "points", "points": pts, "style": style_to_json(style) })
        }
        ast::Series::Surface { expr, x, y, style } => json!({
            "kind": "surface",
            "expr": expr_tree(expr),
            "expr_str": expr.to_string(),
            "x": range(*x), "y": range(*y),
            "style": style_to_json(style),
        }),
        ast::Series::ParamSurface {
            x,
            y,
            z,
            u,
            v,
            style,
        } => json!({
            "kind": "param_surface",
            "x": expr_tree(x), "y": expr_tree(y), "z": expr_tree(z),
            "x_str": x.to_string(), "y_str": y.to_string(), "z_str": z.to_string(),
            "u": range(*u), "v": range(*v),
            "style": style_to_json(style),
        }),
        ast::Series::Curve3D { x, y, z, t, style } => json!({
            "kind": "curve3d",
            "x": expr_tree(x), "y": expr_tree(y), "z": expr_tree(z),
            "x_str": x.to_string(), "y_str": y.to_string(), "z_str": z.to_string(),
            "t": range(*t),
            "style": style_to_json(style),
        }),
        ast::Series::Vector {
            x,
            y,
            dx,
            dy,
            style,
        } => json!({
            "kind": "vector",
            "x": expr_tree(x), "y": expr_tree(y),
            "dx": expr_tree(dx), "dy": expr_tree(dy),
            "x_str": x.to_string(), "y_str": y.to_string(),
            "dx_str": dx.to_string(), "dy_str": dy.to_string(),
            "style": style_to_json(style),
        }),
        ast::Series::Vector3D {
            x,
            y,
            z,
            dx,
            dy,
            dz,
            style,
        } => json!({
            "kind": "vector3d",
            "x": expr_tree(x), "y": expr_tree(y), "z": expr_tree(z),
            "dx": expr_tree(dx), "dy": expr_tree(dy), "dz": expr_tree(dz),
            "x_str": x.to_string(), "y_str": y.to_string(), "z_str": z.to_string(),
            "dx_str": dx.to_string(), "dy_str": dy.to_string(), "dz_str": dz.to_string(),
            "style": style_to_json(style),
        }),
        ast::Series::VectorField {
            dx,
            dy,
            x,
            y,
            nx,
            ny,
            scale,
            style,
        } => json!({
            "kind": "vector_field",
            "dx": expr_tree(dx), "dy": expr_tree(dy),
            "dx_str": dx.to_string(), "dy_str": dy.to_string(),
            "x": range(*x), "y": range(*y),
            "nx": nx, "ny": ny, "scale": scale,
            "style": style_to_json(style),
        }),
        ast::Series::VectorField3D {
            dx,
            dy,
            dz,
            x,
            y,
            z,
            nx,
            ny,
            nz,
            scale,
            style,
        } => json!({
            "kind": "vector_field3d",
            "dx": expr_tree(dx), "dy": expr_tree(dy), "dz": expr_tree(dz),
            "dx_str": dx.to_string(), "dy_str": dy.to_string(), "dz_str": dz.to_string(),
            "x": range(*x), "y": range(*y), "z": range(*z),
            "nx": nx, "ny": ny, "nz": nz, "scale": scale,
            "style": style_to_json(style),
        }),
    }
}

fn style_to_json(s: &ast::Style) -> Value {
    let mut m = Map::new();
    if let Some(c) = &s.color {
        m.insert("color".into(), json!(c.0));
    }
    if let Some(w) = s.width {
        m.insert("width".into(), json!(w));
    }
    match s.dash {
        ast::Dash::Solid => {}
        ast::Dash::Dashed => {
            m.insert("dash".into(), json!("dashed"));
        }
        ast::Dash::Dotted => {
            m.insert("dash".into(), json!("dotted"));
        }
    }
    if let Some(o) = s.opacity {
        m.insert("opacity".into(), json!(o));
    }
    if let Some(f) = &s.fill {
        let f = match f {
            ast::Fill::ToSelf => "to_self",
            ast::Fill::ToAxis => "to_axis",
            ast::Fill::ToPrevious => "to_previous",
        };
        m.insert("fill".into(), json!(f));
    }
    if let Some(mk) = &s.marker {
        let mk = match mk {
            ast::Marker::Circle => "circle",
            ast::Marker::Square => "square",
            ast::Marker::Cross => "cross",
            ast::Marker::Triangle => "triangle",
        };
        m.insert("marker".into(), json!(mk));
    }
    if let Some(l) = &s.legend {
        m.insert("legend".into(), json!(l));
    }
    Value::Object(m)
}
