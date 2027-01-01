use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, ensure};
use axum::extract::Multipart;
use axum::extract::multipart::Field;
use garde::Validate;
use serde_json::Value;
use tokio::io::AsyncWriteExt;

use crate::error::ApiError;
use crate::file::dto::{UploadFileHeaders, UploadFilesQuery, UploadedFile};
use crate::run::run;

const LONGEST_SKIP: Duration = Duration::from_secs(5);

/// Reads the rest after an error. Otherwise the connection closes while the client still sends, and it may never see
/// the answer.
async fn skip(mut files: Multipart) {
    while let Ok(Some(_)) = files.next_field().await {}
}

#[derive(Clone)]
pub struct FileService {
    downloads: Option<PathBuf>,
}

impl FileService {
    pub fn new(downloads: Option<PathBuf>) -> Self {
        Self { downloads }
    }

    pub async fn upload_files(
        &self,
        query: UploadFilesQuery,
        mut files: Multipart,
    ) -> Result<Vec<UploadedFile>, ApiError> {
        run("uploadFiles", (&query,), async {
            let result = self.save_all(&mut files, query.overwrite).await;
            if result.is_err() {
                tokio::spawn(tokio::time::timeout(LONGEST_SKIP, skip(files)));
            }
            result
        })
        .await
    }

    async fn save_all(&self, files: &mut Multipart, overwrite: bool) -> Result<Vec<UploadedFile>> {
        let mut saved = Vec::new();
        while let Some(file) = files.next_field().await.map_err(|e| anyhow!(e.body_text()))? {
            let name = file.file_name().context("one of the parts has no file name")?.to_owned();
            saved.push(self.save(file, &name, overwrite).await.with_context(|| format!("{name} failed"))?);
        }
        ensure!(!saved.is_empty(), "there are no files in the request");
        Ok(saved)
    }

    async fn save(&self, mut data: Field<'_>, name: &str, overwrite: bool) -> Result<UploadedFile> {
        let headers = read_headers(&data)?;
        let path = self.full_path(name)?;
        let text = path.to_string_lossy().into_owned();
        if is_folder(name) {
            while let Some(chunk) = data.chunk().await.map_err(|e| anyhow!(e.body_text()))? {
                ensure!(chunk.is_empty(), "it ends with / like a folder, but has content");
            }
            blocking(move || create_folder(&path, &headers)).await?;
            return Ok(UploadedFile { path: text, size: 0 });
        }
        let (unfinished, file) = blocking({
            let path = path.clone();
            move || create_file(&path, &headers, overwrite)
        })
        .await?;
        // the file gets its name only when it's complete
        let result = match receive(data, file).await {
            Ok((file, size)) => {
                let unfinished = unfinished.clone();
                blocking(move || finish_file(file, &unfinished, &path)).await.map(|()| size)
            }
            Err(e) => Err(e),
        };
        if result.is_err() {
            let _ = blocking(move || Ok(fs::remove_file(unfinished)?)).await;
        }
        Ok(UploadedFile { path: text, size: result? })
    }

    /// Paths like `maps/a.txt` are in the Downloads folder.
    fn full_path(&self, name: &str) -> Result<PathBuf> {
        const WRONG: &str = "wrong path, it must be like C:/games/a.txt, /home/me/a.txt or maps/a.txt, without ..";
        let path = Path::new(name);
        let is_wrong = |part: Component| match part {
            Component::ParentDir => true,
            // `a.txt:b` is hidden data of `a.txt` on Windows
            Component::Normal(name) => cfg!(windows) && name.to_string_lossy().contains(':'),
            _ => false,
        };
        ensure!(!path.components().any(is_wrong), WRONG);
        if path.is_absolute() {
            return Ok(path.components().collect());
        }
        // on Linux it would become a folder with the name C:
        let has_disk = matches!(name.as_bytes(), [disk, b':', ..] if disk.is_ascii_alphabetic());
        let mut parts = path.components().filter(|part| *part != Component::CurDir).peekable();
        ensure!(!has_disk && parts.peek().is_some(), WRONG);
        let downloads = self.downloads.as_ref().context("there is no Downloads folder, use a full path")?;
        // `/a.txt` isn't a full path on Windows
        ensure!(!path.has_root(), WRONG);
        Ok(downloads.components().chain(parts).collect())
    }
}

fn is_folder(name: &str) -> bool {
    name.ends_with(['/', std::path::MAIN_SEPARATOR])
}

fn read_headers(data: &Field<'_>) -> Result<UploadFileHeaders> {
    let mut values = serde_json::Map::new();
    for (name, value) in data.headers() {
        values.insert(name.to_string(), String::from_utf8_lossy(value.as_bytes()).into());
    }
    let headers: UploadFileHeaders = serde_json::from_value(Value::Object(values))?;
    headers.validate().map_err(|report| anyhow!("wrong header x-file-{}", report.to_string().trim()))?;
    ensure!(headers.mode.is_none() || cfg!(unix), "x-file-mode is only for Linux and macOS");
    Ok(headers)
}

