//! The v1 updater: a static HTTPS manifest, minisign-verified artifacts, and a
//! Linux AppImage self-replace.
//!
//! The design follows `research/10-auto-update.md`: the feed is one JSON document
//! shaped like Tauri's static updater manifest, each artifact carries its size,
//! SHA-256, and detached minisign signature, and only a Linux AppImage is replaced
//! in place. macOS and Windows check and download, then point at the release page
//! until their builds are signed. `.deb`/`.rpm` stay with the package manager.
//!
//! All network and file work happens on one worker thread. The UI thread sends
//! `Job` values and drains [`UpdateEvent`] values from `poll`; the worker wakes
//! the event loop through the [`rune::Waker`] after every event.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::store::APP_ID;

/// How long after launch the first automatic check runs.
pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(20);
/// How often automatic checks run while the app stays open.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// How long "Later" hides an available update.
pub const DEFER_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// The update feed and the embedded minisign public key.
///
/// Both are empty in this build. Set them at compile time with
/// `todoist_UPDATE_MANIFEST_URL` and `todoist_UPDATE_PUBLIC_KEY`. An empty or
/// malformed key is deliberately *not* treated as "accept unsigned artifacts":
/// it puts the app in [`UpdateState::NotConfigured`].
#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub manifest_url: &'static str,
    pub public_key: &'static str,
    pub channel: &'static str,
}

pub const CONFIG: Config = Config {
    manifest_url: match option_env!("todoist_UPDATE_MANIFEST_URL") {
        Some(value) => value,
        None => "",
    },
    public_key: match option_env!("todoist_UPDATE_PUBLIC_KEY") {
        Some(value) => value,
        None => "",
    },
    channel: match option_env!("todoist_UPDATE_CHANNEL") {
        Some(value) => value,
        None => "stable",
    },
};

impl Config {
    /// Whether this build has a usable feed URL and public key.
    pub fn is_configured(&self) -> bool {
        let url = self.manifest_url.trim();
        url.starts_with("https://")
            && !url["https://".len()..].trim().is_empty()
            && parse_public_key(self.public_key).is_ok()
    }
}

/// Parses a bare base64 key or a whole `minisign.pub` file.
fn parse_public_key(text: &str) -> Result<minisign_verify::PublicKey, minisign_verify::Error> {
    let text = text.trim();
    minisign_verify::PublicKey::from_base64(text)
        .or_else(|_| minisign_verify::PublicKey::decode(text))
}

/// The running app's version, from `Cargo.toml`.
pub fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("CARGO_PKG_VERSION is SemVer")
}

/// The manifest target key for an OS and architecture pair.
///
/// The feed uses `linux-x86_64`, `macos-aarch64`, `macos-x86_64`, and
/// `windows-x86_64`; unknown pairs are unsupported rather than guessed.
pub fn target_key_for(os: &str, arch: &str) -> Option<&'static str> {
    target_keys_for(os, arch).first().copied()
}

/// Every manifest key this build accepts, in preference order.
///
/// `darwin-*` is Tauri's spelling and is still accepted so a feed generated
/// with the older naming keeps working; `macos-*` is the canonical key.
pub fn target_keys_for(os: &str, arch: &str) -> &'static [&'static str] {
    match (os, arch) {
        ("linux", "x86_64") => &["linux-x86_64"],
        ("macos", "aarch64") => &["macos-aarch64", "darwin-aarch64"],
        ("macos", "x86_64") => &["macos-x86_64", "darwin-x86_64"],
        ("windows", "x86_64") => &["windows-x86_64"],
        _ => &[],
    }
}

/// The manifest target key for this build, or `"unsupported"`.
pub fn target_key() -> &'static str {
    target_key_for(std::env::consts::OS, std::env::consts::ARCH).unwrap_or("unsupported")
}

/// Every manifest target key this build accepts.
pub fn target_keys() -> &'static [&'static str] {
    target_keys_for(std::env::consts::OS, std::env::consts::ARCH)
}

/// Whether `candidate` is offered to a client on `current` and `channel`.
///
/// Stable clients ignore prereleases. A prerelease is only offered on the
/// `beta` channel, and only when it sorts above the running version.
pub fn is_offered(current: &Version, candidate: &Version, channel: &str) -> bool {
    if candidate <= current {
        return false;
    }
    channel == "beta" || candidate.pre.is_empty()
}

/// One platform's artifact in the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Artifact {
    pub url: String,
    /// `None` is allowed in a feed while a platform is still unsigned; the
    /// selected artifact must have a non-empty signature.
    pub signature: Option<String>,
    pub sha256: String,
    pub size: u64,
    pub install: InstallKind,
}

/// How the artifact is installed. The client never infers this from a file
/// extension.
///
/// Unknown names become [`InstallKind::Other`] and are never self-installed, so
/// a feed can list a format this build does not know without breaking parsing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum InstallKind {
    MacosAppZip,
    MacosDmg,
    MacosAppTar,
    WindowsNsis,
    WindowsMsi,
    AppImage,
    Deb,
    Rpm,
    #[default]
    Other,
}

impl<'de> Deserialize<'de> for InstallKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(match value.as_str() {
            "macos-app-zip" => Self::MacosAppZip,
            "macos-dmg" => Self::MacosDmg,
            "macos-app-tar" => Self::MacosAppTar,
            "windows-nsis" => Self::WindowsNsis,
            "windows-msi" => Self::WindowsMsi,
            "appimage" => Self::AppImage,
            "deb" => Self::Deb,
            "rpm" => Self::Rpm,
            _ => Self::Other,
        })
    }
}

/// The static update manifest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub channel: Option<String>,
    pub version: String,
    pub pub_date: Option<String>,
    pub notes: Option<String>,
    pub notes_url: Option<String>,
    pub minimum_version: Option<String>,
    #[serde(default)]
    pub critical: bool,
    pub platforms: BTreeMap<String, Artifact>,
}

fn default_schema() -> u32 {
    1
}

/// An update the running build can offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub pub_date: Option<String>,
    pub notes: Option<String>,
    pub notes_url: Option<String>,
    pub mandatory: bool,
    pub artifact: Artifact,
}

