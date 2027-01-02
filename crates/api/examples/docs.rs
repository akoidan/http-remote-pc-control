//! Writes `openapi/openapi.json` and `docs/API.md`: `cargo run -p api --example docs`

use std::fmt::Write;
use std::fs;

use serde_json::Value;

fn main() -> std::io::Result<()> {
    let api = api::openapi();
    fs::write("openapi/openapi.json", format!("{api:#}\n"))?;
    fs::write("docs/API.md", markdown(&api))
}

fn markdown(api: &Value) -> String {
    let mut out = String::from(
        "<!-- Generated from the Rust code by `cargo run -p api --example docs`, don't edit it. -->\n# HTTP API\n\n\
         Every request needs a client certificate with a paired key, only `/connect` is open to everybody. Any request can have an `x-request-id` header, the logs show it.\n\n\
         Errors look like `{\"message\": \"...\", \"error\": \"Bad Request\", \"statusCode\": 400}`. For wrong input \
         `message` is a list.\n",
    );
    let mut tag = "";
    for (path, methods) in fields(&api["paths"]) {
        for (method, operation) in fields(methods) {
            if tag != text(&operation["tags"][0]) {
                tag = text(&operation["tags"][0]);
                let _ = write!(out, "\n## {tag}\n");
            }
            let _ = write!(out, "\n### {} {path}\n{}\n", method.to_uppercase(), text(&operation["summary"]));
            let parameters = operation["parameters"].as_array().into_iter().flatten();
            let parameters: Vec<_> = parameters.filter(|parameter| parameter["in"] != "header").collect();
            if !parameters.is_empty() {
                out += "\n| Parameter | Type | Description |\n|---|---|---|\n";
            }
            for parameter in parameters {
                let (name, description) = (text(&parameter["name"]), text(&parameter["description"]));
                let _ = writeln!(out, "| `{name}` | {} | {description} |", kind(&parameter["schema"], name));
            }
            if let Some(body) = operation.get("requestBody") {
                for (media, content) in fields(&body["content"]) {
                    let title = if media == "application/json" { "Body" } else { "Body (multipart/form-data)" };
                    schema(&mut out, api, title, &content["schema"]);
                    let headers = fields(&content["encoding"]).flat_map(|(_, part)| fields(&part["headers"]));
                    for (i, (name, header)) in headers.enumerate() {
                        if i == 0 {
                            out += "\n**Headers of each file:**\n\n| Header | Type | Description |\n|---|---|---|\n";
                        }
                        let description = text(&header["description"]);
                        let _ = writeln!(out, "| `{name}` | {} | {description} |", kind(&header["schema"], name));
                    }
                }
            }
            let answers = ["default", "200", "201"].iter().filter_map(|status| operation["responses"].get(status));
            let answers: Vec<_> = answers.flat_map(|answer| fields(&answer["content"])).collect();
            if let Some((_, content)) = answers.iter().find(|(media, _)| *media == "application/json") {
                schema(&mut out, api, "Answer", &content["schema"]);
            } else if !answers.is_empty() {
                let types: Vec<_> = answers.iter().map(|(media, _)| format!("`{media}`")).collect();
                let _ = write!(out, "\n**Answer:** {}\n", types.join(" or "));
            }
        }
    }
    values(&mut out, api, "Keys", "KeyPressRequestDto", "/properties/keys/items/enum");
    values(&mut out, api, "Layouts", "SetKeyboardLayoutRequestDto", "/properties/layout/enum");
    out
}

fn schema(out: &mut String, api: &Value, title: &str, schema: &Value) {
    let reference = |schema: &Value| schema["$ref"].as_str()?.rsplit('/').next().map(str::to_owned);
    let Some(name) = reference(schema).or_else(|| reference(&schema["items"])) else {
        let _ = write!(out, "\n**{title}:** {}\n", kind(schema, ""));
        return;
    };
    let list = if schema["type"] == "array" { " list of" } else { "" };
    let _ = write!(out, "\n**{title}:**{list}\n\n| Field | Type | Default | Description |\n|---|---|---|---|\n");
    rows(out, "", &api["components"]["schemas"][&name]);
}

fn rows(out: &mut String, prefix: &str, schema: &Value) {
    let required = schema["required"].as_array().map(Vec::as_slice).unwrap_or_default();
    for (name, field) in fields(&schema["properties"]) {
        let default = match field.get("default") {
            Some(default) => format!("`{default}`"),
            None if required.iter().any(|required| required == name) => "required".to_owned(),
            None => String::new(),
        };
        let description = text(&field["description"]);
        let _ = writeln!(out, "| `{prefix}{name}` | {} | {default} | {description} |", kind(field, name));
        rows(out, &format!("{prefix}{name}."), field);
    }
}

/// `number, 5..200`
fn kind(schema: &Value, name: &str) -> String {
    if let Some(values) = schema["enum"].as_array() {
        return match name {
            "keys" | "holdKeys" => "[key](#keys)".to_owned(),
            "layout" => "[layout](#layouts)".to_owned(),
            _ => values.iter().map(|value| format!("`{}`", text(value))).collect::<Vec<_>>().join(", "),
        };
    }
    let mut kind = match text(&schema["type"]) {
        "array" => format!("list of {}", kind(&schema["items"], name)),
        _ if schema["format"] == "binary" => "file".to_owned(),
        kind => kind.to_owned(),
    };
    let limits = match (schema.get("minimum"), schema.get("maximum")) {
        (Some(min), Some(max)) => format!(", {min}..{max}"),
        (Some(min), None) => format!(", at least {min}"),
        _ => String::new(),
    };
    kind += &limits;
    if let Some(pattern) = schema["pattern"].as_str() {
        let _ = write!(kind, ", `{pattern}`");
    }
    if let Some(min) = schema.get("minItems") {
        let _ = write!(kind, ", at least {min}");
    }
    kind
}

fn values(out: &mut String, api: &Value, title: &str, schema: &str, path: &str) {
    let values = api["components"]["schemas"][schema].pointer(path).and_then(Value::as_array);
    let values: Vec<_> = values.into_iter().flatten().map(text).collect();
    // one of them is the character that marks code
    let code = |value: &str| if value == "`" { "`` ` ``".to_owned() } else { format!("`{value}`") };
    let list = values.into_iter().map(code).collect::<Vec<_>>().join(" ");
    let _ = write!(out, "\n## {title}\n{list}\n");
}

fn fields(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
