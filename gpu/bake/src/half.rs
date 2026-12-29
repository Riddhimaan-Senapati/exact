//! The portable game shader must keep its interface when shading runs at half precision.
use crate::reflect::Shader;
use naga::{Handle, Module, Type, TypeInner, front::wgsl::parse_str};

fn half(module: &Module, ty: Handle<Type>) -> bool {
    match &module.types[ty].inner {
        TypeInner::Array { base, .. } | TypeInner::BindingArray { base, .. } => half(module, *base),
        TypeInner::Struct { members, .. } => members.iter().any(|m| half(module, m.ty)),
        inner => inner.scalar().is_some_and(|s| s == naga::Scalar::F16),
    }
}

pub(crate) fn half_buffers(module: &Module) -> bool {
    module.global_variables.iter().any(|(_, v)| {
        (v.binding.is_some() || v.space == naga::AddressSpace::Immediate) && half(module, v.ty)
    })
}

/// Check the authored source separately so even an unused `enable f16;`
/// cannot make the fallback depend on the optional feature.
pub fn check_shading(source: &str, promoted: Option<&str>) -> Result<(), String> {
    if source.contains("f16") && source.contains("enable") {
        // An unknown extension fails parsing, even when no code uses it.
        // A mention in a comment stays a comment.
        if parse_str(&source.replace("f16", "exact_disabled_f16")).is_err() {
            return Err("use alias shading = f32; instead of enabling f16".into());
        }
    }
    let Some(text) = promoted else { return Ok(()) };
    // Inspect overrides before reflection resolves their default values.
    let module = &parse_str(text).map_err(|e| e.emit_to_string(text))?;
    if half_buffers(module)
        || module.overrides.iter().any(|(_, o)| half(module, o.ty))
        || module.entry_points.iter().any(|ep| {
            ep.function.arguments.iter().any(|a| half(module, a.ty))
                || ep
                    .function
                    .result
                    .as_ref()
                    .is_some_and(|r| half(module, r.ty))
        })
    {
        return Err("keep bindings, overrides and stage inputs and outputs at 32 bits".into());
    }
    let base = Shader::parse(source)?;
    let variant = Shader::parse(text)?;
    if base.reflection.entries != variant.reflection.entries {
        return Err("keep the same reflected interface at both precisions".into());
    }
    Ok(())
}
