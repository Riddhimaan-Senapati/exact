use super::{ByteArgs, DoorError, Json, ModuleSchema, SchemaIndex};
use exact_module_schema::{Base64Input, FieldDecl, ModuleKind, OperationDecl, TypeRef};
use std::collections::BTreeMap;

pub(super) fn validate_operation_args(
    schema: &ModuleSchema,
    index: Option<&SchemaIndex>,
    op: &OperationDecl,
    args: &BTreeMap<String, Json>,
    bytes: &ByteArgs,
) -> Result<(), DoorError> {
    for (i, &(name, buffer)) in bytes.iter().enumerate() {
        let path = FieldPath::Root(name);
        let field = op.args.iter().find(|f| f.name == name);
        let Some(TypeRef::Bytes { max_bytes }) = field.map(|f| &f.ty) else {
            return Err(path.invalid("a byte buffer is passed only for a bytes argument"));
        };
        if args.contains_key(name) || bytes[i + 1..].iter().any(|(n, _)| *n == name) {
            return Err(path.invalid("passed more than once"));
        }
        path.byte_length("byte", buffer.len(), *max_bytes)?;
    }
    for field in &op.args {
        if !bytes.iter().any(|(name, _)| *name == field.name) {
            let path = FieldPath::Root(&field.name);
            validate_field(schema, index, path, field, args.get(&field.name))?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum FieldPath<'a> {
    Root(&'a str),
    Nested(&'a FieldPath<'a>, &'a str),
}

impl FieldPath<'_> {
    fn invalid(self, reason: impl Into<String>) -> DoorError {
        DoorError::InvalidArgument {
            field: self.to_string(),
            reason: reason.into(),
        }
    }

    fn require<T>(self, value: Option<T>, reason: &str) -> Result<T, DoorError> {
        value.ok_or_else(|| self.invalid(reason))
    }

    fn range<T: PartialOrd + std::fmt::Display>(
        self,
        n: T,
        min: Option<T>,
        max: Option<T>,
    ) -> Result<(), DoorError> {
        if let Some(lo) = min.filter(|lo| n < *lo) {
            return Err(self.invalid(format!("{n} is below minimum {lo}")));
        }
        if let Some(hi) = max.filter(|hi| n > *hi) {
            return Err(self.invalid(format!("{n} is above maximum {hi}")));
        }
        Ok(())
    }

    fn byte_length(self, kind: &str, len: usize, max: Option<u32>) -> Result<(), DoorError> {
        if let Some(limit) = max.filter(|&limit| len > limit as usize) {
            return Err(self.invalid(format!("{kind} length {len} exceeds max_bytes {limit}")));
        }
        Ok(())
    }
}

impl std::fmt::Display for FieldPath<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Root(name) => f.write_str(name),
            Self::Nested(parent, name) => write!(f, "{parent}.{name}"),
        }
    }
}

fn validate_field(
    schema: &ModuleSchema,
    index: Option<&SchemaIndex>,
    path: FieldPath<'_>,
    field: &FieldDecl,
    value: Option<&Json>,
) -> Result<(), DoorError> {
    match value {
        None | Some(Json::Null) if field.optional => Ok(()),
        Some(v) => validate_json_value_at(schema, index, path, &field.ty, v),
        None => Err(path.invalid(match path {
            FieldPath::Root(_) => "missing required argument",
            FieldPath::Nested(..) => "missing required field",
        })),
    }
}

/// Check a view payload against the same wire types as an operation.
pub fn validate_json_value(
    schema: &ModuleSchema,
    field: &str,
    ty: &TypeRef,
    val: &Json,
) -> Result<(), DoorError> {
    validate_json_value_with_index(schema, None, field, ty, val)
}

pub(super) fn validate_json_value_with_index(
    schema: &ModuleSchema,
    index: Option<&SchemaIndex>,
    field: &str,
    ty: &TypeRef,
    val: &Json,
) -> Result<(), DoorError> {
    validate_json_value_at(schema, index, FieldPath::Root(field), ty, val)
}

fn validate_json_value_at(
    schema: &ModuleSchema,
    index: Option<&SchemaIndex>,
    field: FieldPath<'_>,
    ty: &TypeRef,
    val: &Json,
) -> Result<(), DoorError> {
    match ty {
        TypeRef::Unit => Ok(()),
        TypeRef::Bool => field.require(val.as_bool(), "expected bool").map(|_| ()),
        TypeRef::Int { min, max } => {
            let n = field.require(val.as_i64(), "expected integer")?;
            field.range(n, *min, *max)
        }
        TypeRef::Float { min, max } => {
            let n = field.require(val.as_f64(), "expected finite number")?;
            if !n.is_finite() {
                return Err(field.invalid("must be finite"));
            }
            field.range(n, *min, *max)
        }
        TypeRef::Id { .. } => field
            .require(val.as_str(), "expected string identifier")
            .map(|_| ()),
        TypeRef::String { max_bytes } => {
            let s = field.require(val.as_str(), "expected string")?;
            field.byte_length("string", s.len(), *max_bytes)
        }
        TypeRef::Option { inner } => {
            if val.is_null() {
                Ok(())
            } else {
                validate_json_value_at(schema, index, field, inner, val)
            }
        }
        TypeRef::List { item, max_len } => {
            let arr = field.require(val.as_array(), "expected list")?;
            if let Some(limit) = max_len.filter(|&n| arr.len() > n as usize) {
                let len = arr.len();
                return Err(field.invalid(format!("list length {len} exceeds max_len {limit}")));
            }
            for elem in arr {
                validate_json_value_at(schema, index, field, item, elem)?;
            }
            Ok(())
        }
        TypeRef::Named { name } => {
            let enum_decl = match index {
                Some(idx) => idx.enums.get(name).map(|&i| &schema.enums[i]),
                None => schema.enums.iter().find(|e| e.name == *name),
            };
            if let Some(e) = enum_decl {
                let s = val
                    .as_str()
                    .ok_or_else(|| field.invalid(format!("expected enum {name} string")))?;
                if !e.members.iter().any(|m| m == s) {
                    return Err(field.invalid(format!("{s:?} is not a member of enum {name}")));
                }
                return Ok(());
            }
            let shape_decl = match index {
                Some(idx) => idx.shapes.get(name).map(|&i| &schema.shapes[i]),
                None => schema.shapes.iter().find(|s| s.name == *name),
            };
            if let Some(shape) = shape_decl {
                let obj = val
                    .as_object()
                    .ok_or_else(|| field.invalid(format!("expected object for shape {name}")))?;
                for f in &shape.fields {
                    let path = FieldPath::Nested(&field, &f.name);
                    validate_field(schema, index, path, f, obj.get(&f.name))?;
                }
            }
            Ok(())
        }
        TypeRef::Bytes { max_bytes } => {
            let check_length = |len| field.byte_length("byte", len, *max_bytes);
            match schema.kind {
                ModuleKind::AppLocal => {
                    let invalid = || field.invalid("expected canonical padded base64");
                    let bytes = val
                        .as_str()
                        .and_then(Base64Input::padded)
                        .ok_or_else(invalid)?;
                    check_length(bytes.decoded_len())?;
                    bytes.decode(|_| {}).ok_or_else(invalid)
                }
                ModuleKind::FirstParty => {
                    let bytes = field.require(val.as_array(), "expected byte array")?;
                    check_length(bytes.len())
                }
            }
        }
        TypeRef::Handle { .. } => field
            .require(val.as_u64(), "expected handle id")
            .map(|_| ()),
    }
}
