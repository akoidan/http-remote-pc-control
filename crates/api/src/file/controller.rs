use aide::OperationInput;
use aide::axum::ApiRouter;
use aide::axum::routing::post_with;
use aide::generate::GenContext;
use aide::openapi::{
    Encoding, Header, HeaderStyle, MediaType, Operation, ParameterSchemaOrContent, ReferenceOr, RequestBody,
    SchemaObject,
};
use axum::Json;
use axum::extract::{DefaultBodyLimit, FromRef, FromRequest, Multipart, Request, State};
use axum::http::StatusCode;
use schemars::JsonSchema;
use serde_json::Value;

use crate::error::ApiError;
use crate::file::dto::{UploadFileHeaders, UploadFilesQuery, UploadFilesRequest, UploadedFile};
use crate::file::service::FileService;
use crate::valid::ValidQuery;

pub fn routes<S: Clone + Send + Sync + 'static>() -> ApiRouter<S>
where
    FileService: FromRef<S>,
{
    ApiRouter::new()
        .api_route(
            "/file",
            post_with(upload_files, |o| {
                o.id("FileController_uploadFiles")
                    .tag("File")
                    .summary("Saves files on this PC. If one fails, the ones before it are kept")
                    .response::<201, Json<Vec<UploadedFile>>>()
            }),
        )
        // files can have any size
        .layer(DefaultBodyLimit::disable())
}

async fn upload_files(
    State(file): State<FileService>,
    ValidQuery(query): ValidQuery<UploadFilesQuery>,
    Files(files): Files,
) -> Result<(StatusCode, Json<Vec<UploadedFile>>), ApiError> {
    Ok((StatusCode::CREATED, Json(file.upload_files(query, files).await?)))
}

struct Files(Multipart);

impl<S: Send + Sync> FromRequest<S> for Files {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        let files = Multipart::from_request(request, state).await;
        files.map(Self).map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, e.body_text()))
    }
}

impl OperationInput for Files {
    fn operation_input(ctx: &mut GenContext, operation: &mut Operation) {
        let json_schema = ctx.schema.subschema_for::<UploadFilesRequest>();
        let schema = SchemaObject { json_schema, external_docs: None, example: None };
        let encoding = Encoding {
            content_type: Some("application/octet-stream".to_owned()),
            headers: part_headers(ctx),
            ..Default::default()
        };
        let encoding = [("files".to_owned(), encoding)].into_iter().collect();
        let media = MediaType { schema: Some(schema), encoding, ..Default::default() };
        operation.request_body = Some(ReferenceOr::Item(RequestBody {
            content: [("multipart/form-data".to_owned(), media)].into_iter().collect(),
            required: true,
            ..Default::default()
        }));
    }
}

/// From the fields of `UploadFileHeaders`.
fn part_headers<C: FromIterator<(String, ReferenceOr<Header>)>>(ctx: &mut GenContext) -> C {
    let schema = UploadFileHeaders::json_schema(&mut ctx.schema);
    let fields = schema.get("properties").and_then(Value::as_object).cloned().unwrap_or_default();
    let header = |(name, mut field): (String, Value)| {
        let description = field.as_object_mut().and_then(|field| field.remove("description"));
        let json_schema = field.try_into().expect("a field has a schema");
        let schema = SchemaObject { json_schema, external_docs: None, example: None };
        let header = Header {
            description: description.and_then(|text| text.as_str().map(str::to_owned)),
            style: HeaderStyle::Simple,
            required: false,
            deprecated: None,
            format: ParameterSchemaOrContent::Schema(schema),
            example: None,
            examples: Default::default(),
            extensions: Default::default(),
        };
        (name, ReferenceOr::Item(header))
    };
    fields.into_iter().map(header).collect()
}