/// The UI state of the updater.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    /// This build has no feed URL or no usable public key.
    NotConfigured,
    Idle,
    Checking {
        manual: bool,
    },
    UpToDate {
        checked_at_ms: i64,
        manual: bool,
    },
    Available {
        release: Release,
        manual: bool,
    },
    Deferred {
        release: Release,
        until_ms: i64,
    },
    Downloading {
        release: Release,
        downloaded: u64,
        total: u64,
    },
    Verifying {
        release: Release,
    },
    ReadyToInstall {
        release: Release,
        artifact: PathBuf,
        can_self_install: bool,
    },
    Installing {
        release: Release,
    },
    Failed {
        message: String,
        manual: bool,
    },
}

impl UpdateState {
    /// The state a fresh launch starts in.
    pub fn initial() -> Self {
        if CONFIG.is_configured() {
            Self::Idle
        } else {
            Self::NotConfigured
        }
    }

    /// Whether a check or install is in flight.
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking { .. }
                | Self::Downloading { .. }
                | Self::Verifying { .. }
                | Self::Installing { .. }
        )
    }

    /// Whether an automatic check may replace this state.
    ///
    /// An `Available` banner stays put until the user acts or defers it; a
    /// `ReadyToInstall` artifact must not be replaced by a fresh check.
    pub fn can_check(&self) -> bool {
        matches!(
            self,
            Self::Idle | Self::UpToDate { .. } | Self::Deferred { .. } | Self::Failed { .. }
        )
    }

    /// Whether the user may start a manual check from the current state.
    pub fn can_request_check(&self) -> bool {
        !self.is_busy() && !matches!(self, Self::ReadyToInstall { .. } | Self::NotConfigured)
    }

    /// The release this state refers to, if any.
    pub fn release(&self) -> Option<&Release> {
        match self {
            Self::Available { release, .. }
            | Self::Deferred { release, .. }
            | Self::Downloading { release, .. }
            | Self::Verifying { release }
            | Self::ReadyToInstall { release, .. }
            | Self::Installing { release } => Some(release),
            _ => None,
        }
    }

    /// The release to download from the banner, if this is an actionable offer.
    pub fn available(&self) -> Option<&Release> {
        match self {
            Self::Available { release, .. } => Some(release),
            _ => None,
        }
    }

    /// Moves a deferred offer back to `Available` once its 24 hours have passed.
    pub fn wake_deferred(&mut self, now_ms: i64) -> bool {
        let Self::Deferred { release, until_ms } = self else {
            return false;
        };
        if now_ms < *until_ms {
            return false;
        }
        let release = release.clone();
        *self = Self::Available {
            release,
            manual: false,
        };
        true
    }

    /// Applies one worker event. Stale events for a different phase are ignored.
    pub fn apply(&mut self, event: UpdateEvent, now_ms: i64) {
        match event {
            UpdateEvent::CheckStarted { manual } => {
                *self = Self::Checking { manual };
            }
            UpdateEvent::CheckFinished { result, manual } => {
                *self = match result {
                    Ok(Some(release)) => Self::Available { release, manual },
                    Ok(None) => Self::UpToDate {
                        checked_at_ms: now_ms,
                        manual,
                    },
                    Err(message) => Self::Failed { message, manual },
                };
            }
            UpdateEvent::DownloadStarted { release } => {
                let total = release.artifact.size;
                *self = Self::Downloading {
                    release,
                    downloaded: 0,
                    total,
                };
            }
            UpdateEvent::DownloadProgress { downloaded, total } => {
                if let Self::Downloading {
                    downloaded: current,
                    total: expected,
                    ..
                } = self
                {
                    *current = downloaded;
                    *expected = total;
                }
            }
            UpdateEvent::Verifying { release } => {
                if matches!(self, Self::Downloading { .. }) {
                    *self = Self::Verifying { release };
                }
            }
            UpdateEvent::DownloadFinished { result } => {
                *self = match result {
                    Ok((release, artifact)) => {
                        let can_self_install = can_self_install(&release);
                        Self::ReadyToInstall {
                            release,
                            artifact,
                            can_self_install,
                        }
                    }
                    Err(message) => Self::Failed {
                        message,
                        manual: true,
                    },
                };
            }
            UpdateEvent::InstallStarted { release } => {
                *self = Self::Installing { release };
            }
            UpdateEvent::InstallFinished { result } => {
                *self = match result {
                    Ok(InstallOutcome::Relaunched) => Self::Idle,
                    Ok(InstallOutcome::Manual { .. }) => match self.release().cloned() {
                        Some(release) => Self::ReadyToInstall {
                            release,
                            artifact: PathBuf::new(),
                            can_self_install: false,
                        },
                        None => Self::Idle,
                    },
                    Err(message) => Self::Failed {
                        message,
                        manual: true,
                    },
                };
            }
        }
    }
}

/// A message from the UI to the worker.
#[derive(Debug, Clone)]
enum Job {
    Check { manual: bool },
    Download { release: Release, dir: PathBuf },
    Install { release: Release, artifact: PathBuf },
}

/// A message from the worker to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateEvent {
    CheckStarted {
        manual: bool,
    },
    CheckFinished {
        result: Result<Option<Release>, String>,
        manual: bool,
    },
    DownloadStarted {
        release: Release,
    },
    DownloadProgress {
        downloaded: u64,
        total: u64,
    },
    Verifying {
        release: Release,
    },
    DownloadFinished {
        result: Result<(Release, PathBuf), String>,
    },
    InstallStarted {
        release: Release,
    },
    InstallFinished {
        result: Result<InstallOutcome, String>,
    },
}

/// What happened when the worker tried to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    /// The AppImage was replaced and the new one was launched.
    Relaunched,
    /// This platform or install kind cannot self-update; open `url` instead.
    Manual { url: String },
}

/// The worker and the UI's ends of the updater channels.
#[derive(Debug)]
pub struct UpdateService {
    jobs: Sender<Job>,
    events: Receiver<UpdateEvent>,
}