/// Disks can be slow. Everything that touches them runs on other threads, so key presses don't wait.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work).await?
}

/// `tokio` writes on other threads by itself.
async fn receive(mut data: Field<'_>, file: File) -> Result<(File, i64)> {
    let mut file = tokio::fs::File::from_std(file);
    let mut size = 0;
    while let Some(chunk) = data.chunk().await.map_err(|e| anyhow!(e.body_text()))? {
        file.write_all(&chunk).await?;
        size += chunk.len() as i64;
    }
    file.flush().await?;
    Ok((file.into_std().await, size))
}

/// Under a temporary name, but already with the right owner and permissions.
fn create_file(path: &Path, headers: &UploadFileHeaders, overwrite: bool) -> Result<(PathBuf, File)> {
    ensure!(overwrite || !path.try_exists()?, "it already exists, use overwrite=true to replace it");
    let folder = path.parent().context("it has no folder")?;
    create_folders(folder, headers)?;
    let unfinished = folder.join(format!(".{:08x}.part", rand::random::<u32>()));
    let file = File::create_new(&unfinished)?;
    if let Err(e) = apply(&unfinished, headers) {
        drop(file);
        fs::remove_file(&unfinished)?;
        return Err(e);
    }
    Ok((unfinished, file))
}

fn finish_file(file: File, unfinished: &Path, path: &Path) -> Result<()> {
    // Windows doesn't rename open files, and closing is slow if an antivirus checks the file
    drop(file);
    Ok(fs::rename(unfinished, path)?)
}

fn create_folder(path: &Path, headers: &UploadFileHeaders) -> Result<()> {
    create_folders(path, headers)?;
    apply(path, headers)
}

/// New ones get the same owner as the file.
fn create_folders(folder: &Path, headers: &UploadFileHeaders) -> Result<()> {
    let new: Vec<&Path> = folder.ancestors().take_while(|folder| !folder.exists()).collect();
    fs::create_dir_all(folder).with_context(|| format!("can't create the folder {}", folder.display()))?;
    if let Some(user) = &headers.user {
        for folder in new {
            native::set_file_owner(folder, user)?;
        }
    }
    Ok(())
}

