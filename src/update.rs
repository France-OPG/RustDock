//! Mises à jour : vérification des releases GitHub (`France-OPG/RustDock`), téléchargement
//! de l'exécutable joint à la release et installation par auto-remplacement puis redémarrage.
//!
//! Les versions suivent le schéma `majeur.mineur.correctif` (ex. `0.0.1`). Le dernier chiffre
//! avance à chaque commit ; les deux premiers sont fixés par l'auteur du projet.

use std::cmp::Ordering;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::config::Language;
use crate::platform;
use crate::util::pick;

/// Page GitHub du projet (toutes les mises à jour y sont publiées).
pub const GITHUB_REPO: &str = "https://github.com/France-OPG/RustDock";
/// Page des releases GitHub.
pub const GITHUB_RELEASES: &str = "https://github.com/France-OPG/RustDock/releases";
/// API GitHub de la dernière release publiée.
pub const DEFAULT_API_URL: &str =
    "https://api.github.com/repos/France-OPG/RustDock/releases/latest";
/// Version compilée (Cargo.toml, `majeur.mineur.correctif`).
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Intervalle de vérification automatique : 30 minutes.
pub const CHECK_INTERVAL_MS: u32 = 30 * 60 * 1000;

/// URL de l'API : `RUSTDOCK_UPDATE_API_URL` permet de pointer vers un serveur de test local.
pub fn api_url() -> String {
    if let Ok(u) = std::env::var("RUSTDOCK_UPDATE_API_URL") {
        let u = u.trim();
        if u.starts_with("http://") || u.starts_with("https://") {
            return u.to_string();
        }
    }
    DEFAULT_API_URL.to_string()
}

/// Analyse une version `majeur.mineur.correctif` (préfixe `v` et suffixe `-beta` tolérés).
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim();
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    let core = s.split(['-', '+', ' ']).next().unwrap_or(s);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Version normalisée `x.y.z` à partir d'un tag GitHub (`v0.0.2` → `0.0.2`).
pub fn normalize_version(s: &str) -> Option<String> {
    parse_version(s).map(|(a, b, c)| format!("{a}.{b}.{c}"))
}

pub fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    Some(parse_version(a)?.cmp(&parse_version(b)?))
}

/// Vrai si `candidate` est strictement plus récente que `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!(compare_versions(candidate, current), Some(Ordering::Greater))
}

/// Informations utiles d'une release GitHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Version normalisée sans préfixe `v` (ex. `0.0.2`).
    pub version: String,
    /// Tag brut de la release (ex. `v0.0.2`).
    pub tag: String,
    /// Titre de la release (ou le tag s'il est vide).
    pub title: String,
    /// Notes de version (Markdown).
    pub notes: String,
    /// Page GitHub de la release.
    pub html_url: String,
    /// Date de publication ISO 8601.
    pub published_at: String,
    /// URL de téléchargement de l'exécutable joint (`RustDock.exe` ou premier `.exe`).
    pub asset_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckError {
    /// Le dépôt n'a encore aucune release publiée (HTTP 404).
    NoRelease,
    Network(String),
    Http(u32),
    Parse(String),
    InvalidFile,
    /// La release ne contient pas d'exécutable à installer.
    NotAvailable,
    Io(String),
}

