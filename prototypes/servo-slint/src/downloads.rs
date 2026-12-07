use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use http_body_util::{BodyExt, Empty};
use hyper::{Request, body::Bytes};
use net::connector::{CACertificates, create_http_client, create_tls_config};
use tokio::sync::oneshot;
use url::Url;

const LIMIT: u64 = 256 * 1024 * 1024;
const MAX_ACTIVE: usize = 3;

pub enum ResultState {
    Saved(PathBuf),
    Canceled,
    Failed(String),
}

pub struct Update {
    pub id: u64,
    pub result: ResultState,
    pub details: DownloadDetails,
}

pub struct DownloadDetails {
    pub origin: String,
    pub status: Option<u16>,
    pub elapsed: Duration,
    pub redirects: u8,
}

impl ResultState {
    pub fn journal_label(&self) -> &'static str {
        match self {
            Self::Saved(_) => "Saved",
            Self::Canceled => "Canceled",
            Self::Failed(_) => "Failed",
        }
    }
}

struct Transfer {
    id: u64,
    cancel: Option<oneshot::Sender<()>>,
    worker: JoinHandle<()>,
}

pub struct Downloads {
    next_id: u64,
    active: Vec<Transfer>,
    sender: Sender<Update>,
    receiver: Receiver<Update>,
}

impl Default for Downloads {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            next_id: 0,
            active: Vec::new(),
            sender,
            receiver,
        }
    }
}

impl Downloads {
    pub fn start(
        &mut self,
        url: Url,
        directory: PathBuf,
        wake: impl FnOnce() + Send + 'static,
    ) -> io::Result<(u64, String)> {
        if self.active.len() >= MAX_ACTIVE {
            return Err(io::Error::other("Wait for an active download to finish"));
        }
        let id = self.next_id;
        self.next_id += 1;
        let name = safe_name(&url);
        let sender = self.sender.clone();
        let kind = name.clone();
        let (cancel, canceled) = oneshot::channel();
        let worker = std::thread::Builder::new()
            .name("route-download".into())
            .spawn(move || {
                let start = Instant::now();
                let mut details = DownloadDetails {
                    origin: url.origin().ascii_serialization(),
                    status: None,
                    elapsed: Duration::ZERO,
                    redirects: 0,
                };
                let result = download(url, &directory, &kind, canceled, &mut details);
                details.elapsed = start.elapsed();
                if sender
                    .send(Update {
                        id,
                        result,
                        details,
                    })
                    .is_ok()
                {
                    wake();
                }
            })?;
        self.active.push(Transfer {
            id,
            cancel: Some(cancel),
            worker,
        });
        Ok((id, name))
    }

    pub fn cancel_all(&mut self) {
        for transfer in &mut self.active {
            if let Some(cancel) = transfer.cancel.take() {
                let _ = cancel.send(());
            }
        }
    }

    pub fn shutdown(&mut self) {
        self.cancel_all();
        for transfer in self.active.drain(..) {
            let _ = transfer.worker.join();
        }
    }

    pub fn updates(&mut self) -> Vec<Update> {
        let updates: Vec<_> = self.receiver.try_iter().collect();
        self.active
            .retain(|transfer| !updates.iter().any(|update| update.id == transfer.id));
        updates
    }
}

pub fn clean_partial(directory: &Path) {
    let Ok(files) = fs::read_dir(directory) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let scoped = name
            .to_str()
            .and_then(|name| name.strip_prefix(".route-"))
            .and_then(|name| name.strip_suffix(".part"))
            .and_then(|name| name.split_once('-'))
            .is_some_and(|(stamp, _)| {
                !stamp.is_empty() && stamp.bytes().all(|c| c.is_ascii_digit())
            });
        if scoped && file.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(file.path());
        }
    }
}

fn safe_name(url: &Url) -> String {
    let candidate = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or_default();
    let candidate: String = candidate
        .chars()
        .take(80)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let candidate = candidate.trim_matches('.');
    if candidate.is_empty() {
        "file".into()
    } else {
        candidate.into()
    }
}

struct PendingFile {
    temporary: PathBuf,
    target: PathBuf,
    file: Option<File>,
}

impl PendingFile {
    fn create(directory: &Path, name: &str) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let target = directory.join(format!("route-{timestamp}-{name}"));
        let temporary = directory.join(format!(".route-{timestamp}-{name}.part"));
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        Ok(Self {
            temporary,
            target,
            file: Some(file),
        })
    }

    fn commit(mut self) -> io::Result<PathBuf> {
        let file = self.file.take().expect("pending file");
        file.sync_all()?;
        drop(file);
        #[cfg(windows)]
        {
            let mut zone = File::create(zone_identifier(&self.temporary))?;
            zone.write_all(INTERNET_ZONE)?;
            zone.sync_all()?;
        }
        // A hard link publishes a complete file and atomically refuses to replace an existing one.
        fs::hard_link(&self.temporary, &self.target)?;
        Ok(self.target.clone())
    }
}