impl UpdateService {
    /// Starts the one updater thread.
    pub fn spawn(waker: rune::Waker) -> Self {
        let (jobs, job_rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();

        std::thread::Builder::new()
            .name("todoist-update".into())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let send = {
                        let events = event_tx.clone();
                        let waker = waker.clone();
                        move |event| {
                            let _ = events.send(event);
                            waker();
                        }
                    };
                    match job {
                        Job::Check { manual } => run_check(manual, &send),
                        Job::Download { release, dir } => run_download(&release, &dir, &send),
                        Job::Install { release, artifact } => {
                            run_install(&release, &artifact, &send)
                        }
                    }
                }
            })
            .expect("the updater worker thread starts");

        Self { jobs, events }
    }

    /// Queues a manifest check. Returns `false` when the worker is gone.
    pub fn check(&self, manual: bool) -> bool {
        self.jobs.send(Job::Check { manual }).is_ok()
    }

    /// Queues a download into `dir`. Returns `false` when the worker is gone.
    pub fn download(&self, release: Release, dir: PathBuf) -> bool {
        self.jobs.send(Job::Download { release, dir }).is_ok()
    }

    /// Queues an install of an already verified artifact.
    pub fn install(&self, release: Release, artifact: PathBuf) -> bool {
        self.jobs.send(Job::Install { release, artifact }).is_ok()
    }

    /// Takes the next event, if any.
    pub fn try_recv(&self) -> Option<UpdateEvent> {
        self.events.try_recv().ok()
    }
}

// ---------------------------------------------------------------------------
// Manifest
// ---------------------------------------------------------------------------

/// Parses and structurally validates a manifest document.
pub fn parse_manifest(text: &str) -> Result<Manifest, UpdateError> {
    let manifest: Manifest = serde_json::from_str(text).map_err(|err| {
        UpdateError::Manifest(format!("the update manifest could not be parsed: {err}"))
    })?;
    manifest.validate_global()?;
    Ok(manifest)
}

impl Manifest {
    fn validate_global(&self) -> Result<(), UpdateError> {
        if self.schema != 1 {
            return Err(UpdateError::Manifest(format!(
                "unsupported update manifest schema {}",
                self.schema
            )));
        }
        parse_version(&self.version)?;
        if let Some(minimum) = &self.minimum_version {
            parse_version(minimum)?;
        }
        Ok(())
    }
}

fn parse_version(value: &str) -> Result<Version, UpdateError> {
    let value = value.trim();
    let value = value
        .strip_prefix('v')
        .or_else(|| value.strip_prefix('V'))
        .unwrap_or(value);
    Version::parse(value)
        .map_err(|err| UpdateError::Manifest(format!("invalid version {value:?}: {err}")))
}

fn validate_artifact(artifact: &Artifact) -> Result<(), UpdateError> {
    if !artifact.url.starts_with("https://") {
        return Err(UpdateError::Manifest(
            "the artifact URL must use HTTPS".into(),
        ));
    }
    if artifact
        .signature
        .as_deref()
        .map(str::trim)
        .is_none_or(str::is_empty)
    {
        return Err(UpdateError::Manifest(
            "the artifact has no minisign signature".into(),
        ));
    }
    if artifact.sha256.len() != 64 || !artifact.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(UpdateError::Manifest(
            "the artifact SHA-256 must be 64 hexadecimal characters".into(),
        ));
    }
    if artifact.size == 0 {
        return Err(UpdateError::Manifest(
            "the artifact size must be greater than zero".into(),
        ));
    }
    if artifact.size > MAX_ARTIFACT_SIZE {
        return Err(UpdateError::Manifest(
            "the artifact is larger than this build will download".into(),
        ));
    }
    Ok(())
}

/// Picks the release for `target` from `manifest`, if it is newer than `current`.
///
/// A manifest without this target is "no update for this platform", not an
/// error: a release may legitimately ship only some platforms.
pub fn select_release(
    manifest: &Manifest,
    current: &Version,
    target: &str,
    channel: &str,
) -> Result<Option<Release>, UpdateError> {
    select_release_for_targets(manifest, current, &[target], channel)
}

/// [`select_release`] with aliases: the first target key present in the feed wins.
pub fn select_release_for_targets(
    manifest: &Manifest,
    current: &Version,
    targets: &[&str],
    channel: &str,
) -> Result<Option<Release>, UpdateError> {
    manifest.validate_global()?;
    if let Some(manifest_channel) = &manifest.channel
        && manifest_channel != channel
    {
        return Err(UpdateError::Manifest(format!(
            "the feed is for the {manifest_channel} channel"
        )));
    }

    let candidate = parse_version(&manifest.version)?;
    if !is_offered(current, &candidate, channel) {
        return Ok(None);
    }

    let Some(artifact) = targets
        .iter()
        .find_map(|target| manifest.platforms.get(*target).cloned())
    else {
        return Ok(None);
    };
    validate_artifact(&artifact)?;

    let minimum = manifest
        .minimum_version
        .as_deref()
        .map(parse_version)
        .transpose()?;
    let mandatory = manifest.critical || minimum.as_ref().is_some_and(|minimum| current < minimum);

    Ok(Some(Release {
        version: candidate,
        pub_date: manifest
            .pub_date
            .clone()
            .filter(|value| !value.trim().is_empty()),
        notes: manifest
            .notes
            .clone()
            .filter(|value| !value.trim().is_empty()),
        notes_url: manifest
            .notes_url
            .clone()
            .filter(|value| !value.trim().is_empty()),
        mandatory,
        artifact,
    }))
}

// ---------------------------------------------------------------------------
// Check / download / verify
// ---------------------------------------------------------------------------

const MANIFEST_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_READ_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_SLACK: u64 = 64 * 1024;
const DOWNLOAD_CHUNK: usize = 64 * 1024;
const MAX_ARTIFACT_SIZE: u64 = 512 * 1024 * 1024;

fn user_agent() -> String {
    format!("todoist/{} ({})", current_version(), target_key())
}

fn fetch_url(url: &str) -> Result<String, UpdateError> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(MANIFEST_TIMEOUT))
        .https_only(true)
        .user_agent(user_agent())
        .build()
        .new_agent();
    let mut response = agent
        .get(url)
        .header("Accept", "application/json")
        .call()
        .map_err(|err| UpdateError::Http(err.to_string()))?;
    response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
        .map_err(|err| UpdateError::Http(err.to_string()))
}

fn fetch_manifest(config: &Config) -> Result<String, UpdateError> {
    let text = fetch_url(config.manifest_url)?;
    let signature_url = format!("{}.minisig", config.manifest_url);
    let signature = fetch_url(&signature_url)?;
    verify_manifest(&text, &signature, config.public_key)?;
    Ok(text)
}