impl CheckError {
    pub fn message(&self, lang: Language) -> String {
        match self {
            CheckError::NoRelease => pick(
                lang,
                "Aucune release n'est publiée sur GitHub pour l'instant.",
                "No release has been published on GitHub yet.",
            )
            .to_string(),
            CheckError::Network(_) => pick(
                lang,
                "Impossible de contacter GitHub (vérifiez votre connexion).",
                "Could not reach GitHub (check your connection).",
            )
            .to_string(),
            CheckError::Http(code) => match lang {
                Language::Fr => format!("GitHub a répondu avec le code HTTP {code}."),
                Language::En => format!("GitHub answered with HTTP status {code}."),
            },
            CheckError::Parse(_) => pick(
                lang,
                "La réponse de GitHub est illisible.",
                "GitHub's response could not be read.",
            )
            .to_string(),
            CheckError::InvalidFile => pick(
                lang,
                "Le fichier téléchargé n'est pas un exécutable Windows valide.",
                "The downloaded file is not a valid Windows executable.",
            )
            .to_string(),
            CheckError::NotAvailable => pick(
                lang,
                "Cette release ne contient pas d'exécutable à installer.",
                "This release does not include an executable to install.",
            )
            .to_string(),
            CheckError::Io(_) => pick(
                lang,
                "Impossible d'enregistrer le fichier de mise à jour.",
                "Could not write the update file.",
            )
            .to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    /// Une version plus récente est publiée.
    Update(ReleaseInfo),
    /// La version installée est la dernière publiée.
    UpToDate(ReleaseInfo),
}

/// Extrait les informations d'une release depuis le JSON de l'API GitHub.
pub fn parse_release(json: &str) -> Result<ReleaseInfo, CheckError> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| CheckError::Parse(e.to_string()))?;
    let tag = v
        .get("tag_name")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CheckError::Parse("tag_name manquant".to_string()))?;
    let version = normalize_version(tag)
        .ok_or_else(|| CheckError::Parse(format!("version invalide : {tag}")))?;
    let title = v
        .get("name")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(tag)
        .to_string();
    let notes = v
        .get("body")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let html_url = v
        .get("html_url")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| s.starts_with("http"))
        .unwrap_or(GITHUB_RELEASES)
        .to_string();
    let published_at = v
        .get("published_at")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let assets: Vec<&serde_json::Value> = v
        .get("assets")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let asset_info = |a: &serde_json::Value| -> Option<(String, String, u64)> {
        let name = a.get("name").and_then(|x| x.as_str())?.to_string();
        let url = a
            .get("browser_download_url")
            .and_then(|x| x.as_str())?
            .to_string();
        if !url.starts_with("http") {
            return None;
        }
        let size = a.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
        Some((name, url, size))
    };
    // Préférence : l'exécutable nommé exactement « RustDock.exe » (mise à jour directe),
    // sinon le premier « .exe » qui n'est ni le setup ni le désinstalleur.
    let pick_asset = assets
        .iter()
        .filter_map(|a| asset_info(a))
        .find(|(name, _, _)| name.eq_ignore_ascii_case("RustDock.exe"))
        .or_else(|| {
            assets
                .iter()
                .filter_map(|a| asset_info(a))
                .find(|(name, _, _)| {
                    let n = name.to_ascii_lowercase();
                    n.ends_with(".exe") && !n.contains("setup") && !n.contains("uninstall")
                })
        });
    let (asset_name, asset_url, asset_size) = match pick_asset {
        Some((n, u, s)) => (Some(n), Some(u), s),
        None => (None, None, 0),
    };
    Ok(ReleaseInfo {
        version,
        tag: tag.to_string(),
        title,
        notes,
        html_url,
        published_at,
        asset_url,
        asset_name,
        asset_size,
    })
}

/// Interroge une URL d'API GitHub et compare la release à la version installée.
pub fn check_url(url: &str) -> Result<CheckOutcome, CheckError> {
    let resp = platform::http_get(url).map_err(CheckError::Network)?;
    match resp.status {
        404 => return Err(CheckError::NoRelease),
        200 => {}
        s => return Err(CheckError::Http(s)),
    }
    let text = String::from_utf8_lossy(&resp.body);
    let rel = parse_release(&text)?;
    if is_newer(&rel.version, CURRENT_VERSION) {
        Ok(CheckOutcome::Update(rel))
    } else {
        Ok(CheckOutcome::UpToDate(rel))
    }
}

/// Vérifie la dernière release publiée sur GitHub (ou sur l'URL de test surchargée).
pub fn check_latest() -> Result<CheckOutcome, CheckError> {
    check_url(&api_url())
}

