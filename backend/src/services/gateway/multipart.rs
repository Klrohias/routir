use crate::error::{bad, Result};
use axum::body::Bytes;
use axum::http::{header, HeaderMap};
use serde_json::{json, Value as Data};

pub(super) struct EditForm {
    pub(super) params: Data,
    pub(super) model: String,
    pub(super) boundary: String,
    pub(super) prompt: usize,
    pub(super) count: i64,
    pub(super) fields: Vec<(HeaderMap, Bytes, bool)>,
}

impl EditForm {
    pub(super) async fn parse(raw: Bytes, content_type: &str) -> Result<Self> {
        let invalid = || bad("图片编辑表单无效，请检查 model 和 multipart 边界");
        let boundary = multer::parse_boundary(content_type).map_err(|_| invalid())?;
        if boundary.is_empty() || boundary.len() > 128 {
            return Err(invalid());
        }
        let mut reader = multer::Multipart::new(
            futures_util::stream::once(async move { Ok::<_, std::io::Error>(raw) }),
            boundary.clone(),
        );
        let mut form = Self {
            params: json!({}),
            model: String::new(),
            boundary,
            prompt: 0,
            count: 1,
            fields: vec![],
        };
        while let Some(field) = reader.next_field().await.map_err(|_| invalid())? {
            if form.fields.len() >= 128 {
                return Err(invalid());
            }
            let headers = field.headers().clone();
            let name = field.name().ok_or_else(invalid)?.to_owned();
            let data = field.bytes().await.map_err(|_| invalid())?;
            if !matches!(name.as_str(), "image" | "image[]" | "mask") && data.len() <= 4096 {
                if let Ok(text) = std::str::from_utf8(&data) {
                    form.params[&name] = json!(text)
                }
            }
            if name == "model" {
                if !form.model.is_empty() || data.is_empty() || data.len() > 255 {
                    return Err(invalid());
                }
                form.model = std::str::from_utf8(&data)
                    .map_err(|_| invalid())?
                    .to_owned();
            }
            if name == "n" {
                form.count = std::str::from_utf8(&data)
                    .ok()
                    .and_then(|text| text.parse().ok())
                    .ok_or_else(invalid)?;
            }
            if name == "n" {
                form.params["n"] = json!(form.count)
            }
            if name == "prompt" {
                form.prompt = data.len()
            }
            form.fields.push((headers, data, name == "model"));
        }
        Ok(form)
    }
    pub(super) fn encode(self, model: &str) -> Result<Bytes> {
        if model.contains(['\r', '\n']) {
            return Err(bad("映射模型名无效"));
        }
        let mut output = Vec::new();
        for (headers, data, is_model) in self.fields {
            output.extend_from_slice(format!("--{}\r\n", self.boundary).as_bytes());
            for (name, value) in &headers {
                if name == header::CONTENT_LENGTH {
                    continue;
                }
                output.extend_from_slice(name.as_str().as_bytes());
                output.extend_from_slice(b": ");
                output.extend_from_slice(value.as_bytes());
                output.extend_from_slice(b"\r\n");
            }
            output.extend_from_slice(b"\r\n");
            output.extend_from_slice(if is_model { model.as_bytes() } else { &data });
            output.extend_from_slice(b"\r\n");
        }
        output.extend_from_slice(format!("--{}--\r\n", self.boundary).as_bytes());
        Ok(output.into())
    }
}