fn apply(path: &Path, headers: &UploadFileHeaders) -> Result<()> {
    // the owner first, changing it can reset permissions
    if let Some(user) = &headers.user {
        native::set_file_owner(path, user)?;
    }
    if let Some(mode) = &headers.mode {
        native::set_file_mode(path, u32::from_str_radix(mode, 8)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use serde_json::Value;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::file::controller::routes;
    use crate::request::with_logs;

    /// A file name can be followed by headers.
    async fn upload(query: &str, files: &[(String, &[u8])], end: &str) -> (u16, Value) {
        upload_to(Path::new("no downloads"), query, files, end).await
    }

    async fn upload_to(downloads: &Path, query: &str, files: &[(String, &[u8])], end: &str) -> (u16, Value) {
        let mut body = Vec::new();
        for (path, data) in files {
            let (path, headers) = path.split_once('|').unwrap_or((path, ""));
            let disposition = format!("Content-Disposition: form-data; name=\"files\"; filename=\"{path}\"");
            let head = format!("--X\r\n{disposition}\r\n{headers}\r\n");
            body.extend_from_slice(head.as_bytes());
            body.extend_from_slice(data);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(end.as_bytes());
        let request = Request::post(format!("/file{query}"))
            .header("content-type", "multipart/form-data; boundary=X")
            .body(Body::from(body))
            .unwrap();
        let router: Router<FileService> = routes().into();
        let response =
            with_logs(router.with_state(FileService::new(Some(downloads.to_owned())))).oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    fn path(folder: &TempDir, name: &str) -> String {
        folder.path().join(name).to_str().unwrap().to_owned()
    }

    #[tokio::test]
    async fn saves_files_and_creates_their_folders() {
        let temp = TempDir::new().unwrap();
        // larger than any limit of a JSON body
        let large: Vec<u8> = (0..5_000_000_u32).map(|i| (i % 251) as u8).collect();
        // with \ on Windows
        let native = path(&temp, "new").replace('/', std::path::MAIN_SEPARATOR_STR);
        let slashes = path(&temp, "maps/big town/ї b.bin").replace('\\', "/");
        let saved = |path: &str| Value::from(path.replace('/', std::path::MAIN_SEPARATOR_STR));
        let files = [(native.clone(), b"one".as_slice()), (slashes.clone(), &large), (path(&temp, "maps/empty"), b"")];
        let (status, answer) = upload("", &files, "--X--\r\n").await;
        assert_eq!(status, 201, "{answer}");
        assert_eq!(std::fs::read(&native).unwrap(), b"one");
        assert_eq!(std::fs::read(&slashes).unwrap(), large);
        assert_eq!(std::fs::read(path(&temp, "maps/empty")).unwrap(), b"");
        assert_eq!((&answer[0]["path"], &answer[0]["size"]), (&native.into(), &3.into()));
        assert_eq!((&answer[1]["path"], &answer[1]["size"]), (&saved(&slashes), &5_000_000.into()));
        // nothing unfinished
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 2);
    }

    #[tokio::test]
    async fn replaces_files_only_if_asked() {
        let temp = TempDir::new().unwrap();
        let file = path(&temp, "a.txt");
        std::fs::write(&file, "old").unwrap();
        let files = [(file.clone(), b"new".as_slice())];
        let (status, answer) = upload("", &files, "--X--\r\n").await;
        assert_eq!(status, 400);
        assert!(answer["message"].as_str().unwrap().contains("a.txt failed: it already exists"), "{answer}");
        assert_eq!(std::fs::read(&file).unwrap(), b"old");
        assert_eq!(upload("?overwrite=true", &files, "--X--\r\n").await.0, 201);
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
    }

    #[tokio::test]
    async fn paths_cant_leave_their_folder() {
        let temp = TempDir::new().unwrap();
        let mut wrong = ["", ".", "./", "../a", "x/../../a", "C:a"].map(str::to_owned).to_vec();
        wrong.extend(["x/../a", ".."].map(|name| path(&temp, name)));
        if cfg!(windows) {
            wrong.extend(["/a".to_owned(), "a:b".to_owned(), path(&temp, "a:b")]);
        } else {
            wrong.extend(["C:/a", "C:\\a"].map(str::to_owned));
        }
        for name in wrong {
            let (status, answer) = upload_to(temp.path(), "", &[(name.clone(), b"1")], "--X--\r\n").await;
            assert_eq!(status, 400, "{name}");
            assert!(answer["message"].as_str().unwrap().contains("wrong path"), "{answer}");
        }
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn a_broken_upload_leaves_no_file() {
        let temp = TempDir::new().unwrap();
        // the connection was closed in the middle of the second file
        let files = [(path(&temp, "a.txt"), b"1".as_slice()), (path(&temp, "b.txt"), b"2")];
        assert_eq!(upload("", &files, "").await.0, 400);
        let left: Vec<_> = std::fs::read_dir(temp.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(left, ["a.txt"]);
        let (status, answer) = upload("", &[], "--X--\r\n").await;
        assert_eq!(status, 400);
        assert!(answer["message"].as_str().unwrap().contains("there are no files"), "{answer}");
    }

    #[tokio::test]
    async fn other_paths_are_in_downloads() {
        let temp = TempDir::new().unwrap();
        let downloads = temp.path().join("Downloads");
        let names = ["a.txt", "./maps/town/b.txt", "empty/folder/", "empty/folder/"];
        let files = names.map(|name| (name.to_owned(), if name.ends_with('/') { b"".as_slice() } else { b"1" }));
        let (status, answer) = upload_to(&downloads, "", &files, "--X--\r\n").await;
        assert_eq!(status, 201, "{answer}");
        assert!(downloads.join("a.txt").is_file() && downloads.join("maps/town/b.txt").is_file());
        assert_eq!(std::fs::read_dir(downloads.join("empty/folder")).unwrap().count(), 0);
        let expected: PathBuf = downloads.join("maps").join("town").join("b.txt");
        assert_eq!(answer[1]["path"], expected.to_str().unwrap());
        let (status, answer) = upload_to(&downloads, "", &[("x/".to_owned(), b"1")], "--X--\r\n").await;
        assert!(status == 400 && answer["message"].as_str().unwrap().contains("has content"), "{answer}");
    }

    #[tokio::test]
    async fn permissions_and_owner() {
        let temp = TempDir::new().unwrap();
        let file = path(&temp, "folder/run.sh");
        let send = async |headers: &str| {
            let (status, answer) =
                upload("?overwrite=true", &[(format!("{file}|{headers}\r\n"), b"1")], "--X--\r\n").await;
            (status, answer["message"].as_str().unwrap_or_default().to_owned())
        };
        let me = std::process::Command::new("whoami").output().unwrap().stdout;
        let me = String::from_utf8_lossy(&me).trim().to_owned();
        assert_eq!(send(&format!("X-File-User: {me}")).await, (201, String::new()));
        let (status, message) = send("X-File-User: nobody-with-this-name").await;
        assert!(status == 400 && message.contains("There is no user nobody-with-this-name"), "{message}");
        let (status, message) = send("X-File-Mode: 999").await;
        assert!(status == 400 && message.contains("wrong header x-file-mode"), "{message}");
        let (status, message) = send("X-File-Mode: 755").await;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!((status, message), (201, String::new()));
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o7777, 0o755);
        }
        #[cfg(windows)]
        assert!(status == 400 && message.contains("only for Linux"), "{message}");
        // nothing unfinished
        assert_eq!(std::fs::read_dir(path(&temp, "folder")).unwrap().count(), 1);
    }
}
