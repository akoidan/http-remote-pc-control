use aide::openapi::{MediaType, OpenApi, Response, SchemaObject};
use schemars::json_schema;
use serde_json::{Value, json};

use crate::routes;
use crate::valid::without_zero_fraction;

/// Everything about paths and types comes from the controllers and the DTOs.
pub fn openapi() -> Value {
    let mut api = OpenApi::default();
    let _: axum::Router<crate::Services> = routes().finish_api(&mut api);
    let mut api = serde_json::to_value(api).expect("OpenAPI is JSON");
    simplify(&mut api);
    for operation in operations(&mut api) {
        finish(operation);
    }
    json!({
        "openapi": "3.1.0",
        "paths": api["paths"],
        "info": {
            "title": "Http Remote PC Control API",
            "description": "API Documentation for remote controlling a PC via HTTP",
            "version": env!("CARGO_PKG_VERSION"),
            "contact": {},
        },
        "tags": [],
        "servers": [{
            "url": "https://{host}:{port}",
            "description": "Custom Server",
            "variables": {
                "host": {"default": "localhost", "description": "The host address of the server"},
                "port": {"default": "5525", "description": "The port the server is running on"},
            },
        }],
        "components": {
            "securitySchemes": {
                "clientCertAuth": {
                    "type": "mutualTLS",
                    "description": "Client certificate authentication required for secure API communication. It can be self-signed, its public key has to be in the `allowed` folder",
                },
            },
            "schemas": api["components"]["schemas"],
        },
        "security": [{"clientCertAuth": []}],
    })
}

/// An answer that isn't JSON, with all types it can have.
pub fn file_response(types: &[&str]) -> Response {
    let json_schema = json_schema!({"type": "string", "format": "binary"});
    let schema = SchemaObject { json_schema, external_docs: None, example: None };
    let media = MediaType { schema: Some(schema), ..Default::default() };
    let content = types.iter().map(|name| ((*name).to_owned(), media.clone())).collect();
    Response { content, ..Default::default() }
}

fn operations(api: &mut Value) -> impl Iterator<Item = &mut Value> {
    let paths = api["paths"].as_object_mut().into_iter().flat_map(|paths| paths.values_mut());
    paths.filter_map(Value::as_object_mut).flat_map(|methods| methods.values_mut())
}

fn finish(operation: &mut Value) {
    let body = operation["responses"]
        .as_object()
        .and_then(|responses| responses.values().find_map(|response| response.get("content")).cloned());
    operation["responses"] = match body {
        Some(content) => json!({"default": {"description": "", "content": content}}),
        None => json!({"204": {"description": ""}}),
    };
    if let Some(body) = operation.get_mut("requestBody").and_then(Value::as_object_mut) {
        body.remove("description");
    }
    let mut parameters = operation["parameters"].as_array().cloned().unwrap_or_default();
    for parameter in parameters.iter_mut().filter_map(Value::as_object_mut) {
        parameter.remove("style");
        if let Some(schema) = parameter.get_mut("schema").and_then(Value::as_object_mut) {
            schema.remove("description");
        }
    }
    parameters.push(json!({
        "name": "x-request-id",
        "in": "header",
        "description": "Unique request identifier for tracking",
        "required": false,
        "schema": {"type": "string"},
    }));
    operation["parameters"] = parameters.into();
}

/// Removes what only Rust knows: sizes of numbers, and "or null" of optional fields.
fn simplify(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            if let Some(Value::Array(variants)) = fields.get("anyOf")
                && let Some(Value::Object(variant)) = variants.iter().find(|variant| variant["type"] != "null").cloned()
            {
                fields.remove("anyOf");
                for (name, value) in variant {
                    fields.entry(name).or_insert(value);
                }
            }
            if let Some(Value::Array(types)) = fields.get("type") {
                let first = types[0].clone();
                fields.insert("type".to_owned(), first);
            }
            if let Some(Value::Array(values)) = fields.get_mut("enum") {
                values.retain(|value| !value.is_null());
            }
            // ids and times
            if fields.get("format").is_some_and(|format| format == "int64") {
                fields.insert("type".to_owned(), "number".into());
            }
            if fields.get("format").is_some_and(|format| format.is_string() && format != "binary") {
                fields.remove("format");
            }
            fields.values_mut().for_each(simplify);
        }
        Value::Array(items) => items.iter_mut().for_each(simplify),
        Value::Number(number) => *number = without_zero_fraction(number),
        _ => {}
    }
}