/// Verifies the detached minisign signature over the manifest bytes.
pub fn verify_manifest(
    text: &str,
    signature_text: &str,
    public_key: &str,
) -> Result<(), UpdateError> {
    let key = parse_public_key(public_key).map_err(|err| {
        UpdateError::Verify(format!(
            "the embedded minisign public key is invalid: {err}"
        ))
    })?;
    let signature = minisign_verify::Signature::decode(signature_text)
        .map_err(|err| UpdateError::Verify(format!("the manifest signature is invalid: {err}")))?;
    let mut verifier = key
        .verify_stream(&signature)
        .map_err(|err| UpdateError::Verify(format!("the manifest signature is invalid: {err}")))?;
    verifier.update(text.as_bytes());
    verifier.finalize().map_err(|err| {
        UpdateError::Verify(format!("the manifest signature did not verify: {err}"))
    })?;
    Ok(())
}

/// Fetches the manifest and selects the release for this build.
///
/// The network is only touched here; the caller runs this on the worker.
pub fn check_for_update(config: &Config) -> Result<Option<Release>, UpdateError> {
    if !config.is_configured() {
        return Err(UpdateError::NotConfigured);
    }
    let text = fetch_manifest(config)?;
    let manifest = parse_manifest(&text)?;
    select_release_for_targets(&manifest, &current_version(), target_keys(), config.channel)
}

fn run_check(manual: bool, send: &impl Fn(UpdateEvent)) {
    send(UpdateEvent::CheckStarted { manual });
    let result = check_for_update(&CONFIG).map_err(|err| err.to_string());
    send(UpdateEvent::CheckFinished { result, manual });
}

fn run_download(release: &Release, dir: &Path, send: &impl Fn(UpdateEvent)) {
    send(UpdateEvent::DownloadStarted {
        release: release.clone(),
    });

    let result = download_and_verify(release, dir, send);
    match result {
        Ok(path) => send(UpdateEvent::DownloadFinished {
            result: Ok((release.clone(), path)),
        }),
        Err(err) => send(UpdateEvent::DownloadFinished {
            result: Err(err.to_string()),
        }),
    }
}

fn run_install(release: &Release, artifact: &Path, send: &impl Fn(UpdateEvent)) {
    send(UpdateEvent::InstallStarted {
        release: release.clone(),
    });
    let result = install(release, artifact).map_err(|err| err.to_string());
    send(UpdateEvent::InstallFinished { result });
}

fn download_and_verify(
    release: &Release,
    dir: &Path,
    send: &impl Fn(UpdateEvent),
) -> Result<PathBuf, UpdateError> {
    let artifact = &release.artifact;
    let version_dir = dir.join(release.version.to_string());
    fs::create_dir_all(&version_dir).map_err(|err| {
        UpdateError::Download(format!("could not create the cache folder: {err}"))
    })?;

    let final_path = version_dir.join(artifact_filename(&artifact.url));
    let part_path = version_dir.join(format!(
        "{}.part",
        final_path
            .file_name()
            .map_or("artifact", |name| name.to_str().unwrap_or("artifact"))
    ));

    let result = (|| -> Result<PathBuf, UpdateError> {
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_connect(Some(DOWNLOAD_CONNECT_TIMEOUT))
            .timeout_per_read(Some(DOWNLOAD_READ_TIMEOUT))
            .user_agent(user_agent())
            .build()
            .new_agent();
        let mut response = agent
            .get(&artifact.url)
            .call()
            .map_err(|err| UpdateError::Download(err.to_string()))?;

        let mut reader = response
            .body_mut()
            .with_config()
            .limit(artifact.size.saturating_add(DOWNLOAD_SLACK))
            .reader();
        let mut file = File::create(&part_path).map_err(|err| {
            UpdateError::Download(format!("could not create the download: {err}"))
        })?;
        let mut downloaded = 0_u64;
        let mut last_report: Option<Instant> = None;
        let mut buffer = [0_u8; DOWNLOAD_CHUNK];

        loop {
            let read = reader
                .read(&mut buffer)
                .map_err(|err| UpdateError::Download(format!("the download stopped: {err}")))?;
            if read == 0 {
                break;
            }
            downloaded += read as u64;
            if downloaded > artifact.size {
                return Err(UpdateError::Download(
                    "the server sent more bytes than the manifest declared".into(),
                ));
            }
            file.write_all(&buffer[..read]).map_err(|err| {
                UpdateError::Download(format!("could not save the download: {err}"))
            })?;
            if last_report.is_none_or(|last| last.elapsed() >= Duration::from_millis(200))
                || downloaded == artifact.size
            {
                send(UpdateEvent::DownloadProgress {
                    downloaded,
                    total: artifact.size,
                });
                last_report = Some(Instant::now());
            }
        }

        file.flush()
            .map_err(|err| UpdateError::Download(format!("could not flush the download: {err}")))?;
        file.sync_all()
            .map_err(|err| UpdateError::Download(format!("could not sync the download: {err}")))?;
        drop(file);

        if downloaded != artifact.size {
            return Err(UpdateError::Download(format!(
                "the download is {downloaded} bytes, but the manifest declared {}",
                artifact.size
            )));
        }

        let _ = fs::remove_file(&final_path);
        fs::rename(&part_path, &final_path).map_err(|err| {
            UpdateError::Download(format!("could not finish the download: {err}"))
        })?;

        send(UpdateEvent::Verifying {
            release: release.clone(),
        });
        verify_release(&final_path, release, CONFIG.public_key)?;
        Ok(final_path.clone())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&part_path);
        let _ = fs::remove_file(&final_path);
    }
    result
}

/// The cache folder for downloaded update artifacts.
pub fn download_dir() -> PathBuf {
    rune::dirs::AppDirs::new(APP_ID)
        .map(|dirs| dirs.cache().join("updates"))
        .unwrap_or_else(std::env::temp_dir)
}

fn artifact_filename(url: &str) -> String {
    let name = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .unwrap_or("artifact");
    let name = name.replace(['/', '\\'], "_");
    if name.is_empty() || name == "." || name == ".." {
        "artifact".into()
    } else {
        name
    }
}

// ---------------------------------------------------------------------------
// Verification
// ---------------------------------------------------------------------------

/// The SHA-256 of a file, lowercase hexadecimal.
pub fn sha256_file(path: &Path) -> Result<String, UpdateError> {
    let mut file = File::open(path)
        .map_err(|err| UpdateError::Verify(format!("could not open the artifact: {err}")))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; DOWNLOAD_CHUNK];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|err| UpdateError::Verify(format!("could not read the artifact: {err}")))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// The `version:` token in a minisign trusted comment, when the signer added one.
pub fn signed_version(trusted_comment: &str) -> Option<&str> {
    trusted_comment
        .split(|c: char| c.is_whitespace() || c == ',')
        .find_map(|part| part.strip_prefix("version:"))
        .filter(|value| !value.is_empty())
}