/// Télécharge l'exécutable de la release dans `dir/RustDock-<version>.exe` et vérifie
/// qu'il s'agit bien d'un binaire Windows (en-tête `MZ`).
pub fn download_to(release: &ReleaseInfo, dir: &Path) -> Result<PathBuf, CheckError> {
    let url = release.asset_url.as_ref().ok_or(CheckError::NotAvailable)?;
    let resp = platform::http_get(url).map_err(CheckError::Network)?;
    if resp.status != 200 {
        return Err(CheckError::Http(resp.status));
    }
    if resp.body.len() < 64 || &resp.body[..2] != b"MZ" {
        return Err(CheckError::InvalidFile);
    }
    if release.asset_size > 0 && resp.body.len() as u64 != release.asset_size {
        return Err(CheckError::InvalidFile);
    }
    std::fs::create_dir_all(dir).map_err(|e| CheckError::Io(e.to_string()))?;
    let dest = dir.join(format!("RustDock-{}.exe", release.version));
    let tmp = dir.join(format!("RustDock-{}.exe.tmp", release.version));
    std::fs::write(&tmp, &resp.body).map_err(|e| CheckError::Io(e.to_string()))?;
    std::fs::rename(&tmp, &dest).map_err(|e| CheckError::Io(e.to_string()))?;
    Ok(dest)
}

/// Message envoyé par les fils de fond vers la fenêtre du dock.
pub enum UpdateMsg {
    Checked(Result<CheckOutcome, CheckError>),
    Downloaded {
        release: ReleaseInfo,
        result: Result<PathBuf, CheckError>,
    },
}

/// État de la mise à jour, affiché dans l'onglet À propos.
#[derive(Clone, Debug)]
pub enum UpdateStatus {
    Idle,
    Checking,
    Downloading { release: ReleaseInfo },
    Installing { release: ReleaseInfo },
    UpToDate { version: String, checked_at: String },
    Available { release: ReleaseInfo, checked_at: String },
    NoRelease { checked_at: String },
    Failed { error: CheckError, checked_at: String },
}

impl UpdateStatus {
    /// Une vérification, un téléchargement ou une installation est en cours.
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            UpdateStatus::Checking | UpdateStatus::Downloading { .. } | UpdateStatus::Installing { .. }
        )
    }

    /// Release disponible (état « mise à jour disponible » uniquement).
    pub fn available(&self) -> Option<&ReleaseInfo> {
        match self {
            UpdateStatus::Available { release, .. } => Some(release),
            _ => None,
        }
    }
}

/// Lance la vérification en arrière-plan ; prévient la fenêtre `hwnd` via `wake_msg`.
pub fn spawn_check(tx: Sender<UpdateMsg>, hwnd: isize, wake_msg: u32) {
    std::thread::spawn(move || {
        let res = check_latest();
        let _ = tx.send(UpdateMsg::Checked(res));
        wake(hwnd, wake_msg);
    });
}

/// Lance le téléchargement de la release en arrière-plan.
pub fn spawn_download(
    tx: Sender<UpdateMsg>,
    hwnd: isize,
    wake_msg: u32,
    release: ReleaseInfo,
    dir: PathBuf,
) {
    std::thread::spawn(move || {
        let result = download_to(&release, &dir);
        let _ = tx.send(UpdateMsg::Downloaded { release, result });
        wake(hwnd, wake_msg);
    });
}

fn wake(hwnd: isize, wake_msg: u32) {
    unsafe {
        let _ = PostMessageW(HWND(hwnd as *mut c_void), wake_msg, WPARAM(0), LPARAM(0));
    }
}

/// Nom de l'ancien exécutable conservé le temps du remplacement.
pub fn old_exe_path(current: &Path) -> PathBuf {
    current.with_extension("old.exe")
}

/// Supprime l'ancien exécutable laissé par une mise à jour précédente.
pub fn cleanup_old_executable() {
    if let Ok(current) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_exe_path(&current));
    }
}

