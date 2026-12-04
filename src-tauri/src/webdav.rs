//! Manual ZIP snapshots to WebDAV. No restore/sync and no credentials in vaults.
use reqwest::{blocking::Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::State;
use url::Url;

static CONFIG_LOCK: Mutex<()> = Mutex::new(());
static BACKUP_LOCK: Mutex<()> = Mutex::new(());
const SERVICE: &str = "EasyMD.webdav";
type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WebDavConfig {
    pub endpoint: String,
    pub username: String,
    pub remote_dir: String,
    #[serde(skip_deserializing)]
    pub has_password: bool,
}
#[derive(Default, Serialize, Deserialize)]
struct Stored {
    config: WebDavConfig,
    secret_id: Option<String>,
}
#[derive(Serialize)]
pub struct TestResult {
    message: String,
}
#[derive(Serialize)]
pub struct BackupResult {
    filename: String,
    bytes: u64,
}
fn entry(id: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, id).map_err(|_| "credential_store".into())
}
fn secret(id: Option<&str>) -> Result<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    entry(id)?
        .get_password()
        .map(Some)
        .map_err(|_| "credential_store".into())
}
fn path(app: &tauri::AppHandle) -> PathBuf {
    crate::config::config_dir(app).join("webdav.json")
}
fn load(path: &Path) -> Result<Stored> {
    match std::fs::read(path) {
        Ok(data) => serde_json::from_slice(&data).map_err(|_| "config_read".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Stored::default()),
        Err(_) => Err("config_read".into()),
    }
}
fn validate(c: &WebDavConfig) -> Result<Url> {
    let mut u = Url::parse(c.endpoint.trim()).map_err(|_| "invalid_url")?;
    if !matches!(u.scheme(), "http" | "https")
        || u.host().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || c.username.len() > 4096
        || c.username.chars().any(char::is_control)
    {
        return Err("invalid_url".into());
    }
    if c.remote_dir.len() > 4096
        || c.remote_dir.contains('\\')
        || c.remote_dir.chars().any(char::is_control)
        || c.remote_dir.split('/').any(|p| p == "." || p == "..")
    {
        return Err("invalid_directory".into());
    }
    if !u.path().ends_with('/') {
        let p = format!("{}/", u.path());
        u.set_path(&p);
    }
    Ok(u)
}
fn save(path: &Path, mut config: WebDavConfig, password: Option<String>) -> Result<WebDavConfig> {
    validate(&config)?;
    config.endpoint = config.endpoint.trim().to_string();
    let previous = load(path)?;
    let mut id = previous.secret_id.clone();
    let mut fresh = None;
    if let Some(value) = password.as_ref() {
        if value.len() > 8192 {
            return Err("password_too_long".into());
        }
        if value.is_empty() {
            id = None;
        } else {
            let new_id = uuid::Uuid::new_v4().to_string();
            entry(&new_id)?
                .set_password(value)
                .map_err(|_| "credential_store")?;
            if !matches!(secret(Some(&new_id)), Ok(Some(ref stored)) if stored == value) {
                let _ = entry(&new_id)
                    .and_then(|e| e.delete_credential().map_err(|_| "credential_store".into()));
                return Err("credential_store".into());
            }
            fresh = Some(new_id.clone());
            id = Some(new_id);
        }
    }
    config.has_password = secret(id.as_deref())?.is_some();
    let persisted = (|| -> Result<()> {
        let dir = path.parent().ok_or("config_write")?;
        std::fs::create_dir_all(dir).map_err(|_| "config_write")?;
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|_| "config_write")?;
        serde_json::to_writer_pretty(
            &mut file,
            &Stored {
                config: config.clone(),
                secret_id: id.clone(),
            },
        )
        .map_err(|_| "config_write")?;
        file.as_file().sync_all().map_err(|_| "config_write")?;
        file.persist(path).map_err(|_| "config_write")?;
        Ok(())
    })();
    if persisted.is_err() {
        if let Some(fresh) = fresh {
            let _ = entry(&fresh)
                .and_then(|e| e.delete_credential().map_err(|_| "credential_store".into()));
        }
        return persisted.map(|_| config);
    }
    if previous.secret_id != id {
        if let Some(old) = previous.secret_id {
            let _ = entry(&old)
                .and_then(|e| e.delete_credential().map_err(|_| "credential_store".into()));
        }
    }
    Ok(config)
}
struct Dav {
    client: Client,
    config: WebDavConfig,
    password: Option<String>,
}
impl Dav {
    fn new(config: WebDavConfig, password: Option<String>) -> Result<Self> {
        validate(&config)?;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|_| "network")?;
        Ok(Self {
            client,
            config,
            password,
        })
    }
    fn request(&self, method: Method, url: Url) -> reqwest::blocking::RequestBuilder {
        self.client
            .request(method, url)
            .basic_auth(&self.config.username, self.password.as_deref())
    }
    fn directory(&self) -> Result<Url> {
        let mut url = validate(&self.config)?;
        for part in self.config.remote_dir.split('/').filter(|s| !s.is_empty()) {
            url.path_segments_mut()
                .map_err(|_| "invalid_url")?
                .pop_if_empty()
                .push(part)
                .push("");
            let status = self
                .request(Method::from_bytes(b"MKCOL").unwrap(), url.clone())
                .send()
                .map_err(|_| "network")?
                .status();
            if status == StatusCode::METHOD_NOT_ALLOWED {
                // 405 commonly means an existing collection. Verify rather than ignoring auth/method errors.
                let status = self
                    .request(Method::from_bytes(b"PROPFIND").unwrap(), url.clone())
                    .header("Depth", "0")
                    .send()
                    .map_err(|_| "network")?
                    .status();
                if !status.is_success() {
                    return Err(http_error(status));
                }
            } else if !status.is_success() {
                return Err(http_error(status));
            }
        }
        Ok(url)
    }
    fn put(&self, url: Url, file: std::fs::File) -> Result<()> {
        let status = self
            .request(Method::PUT, url)
            .header("Content-Type", "application/zip")
            .header("If-None-Match", "*")
            .body(file)
            .send()
            .map_err(|_| "network")?
            .status();
        if status.is_success() {
            Ok(())
        } else {
            Err(http_error(status))
        }
    }
}
fn http_error(status: StatusCode) -> String {
    match status.as_u16() {
        401 | 403 => "authentication".into(),
        301 | 302 | 303 | 307 | 308 => "redirect".into(),
        404 => "not_found".into(),
        507 => "remote_full".into(),
        _ => format!("http_{}", status.as_u16()),
    }
}
fn snapshot(root: &Path) -> Result<tempfile::NamedTempFile> {
    let root = root.canonicalize().map_err(|_| "archive_read")?;
    let mut output = tempfile::NamedTempFile::new().map_err(|_| "archive_write")?;
    {
        let mut zip = zip::ZipWriter::new(output.as_file_mut());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for item in walkdir::WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                e.depth() == 0
                    || (!e.file_type().is_symlink()
                        && !matches!(e.file_name().to_str(), Some(".git" | "node_modules")))
            })
        {
            let item = item.map_err(|_| "archive_read")?;
            if item.depth() == 0 || item.file_type().is_symlink() {
                continue;
            }
            let canonical = item.path().canonicalize().map_err(|_| "archive_read")?;
            if !canonical.starts_with(&root) {
                return Err("archive_read".into());
            }
            let rel = item
                .path()
                .strip_prefix(&root)
                .map_err(|_| "archive_read")?;
            // On Unix a backslash is a filename character, but ZIP consumers on Windows
            // treat it as a separator. Reject instead of producing ambiguous/traversing entries.
            if rel.components().any(|c| c.as_os_str().to_str().is_none_or(|s| s.contains('\\'))) {
                return Err("archive_read".into());
            }
            let name = rel.to_str().ok_or("archive_read")?.replace('\\', "/");
            if item.file_type().is_dir() {
                zip.add_directory(format!("{name}/"), options)
                    .map_err(|_| "archive_write")?;
            } else if item.file_type().is_file() {
                let mut f = std::fs::File::open(item.path()).map_err(|_| "archive_read")?;
                zip.start_file(name, options).map_err(|_| "archive_write")?;
                std::io::copy(&mut f, &mut zip).map_err(|_| "archive_read")?;
            }
        }
        zip.finish().map_err(|_| "archive_write")?;
    }
    output.flush().map_err(|_| "archive_write")?;
    Ok(output)
}
fn connection(app: &tauri::AppHandle) -> Result<Dav> {
    let _lock = CONFIG_LOCK.lock().map_err(|_| "config_read")?;
    let stored = load(&path(app))?;
    Dav::new(stored.config, secret(stored.secret_id.as_deref())?)
}
#[tauri::command]
pub async fn webdav_get_config(app: tauri::AppHandle) -> Result<WebDavConfig> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = CONFIG_LOCK.lock().map_err(|_| "config_read")?;
        let mut s = load(&path(&app))?;
        s.config.has_password = secret(s.secret_id.as_deref())?.is_some();
        Ok(s.config)
    })
    .await
    .map_err(|_| "task_failed")?
}
#[tauri::command]
pub async fn webdav_save_config(
    app: tauri::AppHandle,
    config: WebDavConfig,
    password: Option<String>,
) -> Result<WebDavConfig> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = CONFIG_LOCK.lock().map_err(|_| "config_write")?;
        save(&path(&app), config, password)
    })
    .await
    .map_err(|_| "task_failed")?
}
#[tauri::command]
pub async fn webdav_test(app: tauri::AppHandle) -> Result<TestResult> {
    tauri::async_runtime::spawn_blocking(move || {
        let dav = connection(&app)?;
        let mut url = dav.directory()?;
        url.path_segments_mut()
            .map_err(|_| "invalid_url")?
            .pop_if_empty()
            .push(&format!("EasyMD-test-{}.zip", uuid::Uuid::new_v4()));
        let mut file = tempfile::NamedTempFile::new().map_err(|_| "archive_write")?;
        // Empty but valid ZIP, so servers with content inspection accept the test.
        file.write_all(b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0")
            .map_err(|_| "archive_write")?;
        dav.put(url.clone(), file.reopen().map_err(|_| "archive_read")?)?;
        let status = dav
            .request(Method::DELETE, url)
            .send()
            .map_err(|_| "test_cleanup")?
            .status();
        if !status.is_success() {
            return Err("test_cleanup".into());
        }
        Ok(TestResult {
            message: "ok".into(),
        })
    })
    .await
    .map_err(|_| "task_failed")?
}
#[tauri::command]
pub async fn webdav_backup(
    app: tauri::AppHandle,
    state: State<'_, crate::state::AppState>,
    expected_root: String,
) -> Result<BackupResult> {
    let root = state
        .vault
        .lock()
        .map_err(|_| "no_vault")?
        .as_ref()
        .ok_or("no_vault")?
        .root
        .clone();
    if root != PathBuf::from(expected_root) { return Err("no_vault".into()); }
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = BACKUP_LOCK.try_lock().map_err(|_| "backup_busy")?;
        let dav = connection(&app)?;
        let file = snapshot(&root)?;
        let vault_name: String = root
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("vault")
            .chars()
            .take(60)
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let filename = format!(
            "{}-{}-{}.zip",
            vault_name,
            chrono::Utc::now().format("%Y%m%dT%H%M%SZ"),
            uuid::Uuid::new_v4()
        );
        let mut url = dav.directory()?;
        url.path_segments_mut()
            .map_err(|_| "invalid_url")?
            .pop_if_empty()
            .push(&filename);
        let bytes = file.as_file().metadata().map_err(|_| "archive_read")?.len();
        dav.put(url, file.reopen().map_err(|_| "archive_read")?)?;
        Ok(BackupResult { filename, bytes })
    })
    .await
    .map_err(|_| "task_failed")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_urls_and_directory_segments() {
        for url in [
            "file:///tmp/x",
            "https://user:secret@host/dav",
            "https://host/dav?q=1",
            "https://host/dav#x",
        ] {
            assert!(validate(&WebDavConfig {
                endpoint: url.into(),
                ..Default::default()
            })
            .is_err());
        }
        let c = WebDavConfig {
            endpoint: "http://127.0.0.1/dav/".into(),
            remote_dir: "备份/Notes".into(),
            ..Default::default()
        };
        assert!(validate(&c).is_ok());
        assert!(validate(&WebDavConfig {
            remote_dir: "../escape".into(),
            ..c
        })
        .is_err());
    }
    #[test]
    fn zip_contains_vault_resources_but_no_excluded_trees() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "note.md",
            "diagram.canvas",
            "links.graph",
            ".hidden",
            "assets/a.png",
            ".git/config",
            "node_modules/x",
        ] {
            let p = dir.path().join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"data").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hosts", dir.path().join("outside")).unwrap();
        let file = snapshot(dir.path()).unwrap();
        let mut zip = zip::ZipArchive::new(file.reopen().unwrap()).unwrap();
        for name in [
            "note.md",
            "diagram.canvas",
            "links.graph",
            ".hidden",
            "assets/a.png",
        ] {
            assert!(zip.by_name(name).is_ok());
        }
        for name in [".git/config", "node_modules/x", "outside"] {
            assert!(zip.by_name(name).is_err());
        }
    }
    #[test]
    fn dav_creates_encoded_directories_streams_zip_and_never_follows_redirects() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/dav/", server.server_addr());
        let worker =
            std::thread::spawn(move || {
                for (method, expected, status) in [
                    ("MKCOL", "/dav/%E5%A4%87%E4%BB%BD/", 201),
                    ("MKCOL", "/dav/%E5%A4%87%E4%BB%BD/sub/", 405),
                    ("PROPFIND", "/dav/%E5%A4%87%E4%BB%BD/sub/", 207),
                    ("PUT", "/dav/%E5%A4%87%E4%BB%BD/sub/a.zip", 201),
                    ("PUT", "/redirect", 302),
                ] {
                    let mut req = server
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap()
                        .unwrap();
                    assert_eq!(req.method().as_str(), method);
                    assert_eq!(req.url(), expected);
                    assert!(req.headers().iter().any(|h| h.field.equiv("Authorization")
                        && h.value.as_str() == "Basic dXNlcjpwYXNz"));
                    if method == "PUT" {
                        let mut bytes = vec![];
                        req.as_reader().read_to_end(&mut bytes).unwrap();
                        assert_eq!(bytes, b"archive");
                    }
                    let mut response = tiny_http::Response::empty(status);
                    if status == 302 {
                        response.add_header(
                            tiny_http::Header::from_bytes("Location", "http://127.0.0.1:1/leak")
                                .unwrap(),
                        );
                    }
                    req.respond(response).unwrap();
                }
            });
        let dav = Dav::new(
            WebDavConfig {
                endpoint: endpoint.clone(),
                username: "user".into(),
                remote_dir: "备份/sub".into(),
                ..Default::default()
            },
            Some("pass".into()),
        )
        .unwrap();
        let mut url = dav.directory().unwrap();
        url.path_segments_mut()
            .unwrap()
            .pop_if_empty()
            .push("a.zip");
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(b"archive").unwrap();
        dav.put(url, file.reopen().unwrap()).unwrap();
        assert_eq!(
            dav.put(
                Url::parse(&endpoint).unwrap().join("/redirect").unwrap(),
                file.reopen().unwrap()
            )
            .unwrap_err(),
            "redirect"
        );
        worker.join().unwrap();
    }
}