/// Verifies an artifact's size, SHA-256, and minisign signature.
///
/// The checks run cheap to expensive. Signatures must be prehashed, which is
/// minisign's default. The signed version is checked by [`verify_release`],
/// which knows the offered version.
pub fn verify_artifact(
    path: &Path,
    artifact: &Artifact,
    public_key: &str,
) -> Result<(), UpdateError> {
    let metadata = fs::metadata(path)
        .map_err(|err| UpdateError::Verify(format!("could not read the artifact: {err}")))?;
    if metadata.len() != artifact.size {
        return Err(UpdateError::Verify(format!(
            "the artifact is {} bytes, but the manifest declared {}",
            metadata.len(),
            artifact.size
        )));
    }

    let digest = sha256_file(path)?;
    if !digest.eq_ignore_ascii_case(&artifact.sha256) {
        return Err(UpdateError::Verify(
            "the artifact SHA-256 does not match the manifest".into(),
        ));
    }

    let key = parse_public_key(public_key).map_err(|err| {
        UpdateError::Verify(format!(
            "the embedded minisign public key is invalid: {err}"
        ))
    })?;
    let signature_text = artifact
        .signature
        .as_deref()
        .ok_or_else(|| UpdateError::Verify("the artifact has no minisign signature".into()))?;
    let signature = minisign_verify::Signature::decode(signature_text)
        .map_err(|err| UpdateError::Verify(format!("the artifact signature is invalid: {err}")))?;

    let mut verifier = key
        .verify_stream(&signature)
        .map_err(|err| UpdateError::Verify(format!("the artifact signature is invalid: {err}")))?;
    let mut file = File::open(path)
        .map_err(|err| UpdateError::Verify(format!("could not open the artifact: {err}")))?;
    let mut buffer = [0_u8; DOWNLOAD_CHUNK];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|err| UpdateError::Verify(format!("could not read the artifact: {err}")))?;
        if read == 0 {
            break;
        }
        verifier.update(&buffer[..read]);
    }
    verifier.finalize().map_err(|err| {
        UpdateError::Verify(format!("the artifact signature did not verify: {err}"))
    })?;

    Ok(())
}