/// Installe l'exécutable téléchargé : renomme l'exécutable courant en `.old.exe`, copie le
/// nouveau à sa place, puis démarre la nouvelle version avec les mêmes arguments et
/// `--after-update <pid>` (elle attend la libération du mutex d'instance unique).
/// L'appelant doit quitter le processus juste après un `Ok`.
pub fn install_update(downloaded: &Path) -> Result<PathBuf, CheckError> {
    let current = std::env::current_exe().map_err(|e| CheckError::Io(e.to_string()))?;
    if !downloaded.is_file() {
        return Err(CheckError::InvalidFile);
    }
    let old = old_exe_path(&current);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&current, &old).map_err(|e| CheckError::Io(e.to_string()))?;
    if let Err(e) = std::fs::copy(downloaded, &current) {
        let _ = std::fs::rename(&old, &current);
        return Err(CheckError::Io(e.to_string()));
    }
    let mut cmd = Command::new(&current);
    cmd.args(std::env::args_os().skip(1));
    cmd.arg("--after-update").arg(std::process::id().to_string());
    if let Ok(cwd) = std::env::current_dir() {
        cmd.current_dir(cwd);
    }
    match cmd.spawn() {
        Ok(_) => {
            let _ = std::fs::remove_file(downloaded);
            Ok(current)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&current);
            let _ = std::fs::rename(&old, &current);
            Err(CheckError::Io(e.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn serve_once(status: &str, content_type: &str, body: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().unwrap();
        let status = status.to_string();
        let ct = content_type.to_string();
        let handle = std::thread::spawn(move || {
            if let Ok((mut sock, _)) = listener.accept() {
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf);
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(&body);
                let _ = sock.flush();
            }
        });
        (format!("http://{addr}/releases/latest"), handle)
    }

    #[test]
    fn version_parsing_and_comparison() {
        assert_eq!(parse_version("0.0.1"), Some((0, 0, 1)));
        assert_eq!(parse_version("v0.2.3"), Some((0, 2, 3)));
        assert_eq!(parse_version("1.0.0-beta.1"), Some((1, 0, 0)));
        assert_eq!(parse_version("0.0"), Some((0, 0, 0)));
        assert_eq!(parse_version("abc"), None);
        assert_eq!(parse_version("0.0.1.2"), None);
        assert_eq!(normalize_version("v0.0.12"), Some("0.0.12".to_string()));
        assert_eq!(compare_versions("0.0.2", "0.0.1"), Some(Ordering::Greater));
        assert_eq!(compare_versions("0.0.10", "0.0.9"), Some(Ordering::Greater));
        assert_eq!(compare_versions("0.0.1", "0.0.1"), Some(Ordering::Equal));
        assert_eq!(compare_versions("0.1.0", "0.0.9"), Some(Ordering::Greater));
        assert_eq!(compare_versions("1.0.0", "0.9.9"), Some(Ordering::Greater));
        assert_eq!(compare_versions("0.0.1", "0.0.2"), Some(Ordering::Less));
        assert!(is_newer("v0.0.2", "0.0.1"));
        assert!(!is_newer("0.0.1", "0.0.1"));
        assert!(!is_newer("0.0.0", "0.0.1"));
        assert!(!is_newer("bidon", "0.0.1"));
        assert_eq!(CURRENT_VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn release_json_picks_rustdock_exe_and_reads_metadata() {
        let json = r#"{
            "tag_name": "v0.0.2",
            "name": "RustDock 0.0.2",
            "body": "  Corrections et nouveautés  ",
            "html_url": "https://github.com/France-OPG/RustDock/releases/tag/v0.0.2",
            "published_at": "2026-12-27T10:00:00Z",
            "assets": [
                { "name": "notes.txt", "browser_download_url": "https://example.test/notes.txt", "size": 12 },
                { "name": "Autre.exe", "browser_download_url": "https://example.test/autre.exe", "size": 100 },
                { "name": "rustdock.exe", "browser_download_url": "https://example.test/rustdock.exe", "size": 2600000 }
            ]
        }"#;
        let rel = parse_release(json).unwrap();
        assert_eq!(rel.version, "0.0.2");
        assert_eq!(rel.tag, "v0.0.2");
        assert_eq!(rel.title, "RustDock 0.0.2");
        assert_eq!(rel.notes, "Corrections et nouveautés");
        assert_eq!(rel.html_url, "https://github.com/France-OPG/RustDock/releases/tag/v0.0.2");
        assert_eq!(rel.asset_name.as_deref(), Some("rustdock.exe"));
        assert_eq!(rel.asset_url.as_deref(), Some("https://example.test/rustdock.exe"));
        assert_eq!(rel.asset_size, 2_600_000);

        // Sans RustDock.exe : premier .exe trouvé ; sans .exe : aucun asset.
        let json2 = r#"{"tag_name":"0.1.0","assets":[
            {"name":"Autre.exe","browser_download_url":"https://example.test/autre.exe","size":5},
            {"name":"lisezmoi.md","browser_download_url":"https://example.test/l.md","size":5}]}"#;
        let rel2 = parse_release(json2).unwrap();
        assert_eq!(rel2.version, "0.1.0");
        assert_eq!(rel2.asset_name.as_deref(), Some("Autre.exe"));
        assert_eq!(rel2.title, "0.1.0");
        assert_eq!(rel2.html_url, GITHUB_RELEASES);
        let json3 = r#"{"tag_name":"v0.0.9","assets":[{"name":"lisezmoi.md","browser_download_url":"https://example.test/l.md"}]}"#;
        let rel3 = parse_release(json3).unwrap();
        assert!(rel3.asset_url.is_none());
        // Une release qui ne joint que le setup et/ou le désinstalleur n'est pas téléchargée
        // comme exécutable de mise à jour directe (la page GitHub de la release s'ouvre).
        let json4 = r#"{"tag_name":"v0.0.9","assets":[
            {"name":"RustDock-Setup-0.0.9.exe","browser_download_url":"https://example.test/setup.exe","size":10},
            {"name":"RustDock-Uninstall.exe","browser_download_url":"https://example.test/uninstall.exe","size":10}]}"#;
        let rel4 = parse_release(json4).unwrap();
        assert!(rel4.asset_url.is_none());
        // Quand RustDock.exe et le setup sont tous deux joints, la mise à jour directe choisit RustDock.exe.
        let json5 = r#"{"tag_name":"v0.0.9","assets":[
            {"name":"RustDock-Setup-0.0.9.exe","browser_download_url":"https://example.test/setup.exe","size":10},
            {"name":"RustDock.exe","browser_download_url":"https://example.test/rustdock.exe","size":20}]}"#;
        let rel5 = parse_release(json5).unwrap();
        assert_eq!(rel5.asset_name.as_deref(), Some("RustDock.exe"));
        // JSON invalide ou sans tag : erreur de parsing.
        assert!(matches!(parse_release("{}"), Err(CheckError::Parse(_))));
        assert!(matches!(parse_release("pas du json"), Err(CheckError::Parse(_))));
        assert!(matches!(parse_release(r#"{"tag_name":"v1"}"#), Ok(r) if r.version == "1.0.0"));
    }

    #[test]
    fn http_check_handles_update_uptodate_and_no_release() {
        let new_json = r#"{"tag_name":"v99.0.0","name":"Test","body":"note","html_url":"https://github.com/France-OPG/RustDock/releases/tag/v99.0.0","assets":[]}"#;
        let (url, h) = serve_once("200 OK", "application/json", new_json.as_bytes().to_vec());
        let out = check_url(&url).unwrap();
        let h2 = h;
        h2.join().unwrap();
        match out {
            CheckOutcome::Update(r) => assert_eq!(r.version, "99.0.0"),
            other => panic!("attendu Update, obtenu {other:?}"),
        }

        let old_json = format!(
            r#"{{"tag_name":"v{}","name":"Actuelle","assets":[]}}"#,
            CURRENT_VERSION
        );
        let (url, h) = serve_once("200 OK", "application/json", old_json.into_bytes());
        let out = check_url(&url).unwrap();
        h.join().unwrap();
        assert!(matches!(out, CheckOutcome::UpToDate(r) if r.version == CURRENT_VERSION));

        let (url, h) = serve_once("404 Not Found", "application/json", b"{\"message\":\"Not Found\"}".to_vec());
        let err = check_url(&url).unwrap_err();
        h.join().unwrap();
        assert_eq!(err, CheckError::NoRelease);

        let (url, h) = serve_once("500 Oops", "text/plain", b"erreur".to_vec());
        let err = check_url(&url).unwrap_err();
        h.join().unwrap();
        assert_eq!(err, CheckError::Http(500));
    }

    #[test]
    fn download_writes_exe_and_rejects_invalid_files() {
        let dir = std::env::temp_dir().join(format!("rustdock-test-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut fake_exe = vec![b'M', b'Z'];
        fake_exe.resize(128, 0x90);
        let (url, h) = serve_once("200 OK", "application/octet-stream", fake_exe.clone());
        let rel = ReleaseInfo {
            version: "9.9.9".to_string(),
            tag: "v9.9.9".to_string(),
            title: "Test".to_string(),
            notes: String::new(),
            html_url: GITHUB_RELEASES.to_string(),
            published_at: String::new(),
            asset_url: Some(url),
            asset_name: Some("RustDock.exe".to_string()),
            asset_size: fake_exe.len() as u64,
        };
        let path = download_to(&rel, &dir).unwrap();
        h.join().unwrap();
        assert!(path.ends_with("RustDock-9.9.9.exe"));
        assert_eq!(std::fs::read(&path).unwrap(), fake_exe);

        let (url, h) = serve_once("200 OK", "text/html", b"<html>pas un exe</html>".to_vec());
        let rel2 = ReleaseInfo {
            asset_url: Some(url),
            asset_size: 0,
            ..rel.clone()
        };
        let err = download_to(&rel2, &dir).unwrap_err();
        h.join().unwrap();
        assert_eq!(err, CheckError::InvalidFile);

        // Taille annoncée différente : fichier tronqué refusé.
        let (url, h) = serve_once("200 OK", "application/octet-stream", fake_exe.clone());
        let rel3 = ReleaseInfo {
            asset_url: Some(url),
            asset_size: 9999,
            ..rel.clone()
        };
        let err = download_to(&rel3, &dir).unwrap_err();
        h.join().unwrap();
        assert_eq!(err, CheckError::InvalidFile);

        // Release sans exécutable.
        let rel4 = ReleaseInfo {
            asset_url: None,
            ..rel
        };
        assert_eq!(download_to(&rel4, &dir).unwrap_err(), CheckError::NotAvailable);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn error_messages_are_localized_and_old_path_is_derived() {
        let fr = CheckError::NoRelease.message(Language::Fr);
        let en = CheckError::NoRelease.message(Language::En);
        assert!(fr.contains("release"));
        assert!(en.contains("release"));
        assert_ne!(fr, en);
        assert!(CheckError::Http(503).message(Language::Fr).contains("503"));
        assert!(CheckError::Http(503).message(Language::En).contains("503"));
        assert!(CheckError::NotAvailable.message(Language::Fr).contains("exécutable"));
        assert_eq!(old_exe_path(Path::new(r"C:\App\RustDock.exe")), PathBuf::from(r"C:\App\RustDock.old.exe"));
        assert!(!UpdateStatus::Idle.is_busy());
        assert!(UpdateStatus::Checking.is_busy());
        assert!(UpdateStatus::Available {
            release: ReleaseInfo {
                version: "0.0.2".into(),
                tag: "v0.0.2".into(),
                title: String::new(),
                notes: String::new(),
                html_url: String::new(),
                published_at: String::new(),
                asset_url: None,
                asset_name: None,
                asset_size: 0,
            },
            checked_at: "12:00".into(),
        }
        .available()
        .is_some());
    }
}
