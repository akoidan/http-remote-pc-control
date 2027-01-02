use std::io;

use aide::axum::ApiRouter;
use aide::axum::routing::{get_with, post_with};
use aide::generate::GenContext;
use aide::openapi::{
    Encoding, Header, HeaderStyle, MediaType, Operation, ParameterSchemaOrContent, ReferenceOr, RequestBody,
    Response as Documented, SchemaObject,
};
use aide::{OperationInput, OperationOutput};
use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, FromRef, FromRequest, Multipart, Request, State};
use axum::http::StatusCode;
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use futures_util::{Stream, StreamExt, TryStreamExt, stream};
use schemars::JsonSchema;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_util::io::ReaderStream;
use tracing::error;

use crate::error::ApiError;
use crate::file::dto::{
    DownloadFileQuery, FileInfo, ListFilesQuery, UploadFileHeaders, UploadFilesQuery, UploadFilesRequest, UploadedFile,
};
use crate::file::service::{Download, FileInFolder, FileService};
use crate::openapi::file_response;
use crate::valid::ValidQuery;

const ANY_FILE: &str = "application/octet-stream";
const FILES: &str = "multipart/form-data";
const CHUNK: usize = 256 * 1024;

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
            })
            .get_with(download_file, |o| {
                o.id("FileController_downloadFile").tag("File").summary(
                    "Returns the content of a file. A folder is returned as multipart/form-data with all files in it, and \
                     also in its subfolders. Each part has a name like town/a.txt, for an empty folder it ends with /",
                )
            }),
        )
        .api_route(
            "/file/list",
            get_with(list_files, |o| {
                o.id("FileController_listFiles").tag("File").summary("Files and folders in a folder, sorted by name")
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

async fn download_file(
    State(file): State<FileService>,
    ValidQuery(query): ValidQuery<DownloadFileQuery>,
) -> Result<Download, ApiError> {
    file.download_file(query).await
}

async fn list_files(
    State(file): State<FileService>,
    ValidQuery(query): ValidQuery<ListFilesQuery>,
) -> Result<Json<Vec<FileInfo>>, ApiError> {
    file.list_files(query).await.map(Json)
}

/// Read while it's being sent, so it can be bigger than the memory.
impl IntoResponse for Download {
    fn into_response(self) -> Response {
        match self {
            Self::File { file, size } => {
                let headers = [(CONTENT_TYPE, ANY_FILE.to_owned()), (CONTENT_LENGTH, size.to_string())];
                // a log can grow meanwhile
                (headers, Body::from_stream(ReaderStream::with_capacity(file.take(size), CHUNK))).into_response()
            }
            Self::Folder(files) => {
                let boundary = format!("{:032x}", rand::random::<u128>());
                let headers = [(CONTENT_TYPE, format!("{FILES}; boundary={boundary}"))];
                (headers, Body::from_stream(parts(files, boundary))).into_response()
            }
        }
    }
}

/// An error closes the connection, so the client sees that something is missing.
fn parts(files: Vec<FileInFolder>, boundary: String) -> impl Stream<Item = io::Result<Bytes>> {
    let end = format!("--{boundary}--\r\n");
    let part = move |FileInFolder { name, path, size }| {
        let head = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{}\"\r\n\
             Content-Type: {ANY_FILE}\r\n\r\n",
            name.replace('\\', "\\\\").replace('"', "\\\"")
        );
        // opened only when its turn comes, there can be thousands
        let data = async move {
            let file: Box<dyn AsyncRead + Send + Unpin> = match &path {
                Some(path) => Box::new(tokio::fs::File::open(path).await?.take(size)),
                None => Box::new(tokio::io::empty()),
            };
            Ok::<_, io::Error>(ReaderStream::with_capacity(file, CHUNK))
        };
        let data = stream::once(data).try_flatten().inspect_err(move |e| error!("Unable to send {name}: {e}"));
        text(head).chain(data).chain(text("\r\n".to_owned()))
    };
    stream::iter(files).map(part).flatten().chain(text(end))
}

fn text(text: String) -> impl Stream<Item = io::Result<Bytes>> {
    stream::iter([Ok(Bytes::from(text))])
}

impl OperationOutput for Download {
    type Inner = Self;

    fn inferred_responses(_: &mut GenContext, _: &mut Operation) -> Vec<(Option<u16>, Documented)> {
        vec![(Some(200), file_response(&[ANY_FILE, FILES]))]
    }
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
        let encoding =
            Encoding { content_type: Some(ANY_FILE.to_owned()), headers: part_headers(ctx), ..Default::default() };
        let encoding = [("files".to_owned(), encoding)].into_iter().collect();
        let media = MediaType { schema: Some(schema), encoding, ..Default::default() };
        operation.request_body = Some(ReferenceOr::Item(RequestBody {
            content: [(FILES.to_owned(), media)].into_iter().collect(),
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