/// Verifies an artifact against its release, including the signed version.
pub fn verify_release(path: &Path, release: &Release, public_key: &str) -> Result<(), UpdateError> {
    verify_artifact(path, &release.artifact, public_key)?;
    // The artifact's bytes are authentic; now bind the signature to the
    // version in the manifest, not just to the bytes.
    let signature_text = release
        .artifact
        .signature
        .as_deref()
        .ok_or_else(|| UpdateError::Verify("the artifact has no minisign signature".into()))?;
    let signature = minisign_verify::Signature::decode(signature_text)
        .map_err(|err| UpdateError::Verify(format!("the artifact signature is invalid: {err}")))?;
    if let Some(version) = signed_version(signature.trusted_comment()) {
        let signed = parse_version(version)
            .map_err(|err| UpdateError::Verify(format!("the signed version is invalid: {err}")))?;
        if signed != release.version {
            return Err(UpdateError::Verify(format!(
                "the signature is for version {signed}, not {}",
                release.version
            )));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Install
// ---------------------------------------------------------------------------

/// Whether this platform and artifact can replace the running app in place.
pub fn supports_self_install(kind: InstallKind, os: &str, appimage: bool) -> bool {
    os == "linux" && kind == InstallKind::AppImage && appimage
}

/// Whether this build can install `release` without the user opening a page.
pub fn can_self_install(release: &Release) -> bool {
    supports_self_install(
        release.artifact.install,
        std::env::consts::OS,
        appimage_path().is_some(),
    )
}

fn appimage_path() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Installs a verified artifact, or reports that the user must use `url`.
pub fn install(release: &Release, artifact: &Path) -> Result<InstallOutcome, UpdateError> {
    #[cfg(target_os = "linux")]
    {
        if release.artifact.install == InstallKind::AppImage
            && let Some(target) = appimage_path()
        {
            install_appimage(release, artifact, &target)?;
            return Ok(InstallOutcome::Relaunched);
        }
    }

    let _ = artifact;
    Ok(InstallOutcome::Manual {
        url: release.artifact.url.clone(),
    })
}

#[cfg(target_os = "linux")]
fn install_appimage(release: &Release, artifact: &Path, target: &Path) -> Result<(), UpdateError> {
    let parent = target
        .parent()
        .ok_or_else(|| UpdateError::Install("the AppImage has no parent folder".into()))?;
    let name = target.file_name().map_or_else(
        || "todoist.AppImage".into(),
        |name| name.to_string_lossy().into_owned(),
    );
    let staged = parent.join(format!(".{name}.new"));
    let backup = parent.join(format!("{name}.old"));

    if !is_elf(artifact)
        .map_err(|err| UpdateError::Install(format!("could not inspect the AppImage: {err}")))?
    {
        return Err(UpdateError::Install(
            "the downloaded file is not an ELF AppImage".into(),
        ));
    }

    fs::copy(artifact, &staged)
        .map_err(|err| UpdateError::Install(format!("could not stage the AppImage: {err}")))?;
    set_executable(&staged).map_err(|err| {
        UpdateError::Install(format!("could not make the AppImage executable: {err}"))
    })?;
    verify_release(&staged, release, CONFIG.public_key)?;

    replace_with_backup(&staged, target, &backup)
        .map_err(|err| UpdateError::Install(format!("could not replace the AppImage: {err}")))?;

    // Wait for this process to exit before launching the new AppImage, so two
    // instances never run at once. `tx.quit()` fires when the worker reports
    // `InstallFinished`.
    let pid = std::process::id().to_string();
    std::process::Command::new("sh")
        .arg("-c")
        .arg("while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done; exec \"$2\"")
        .arg("sh")
        .arg(pid)
        .arg(target)
        .spawn()
        .map_err(|err| UpdateError::Install(format!("could not relaunch todoist: {err}")))?;
    Ok(())
}

/// Whether the file starts with the ELF magic bytes.
#[cfg(target_os = "linux")]
fn is_elf(path: &Path) -> std::io::Result<bool> {
    let mut magic = [0_u8; 4];
    File::open(path)?.read_exact(&mut magic)?;
    Ok(magic == *b"\x7fELF")
}

#[cfg(target_os = "linux")]
fn set_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions)
}

/// Copies `target` to `backup`, then atomically renames `staged` over `target`.
///
/// The target is never absent: a crash during the copy leaves the running AppImage
/// intact, and the final rename replaces it in one filesystem operation. `.old`
/// stays until the next successful update.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn replace_with_backup(staged: &Path, target: &Path, backup: &Path) -> std::io::Result<()> {
    if backup.exists() {
        fs::remove_file(backup)?;
    }
    fs::copy(target, backup)?;
    fs::rename(staged, target)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// An updater failure with a message fit for the banner.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("updates are not configured in this build")]
    NotConfigured,
    #[error("couldn't reach the update server: {0}")]
    Http(String),
    #[error("the update manifest is invalid: {0}")]
    Manifest(String),
    #[error("couldn't download the update: {0}")]
    Download(String),
    #[error("the update didn't verify: {0}")]
    Verify(String),
    #[error("couldn't install the update: {0}")]
    Install(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUBLIC_KEY: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
    const SIGNATURE: &str = "untrusted comment: signature from minisign secret key\n\
RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\n\
trusted comment: timestamp:1633700835\tfile:test\tprehashed\n\
wLMDjy9FLAuxZ3q4NlEvkgtyhrr0gtTu6KC4KBJdITbbOeAi1zBIYo0v4iTgt8jJpIidRJnp94ABQkJAgAooBQ==";

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        format!("{:x}", hasher.finalize())
    }

    fn manifest_json(version: &str, target: &str, url: &str) -> String {
        format!(
            r#"{{
                "schema": 1,
                "channel": "stable",
                "version": "{version}",
                "pub_date": "2026-11-06T18:00:00Z",
                "notes": "Fix habit graph rollover.",
                "minimum_version": "0.2.0",
                "platforms": {{
                    "{target}": {{
                        "url": "{url}",
                        "signature": "untrusted comment: x\\nRUQ=\\ntrusted comment: x\\nAAAA",
                        "sha256": "{}",
                        "size": 4,
                        "install": "appimage"
                    }}
                }}
            }}"#,
            "a".repeat(64)
        )
    }

    #[test]
    fn target_keys_cover_the_supported_pairs() {
        assert_eq!(target_key_for("linux", "x86_64"), Some("linux-x86_64"));
        assert_eq!(target_key_for("macos", "aarch64"), Some("macos-aarch64"));
        assert_eq!(target_key_for("macos", "x86_64"), Some("macos-x86_64"));
        assert_eq!(target_key_for("windows", "x86_64"), Some("windows-x86_64"));
        assert_eq!(target_key_for("linux", "aarch64"), None);
        assert_eq!(target_key_for("ios", "aarch64"), None);
        assert_eq!(
            target_keys_for("macos", "aarch64"),
            ["macos-aarch64", "darwin-aarch64"].as_slice()
        );
        assert_eq!(
            target_keys_for("macos", "x86_64"),
            ["macos-x86_64", "darwin-x86_64"].as_slice()
        );
    }

    #[test]
    fn a_darwin_named_manifest_still_selects_on_macos() {
        let text = manifest_json(
            "0.2.0",
            "darwin-aarch64",
            "https://releases.todoist.app/0.2.0/todoist.app.zip",
        );
        let manifest = parse_manifest(&text).unwrap();
        let release = select_release_for_targets(
            &manifest,
            &Version::parse("0.1.0").unwrap(),
            target_keys_for("macos", "aarch64"),
            "stable",
        )
        .unwrap()
        .expect("the alias selects");
        assert_eq!(release.version, Version::parse("0.2.0").unwrap());
    }

    #[test]
    fn current_version_is_semver() {
        assert_eq!(current_version().to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn stable_clients_ignore_prereleases_and_older_versions() {
        let current = Version::parse("0.1.0").unwrap();
        assert!(is_offered(
            &current,
            &Version::parse("0.2.0").unwrap(),
            "stable"
        ));
        assert!(!is_offered(
            &current,
            &Version::parse("0.2.0-beta.1").unwrap(),
            "stable"
        ));
        assert!(is_offered(
            &current,
            &Version::parse("0.2.0-beta.1").unwrap(),
            "beta"
        ));
        assert!(!is_offered(
            &current,
            &Version::parse("0.1.0").unwrap(),
            "stable"
        ));
        assert!(!is_offered(
            &current,
            &Version::parse("0.0.9").unwrap(),
            "stable"
        ));
    }

    #[test]
    fn manifest_parses_and_selects_the_running_platform() {
        let text = manifest_json(
            "0.2.0",
            "linux-x86_64",
            "https://releases.todoist.app/0.2.0/todoist.AppImage",
        );
        let manifest = parse_manifest(&text).unwrap();
        let release = select_release(
            &manifest,
            &Version::parse("0.1.0").unwrap(),
            "linux-x86_64",
            "stable",
        )
        .unwrap()
        .expect("a release");

        assert_eq!(release.version, Version::parse("0.2.0").unwrap());
        assert_eq!(release.artifact.install, InstallKind::AppImage);
        assert_eq!(release.artifact.size, 4);
        assert!(release.mandatory, "0.1.0 is the minimum_version");
        assert_eq!(release.notes.as_deref(), Some("Fix habit graph rollover."));
    }

    #[test]
    fn a_manifest_without_this_target_is_not_an_update() {
        let text = manifest_json(
            "0.2.0",
            "macos-aarch64",
            "https://releases.todoist.app/0.2.0/todoist.app.zip",
        );
        let manifest = parse_manifest(&text).unwrap();
        assert!(
            select_release(
                &manifest,
                &Version::parse("0.1.0").unwrap(),
                "linux-x86_64",
                "stable",
            )
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn a_manifest_rejects_a_wrong_schema_and_http_urls() {
        let wrong_schema = manifest_json(
            "0.2.0",
            "linux-x86_64",
            "https://releases.todoist.app/todoist.AppImage",
        )
        .replace("\"schema\": 1", "\"schema\": 2");
        assert!(parse_manifest(&wrong_schema).is_err());

        let http = manifest_json(
            "0.2.0",
            "linux-x86_64",
            "http://releases.todoist.app/todoist.AppImage",
        );
        let manifest = parse_manifest(&http).unwrap();
        assert!(
            select_release(
                &manifest,
                &Version::parse("0.1.0").unwrap(),
                "linux-x86_64",
                "stable",
            )
            .is_err()
        );
    }

    #[test]
    fn a_manifest_rejects_a_bad_digest_and_size() {
        let bad_digest = manifest_json(
            "0.2.0",
            "linux-x86_64",
            "https://releases.todoist.app/todoist.AppImage",
        )
        .replace(&"a".repeat(64), "not-a-digest");
        let manifest = parse_manifest(&bad_digest).unwrap();
        assert!(
            select_release(
                &manifest,
                &Version::parse("0.1.0").unwrap(),
                "linux-x86_64",
                "stable",
            )
            .is_err()
        );

        let zero_size = manifest_json(
            "0.2.0",
            "linux-x86_64",
            "https://releases.todoist.app/todoist.AppImage",
        )
        .replace("\"size\": 4", "\"size\": 0");
        let manifest = parse_manifest(&zero_size).unwrap();
        assert!(
            select_release(
                &manifest,
                &Version::parse("0.1.0").unwrap(),
                "linux-x86_64",
                "stable",
            )
            .is_err()
        );
    }

    #[test]
    fn a_release_pipeline_manifest_parses_with_unsigned_platforms() {
        let text = format!(
            r#"{{
                "schema": 1,
                "channel": "stable",
                "version": "0.2.0",
                "pub_date": "2026-11-06T18:00:00Z",
                "notes": "",
                "notes_url": "",
                "minimum_version": "0.2.0",
                "critical": false,
                "unsigned": ["darwin-aarch64", "windows-x86_64"],
                "platforms": {{
                    "darwin-aarch64": {{
                        "url": "https://example.test/todoist.dmg",
                        "size": 0,
                        "sha256": "{}",
                        "signature": null,
                        "install": "macos-dmg"
                    }},
                    "linux-x86_64": {{
                        "url": "https://example.test/todoist.AppImage",
                        "size": 4,
                        "sha256": "{}",
                        "signature": {},
                        "install": "appimage"
                    }}
                }}
            }}"#,
            "a".repeat(64),
            sha256_hex(b"test"),
            serde_json::to_string(SIGNATURE).unwrap()
        );
        let manifest = parse_manifest(&text).unwrap();
        let release = select_release_for_targets(
            &manifest,
            &Version::parse("0.1.0").unwrap(),
            &["linux-x86_64"],
            "stable",
        )
        .unwrap()
        .expect("the Linux artifact");
        assert_eq!(release.version, Version::parse("0.2.0").unwrap());
        assert_eq!(release.artifact.install, InstallKind::AppImage);
        assert!(release.notes.is_none(), "empty notes become None");
        assert!(release.notes_url.is_none(), "empty URLs become None");
    }

    #[test]
    fn a_manifest_accepts_a_leading_v_and_an_absent_schema() {
        let text = manifest_json(
            "v0.2.0",
            "linux-x86_64",
            "https://releases.todoist.app/todoist.AppImage",
        )
        .replace("\"schema\": 1,", "");
        let manifest = parse_manifest(&text).unwrap();
        let release = select_release(
            &manifest,
            &Version::parse("0.1.0").unwrap(),
            "linux-x86_64",
            "stable",
        )
        .unwrap()
        .expect("a release");
        assert_eq!(release.version, Version::parse("0.2.0").unwrap());
    }

    #[test]
    fn the_manifest_signature_is_verified_before_parsing() {
        verify_manifest("test", SIGNATURE, PUBLIC_KEY).expect("the fixture verifies");
        let err = verify_manifest("tampered", SIGNATURE, PUBLIC_KEY).unwrap_err();
        assert!(err.to_string().contains("signature"), "{err}");
    }

    #[test]
    fn verification_accepts_the_known_minisign_fixture() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("artifact");
        fs::write(&path, b"test").unwrap();

        let artifact = Artifact {
            url: "https://releases.todoist.app/test".into(),
            signature: Some(SIGNATURE.into()),
            sha256: sha256_hex(b"test"),
            size: 4,
            install: InstallKind::AppImage,
        };

        verify_artifact(&path, &artifact, PUBLIC_KEY).expect("the fixture verifies");
    }

    #[test]
    fn verification_rejects_a_bad_signature_even_with_a_matching_digest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("artifact");
        fs::write(&path, b"test").unwrap();

        let mut artifact = Artifact {
            url: "https://releases.todoist.app/test".into(),
            signature: Some(SIGNATURE.into()),
            sha256: sha256_hex(b"test"),
            size: 4,
            install: InstallKind::AppImage,
        };
        // Keep the digest and size valid; only the signature is wrong.
        artifact.signature = Some(
            artifact
                .signature
                .as_deref()
                .expect("the fixture signature")
                .replacen("wLMD", "xLMD", 1),
        );

        let err = verify_artifact(&path, &artifact, PUBLIC_KEY).unwrap_err();
        assert!(err.to_string().contains("signature"), "{err}");
    }

    #[test]
    fn install_kinds_parse_from_the_manifest_names() {
        for (name, expected) in [
            ("macos-app-zip", InstallKind::MacosAppZip),
            ("macos-dmg", InstallKind::MacosDmg),
            ("macos-app-tar", InstallKind::MacosAppTar),
            ("windows-nsis", InstallKind::WindowsNsis),
            ("windows-msi", InstallKind::WindowsMsi),
            ("appimage", InstallKind::AppImage),
            ("deb", InstallKind::Deb),
            ("rpm", InstallKind::Rpm),
            ("something-new", InstallKind::Other),
        ] {
            let text = manifest_json("0.2.0", "linux-x86_64", "https://example.test/a").replace(
                "\"install\": \"appimage\"",
                &format!("\"install\": \"{name}\""),
            );
            let manifest = parse_manifest(&text).unwrap();
            assert_eq!(
                manifest.platforms["linux-x86_64"].install, expected,
                "{name}"
            );
        }
    }

    #[test]
    fn verification_rejects_a_tampered_file_size_and_digest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("artifact");
        fs::write(&path, b"tent").unwrap();

        let artifact = Artifact {
            url: "https://releases.todoist.app/test".into(),
            signature: Some(SIGNATURE.into()),
            sha256: sha256_hex(b"test"),
            size: 4,
            install: InstallKind::AppImage,
        };

        let err = verify_artifact(&path, &artifact, PUBLIC_KEY).unwrap_err();
        assert!(err.to_string().contains("SHA-256"), "{err}");

        let mut wrong_size = artifact.clone();
        wrong_size.size = 5;
        let err = verify_artifact(&path, &wrong_size, PUBLIC_KEY).unwrap_err();
        assert!(err.to_string().contains("bytes"), "{err}");
    }

    #[test]
    fn signed_version_reads_the_trusted_comment_token() {
        assert_eq!(
            signed_version("timestamp:1\tfile:todoist.AppImage\tversion:0.2.0"),
            Some("0.2.0")
        );
        assert_eq!(signed_version("timestamp:1\tprehashed"), None);
        assert_eq!(signed_version("version:"), None);
    }

    #[test]
    fn self_install_is_linux_appimage_only() {
        assert!(supports_self_install(InstallKind::AppImage, "linux", true));
        assert!(!supports_self_install(
            InstallKind::AppImage,
            "linux",
            false
        ));
        assert!(!supports_self_install(InstallKind::AppImage, "macos", true));
        assert!(!supports_self_install(
            InstallKind::WindowsNsis,
            "windows",
            false
        ));
        assert!(!supports_self_install(InstallKind::Deb, "linux", true));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn elf_magic_is_checked_before_install() {
        let dir = tempfile::tempdir().unwrap();
        let elf = dir.path().join("todoist.AppImage");
        std::fs::write(&elf, b"\x7fELFrest").unwrap();
        assert!(is_elf(&elf).unwrap());

        let text = dir.path().join("not-an-appimage");
        std::fs::write(&text, b"not an elf").unwrap();
        assert!(!is_elf(&text).unwrap());
    }

    #[test]
    fn replace_with_backup_keeps_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("todoist.AppImage");
        let staged = dir.path().join(".todoist.AppImage.new");
        let backup = dir.path().join("todoist.AppImage.old");
        fs::write(&target, b"old").unwrap();
        fs::write(&staged, b"new").unwrap();

        replace_with_backup(&staged, &target, &backup).unwrap();

        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(fs::read(&backup).unwrap(), b"old");
        assert!(!staged.exists());
    }

    #[test]
    fn state_transitions_cover_check_download_and_install() {
        let release = Release {
            version: Version::parse("0.2.0").unwrap(),
            pub_date: None,
            notes: None,
            notes_url: None,
            mandatory: false,
            artifact: Artifact {
                url: "https://releases.todoist.app/todoist.AppImage".into(),
                signature: Some(SIGNATURE.into()),
                sha256: "a".repeat(64),
                size: 10,
                install: InstallKind::AppImage,
            },
        };

        let mut state = UpdateState::Idle;
        state.apply(
            UpdateEvent::CheckFinished {
                result: Ok(Some(release.clone())),
                manual: true,
            },
            1_000,
        );
        assert!(matches!(state, UpdateState::Available { .. }));

        state.apply(
            UpdateEvent::DownloadStarted {
                release: release.clone(),
            },
            1_000,
        );
        assert_eq!(
            state,
            UpdateState::Downloading {
                release: release.clone(),
                downloaded: 0,
                total: 10
            }
        );

        state.apply(
            UpdateEvent::DownloadProgress {
                downloaded: 4,
                total: 10,
            },
            1_000,
        );
        assert_eq!(
            state,
            UpdateState::Downloading {
                release: release.clone(),
                downloaded: 4,
                total: 10
            }
        );

        state.apply(
            UpdateEvent::Verifying {
                release: release.clone(),
            },
            1_000,
        );
        assert!(matches!(state, UpdateState::Verifying { .. }));

        state.apply(
            UpdateEvent::DownloadFinished {
                result: Ok((release.clone(), PathBuf::from("/tmp/todoist.AppImage"))),
            },
            1_000,
        );
        assert!(matches!(state, UpdateState::ReadyToInstall { .. }));

        state.apply(
            UpdateEvent::InstallFinished {
                result: Ok(InstallOutcome::Relaunched),
            },
            1_000,
        );
        assert_eq!(state, UpdateState::Idle);
    }

    #[test]
    fn a_deferred_update_returns_after_its_window() {
        let release = Release {
            version: Version::parse("0.2.0").unwrap(),
            pub_date: None,
            notes: None,
            notes_url: None,
            mandatory: false,
            artifact: Artifact {
                url: "https://releases.todoist.app/todoist.AppImage".into(),
                signature: Some(SIGNATURE.into()),
                sha256: "a".repeat(64),
                size: 10,
                install: InstallKind::AppImage,
            },
        };
        let mut state = UpdateState::Deferred {
            release,
            until_ms: 5_000,
        };

        assert!(!state.wake_deferred(4_999));
        assert!(state.wake_deferred(5_000));
        assert!(matches!(state, UpdateState::Available { .. }));
    }

    #[test]
    fn a_failed_check_is_reported_and_a_later_success_replaces_it() {
        let mut state = UpdateState::Idle;
        state.apply(
            UpdateEvent::CheckFinished {
                result: Err("offline".into()),
                manual: true,
            },
            1_000,
        );
        assert_eq!(
            state,
            UpdateState::Failed {
                message: "offline".into(),
                manual: true
            }
        );

        state.apply(
            UpdateEvent::CheckFinished {
                result: Ok(None),
                manual: true,
            },
            2_000,
        );
        assert_eq!(
            state,
            UpdateState::UpToDate {
                checked_at_ms: 2_000,
                manual: true
            }
        );
    }

    #[test]
    fn not_configured_never_accepts_an_empty_key() {
        assert!(!CONFIG.is_configured());
        assert_eq!(UpdateState::initial(), UpdateState::NotConfigured);

        let url = "https://releases.todoist.app/stable/latest.json";
        assert!(
            !Config {
                manifest_url: url,
                public_key: "",
                channel: "stable"
            }
            .is_configured()
        );
        assert!(
            !Config {
                manifest_url: url,
                public_key: "not-a-key",
                channel: "stable"
            }
            .is_configured()
        );
        assert!(
            !Config {
                manifest_url: "http://releases.todoist.app/latest.json",
                public_key: PUBLIC_KEY,
                channel: "stable"
            }
            .is_configured(),
            "plain HTTP is never accepted"
        );
        assert!(
            Config {
                manifest_url: url,
                public_key: PUBLIC_KEY,
                channel: "stable"
            }
            .is_configured()
        );
    }

    #[test]
    fn a_full_minisign_public_key_file_is_accepted() {
        let full = format!("untrusted comment: minisign public key\n{PUBLIC_KEY}\n");
        assert!(parse_public_key(&full).is_ok());
        assert!(parse_public_key(PUBLIC_KEY).is_ok());
    }
}
