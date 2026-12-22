//! Both compact array forms become ordinary constant values. Check the size
//! *before* expansion, including products hidden behind named struct fields.
use std::collections::HashMap;

use super::constants::MAX_CONSTANT_AGGREGATE_DEPTH;
use crate::ast::{ArraySeed, ConstantValue, StructDecl, ValueType};

const MAX_VALUES: usize = 65_536;

impl ArraySeed {
    pub(super) fn validate(
        &self,
        ty: &ValueType,
        structs: &HashMap<String, StructDecl>,
    ) -> Result<(), String> {
        let Some((element, length)) = ty.resolved_array() else {
            return Err(format!(
                "array literal requires an array type, found `{}`",
                ty.name()
            ));
        };
        if let Self::Text(s) = self {
            if *element != ValueType::I32 {
                return Err("quoted literal requires an `i32` array".into());
            }
            let count = s.chars().count();
            if count > length {
                return Err(format!(
                    "quoted literal has {count} characters, exceeding array length {length}"
                ));
            }
        }
        let mut budget = MAX_VALUES;
        // The array at the root counts toward depth, even though its shape
        // contributes no expanded elements to the budget.
        check_size(element, length, 2, structs, &mut budget)
    }

    pub(crate) fn value(
        &self,
        ty: &ValueType,
        structs: &HashMap<String, StructDecl>,
    ) -> Result<ConstantValue, String> {
        self.validate(ty, structs)?;
        let mut value = zero(ty, structs);
        if let (Self::Text(s), ConstantValue::Array { elements, .. }) = (self, &mut value) {
            for (slot, c) in elements.iter_mut().zip(s.chars()) {
                *slot = ConstantValue::I32(c as i32);
            }
        }
        Ok(value)
    }
}

fn check_size(
    ty: &ValueType,
    count: usize,
    depth: usize,
    structs: &HashMap<String, StructDecl>,
    budget: &mut usize,
) -> Result<(), String> {
    if depth > MAX_CONSTANT_AGGREGATE_DEPTH
        && matches!(ty, ValueType::Array { .. } | ValueType::Struct(_))
    {
        return Err(format!(
            "resolved constant aggregate nesting exceeds limit of {MAX_CONSTANT_AGGREGATE_DEPTH}"
        ));
    }
    *budget = budget
        .checked_sub(count)
        .ok_or_else(|| format!("compact array literal exceeds limit of {MAX_VALUES} values"))?;
    if let Some((element, length)) = ty.resolved_array() {
        check_size(
            element,
            count.saturating_mul(length),
            depth + 1,
            structs,
            budget,
        )?;
    } else if let ValueType::Struct(name) = ty {
        let decl = structs
            .get(name)
            .ok_or_else(|| format!("unknown struct type `{name}`"))?;
        for field in &decl.fields {
            check_size(&field.ty, count, depth + 1, structs, budget)?;
        }
    } else if matches!(ty, ValueType::Array { .. }) {
        return Err("unresolved array length".into());
    }
    Ok(())
}

fn zero(ty: &ValueType, structs: &HashMap<String, StructDecl>) -> ConstantValue {
    match ty {
        ValueType::Bool => ConstantValue::Bool(false),
        ValueType::I32 => ConstantValue::I32(0),
        ValueType::Vector(n) => ConstantValue::Vector(vec![0.0; *n]),
        ValueType::F32 => ConstantValue::F32(0.0),
        ValueType::Struct(name) => ConstantValue::Struct {
            name: name.clone(),
            fields: structs[name]
                .fields
                .iter()
                .map(|f| (f.name.clone(), zero(&f.ty, structs)))
                .collect(),
        },
        ValueType::Array { .. } => {
            let (element, length) = ty.resolved_array().expect("checked array shape");
            ConstantValue::Array {
                element_type: Box::new(element.clone()),
                elements: vec![zero(element, structs); length],
            }
        }
    }
}