#[cfg(windows)]
const INTERNET_ZONE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";

#[cfg(windows)]
fn zone_identifier(path: &Path) -> PathBuf {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    stream.into()
}

impl Drop for PendingFile {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = fs::remove_file(&self.temporary);
    }
}

fn download(
    url: Url,
    directory: &Path,
    name: &str,
    canceled: oneshot::Receiver<()>,
    details: &mut DownloadDetails,
) -> ResultState {
    let Ok(executor) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return ResultState::Failed("Could not start the download worker".into());
    };
    executor.block_on(async {
        tokio::select! {
            biased;
            _ = canceled => ResultState::Canceled,
            response = tokio::time::timeout(Duration::from_secs(120), transfer(url, directory, name, details)) => {
                match response {
                    Ok(Ok(path)) => ResultState::Saved(path),
                    Ok(Err(message)) => ResultState::Failed(message),
                    Err(_) => ResultState::Failed("The download timed out".into()),
                }
            }
        }
    })
}

async fn transfer(
    mut url: Url,
    directory: &Path,
    name: &str,
    details: &mut DownloadDetails,
) -> Result<PathBuf, String> {
    let tls = create_tls_config(CACertificates::Default, false, Default::default());
    let client = create_http_client(tls);
    for _ in 0..=8 {
        url.set_fragment(None);
        details.origin = url.origin().ascii_serialization();
        details.status = None;
        let body = Empty::<Bytes>::new()
            .map_err(|never| match never {})
            .boxed();
        let request = Request::get(url.as_str())
            .body(body)
            .map_err(|_| "Invalid download request".to_owned())?;
        let mut response = client
            .request(request)
            .await
            .map_err(|_| "Could not connect to the download server".to_owned())?;
        details.status = Some(response.status().as_u16());
        if matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            let target = response
                .headers()
                .get(http::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| url.join(value).ok())
                .and_then(|url| crate::address::web_address(url.as_str()))
                .ok_or_else(|| "Invalid download redirect".to_owned())?;
            if url.scheme() == "https" && target.scheme() != "https" {
                return Err("The download redirects from HTTPS to HTTP".into());
            }
            details.redirects += 1;
            url = target;
            continue;
        }
        if response.status() != http::StatusCode::OK {
            return Err(format!(
                "Download server returned HTTP {}",
                response.status().as_u16()
            ));
        }
        let content_length = response
            .headers()
            .get(http::header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok());
        if content_length.is_some_and(|size| size > LIMIT) {
            return Err("The download exceeds 256 MiB".into());
        }

        let mut pending = PendingFile::create(directory, name)
            .map_err(|_| "Could not create the download file".to_owned())?;
        let mut received = 0;
        while let Some(frame) = response.body_mut().frame().await {
            if let Ok(bytes) = frame
                .map_err(|_| "The server interrupted the download".to_owned())?
                .into_data()
            {
                received += bytes.len() as u64;
                if received > LIMIT {
                    return Err("The download exceeds 256 MiB".into());
                }
                pending
                    .file
                    .as_mut()
                    .expect("pending file")
                    .write_all(&bytes)
                    .map_err(|_| "Could not write the download file".to_owned())?;
            }
        }
        if content_length.is_some_and(|size| size != received) {
            return Err("The file is incomplete".into());
        }
        return pending
            .commit()
            .map_err(|_| "Could not save the completed download".into());
    }
    Err("Too many download redirects".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_names_ignore_parameters_and_path_separators() {
        let url = Url::parse("https://example.com/hidden/file%2Fname.bin?token=private").unwrap();
        assert_eq!(safe_name(&url), "file_2Fname.bin");
        assert_eq!(
            safe_name(&Url::parse("https://example.com/").unwrap()),
            "file"
        );
    }

    #[test]
    fn completed_download_never_replaces_existing_file() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!(
            "route-downloads-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let test = (|| {
            let mut pending = PendingFile::create(&path, "test.bin")?;
            pending.file.as_mut().unwrap().write_all(b"new")?;
            let temporary = pending.temporary.clone();
            let target = pending.target.clone();
            fs::write(&target, b"existing")?;
            assert_eq!(
                pending.commit().unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
            assert!(!temporary.exists());
            assert_eq!(fs::read(&target)?, b"existing");

            let mut pending = PendingFile::create(&path, "test.bin")?;
            pending.file.as_mut().unwrap().write_all(b"complete")?;
            let temporary = pending.temporary.clone();
            let saved = pending.commit()?;
            assert_eq!(fs::read(&saved)?, b"complete");
            #[cfg(windows)]
            assert_eq!(fs::read(zone_identifier(&saved))?, INTERNET_ZONE);
            assert!(!temporary.exists());
            Ok(())
        })();
        let cleanup = fs::remove_dir_all(&path);
        test.and(cleanup)
    }
}
