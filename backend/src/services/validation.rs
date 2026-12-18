use crate::error::{bad, Result};

pub fn name(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 128 {
        return Err(bad("名称不能为空或超过 128 字符"));
    }
    Ok(trimmed.to_owned())
}

pub(super) fn amount(value: Option<f64>) -> Result<Option<String>> {
    if value.is_some_and(|number| !(0.0..1e12).contains(&number)) {
        return Err(bad("额度无效"));
    }
    Ok(value.map(|number| number.to_string()))
}
