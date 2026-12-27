//! Programme d'installation / mise à jour / désinstallation de RustDock.
//!
//! Ce binaire est le « stub » : `tools/build-setup.ps1` lui ajoute l'exécutable
//! `RustDock.exe` (payload) suivi d'une remorque de 20 octets
//! (`RDSETUP2` + longueur u64 LE + somme FNV-1a u32 LE) pour produire un setup
//! autonome `dist\RustDock-Setup-<version>.exe`.
//!
//! - Si RustDock n'est pas installé : installation dans
//!   `%LOCALAPPDATA%\Programs\RustDock`, raccourcis (menu Démarrer, Bureau en option),
//!   entrée « Applications et fonctionnalités » et copie du désinstalleur.
//! - Si RustDock est déjà installé : mise à jour sur place (l'ancien processus est arrêté,
//!   l'exécutable est remplacé, la configuration `%APPDATA%\RustDock` est conservée) puis
//!   relance.
//! - Copié en `RustDock-Uninstall.exe` dans le dossier d'installation (ou lancé avec
//!   `--uninstall`) : désinstallation (raccourcis, registre, fichiers), la configuration
//!   est conservée sauf avec `--purge-config` / case cochée.
//!
//! Options silencieuses (tests, déploiement) : `--silent`, `--no-launch`,
//! `--install-dir <chemin>`, `--no-shortcuts`, `--no-registry`, `--desktop-shortcut`,
//! `--no-desktop-shortcut`, `--purge-config`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::{c_void, OsStr};
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TRAILER_MAGIC: &[u8; 8] = b"RDSETUP2";
const TRAILER_LEN: usize = 20;
const APP_EXE: &str = "RustDock.exe";
const UNINSTALL_EXE: &str = "RustDock-Uninstall.exe";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RustDock";
const APP_KEY: &str = r"Software\RustDock";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const SETUP_CLASS: PCWSTR = w!("RustDockSetupWindow");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------------------------------------------------------------------------
// Utilitaires
// ---------------------------------------------------------------------------

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_os(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn paths_eq(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

fn log(msg: &str) {
    use std::io::Write;
    let p = std::env::temp_dir().join("RustDockSetup.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{msg}");
    }
}

// ---------------------------------------------------------------------------
// Payload auto-extractible (remorque)
// ---------------------------------------------------------------------------

pub fn fnv1a32(data: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &b in data {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Extrait le programme RustDock et le fichier setup complet depuis les octets du setup.
fn split_setup(data: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    if data.len() < TRAILER_LEN + 64 {
        return Err(
            "Données d'installation absentes : utilisez le fichier RustDock-Setup-<version>.exe complet."
                .to_string(),
        );
    }
    let t = &data[data.len() - TRAILER_LEN..];
    if &t[0..8] != TRAILER_MAGIC {
        return Err(
            "Ce fichier est le stub du setup sans programme RustDock joint.\nUtilisez dist\\RustDock-Setup-<version>.exe (généré par tools\\build-setup.ps1)."
                .to_string(),
        );
    }
    let len = u64::from_le_bytes(t[8..16].try_into().unwrap()) as usize;
    let sum = u32::from_le_bytes(t[16..20].try_into().unwrap());
    if len < 64 || len > data.len() - TRAILER_LEN {
        return Err("Longueur du programme jointe invalide.".to_string());
    }
    let start = data.len() - TRAILER_LEN - len;
    let payload = &data[start..start + len];
    if fnv1a32(payload) != sum {
        return Err("Le programme joint est corrompu (somme de contrôle invalide).".to_string());
    }
    if &payload[..2] != b"MZ" {
        return Err("Le programme joint n'est pas un exécutable Windows valide.".to_string());
    }
    Ok((payload.to_vec(), data.to_vec()))
}

// ---------------------------------------------------------------------------
// Chemins, registre, processus, raccourcis
// ---------------------------------------------------------------------------

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let item: IShellItem = SHGetKnownFolderItem(id, KF_FLAG_DEFAULT, None).ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let mut len = 0usize;
        while *pw.0.add(len) != 0 {
            len += 1;
        }
        let s = from_wide(std::slice::from_raw_parts(pw.0, len));
        CoTaskMemFree(Some(pw.0 as *const c_void));
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
}

fn default_install_dir() -> PathBuf {
    env_path("LOCALAPPDATA")
        .map(|p| p.join(r"Programs\RustDock"))
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\RustDock"))
}

fn programs_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_Programs).or_else(|| {
        env_path("APPDATA").map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs"))
    })
}

fn desktop_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_Desktop).or_else(|| env_path("USERPROFILE").map(|p| p.join("Desktop")))
}

fn config_dir() -> Option<PathBuf> {
    env_path("APPDATA").map(|p| p.join("RustDock"))
}

fn reg_get_str(subkey: &str, name: &str) -> Option<String> {
    let sub = wide(subkey);
    let nm = wide(name);
    let mut buf = [0u16; 2048];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            PCWSTR(nm.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut len),
        );
        if r == ERROR_SUCCESS {
            let n = (len as usize / 2).saturating_sub(1).min(buf.len());
            let s = from_wide(&buf[..n]);
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        } else {
            None
        }
    }
}

fn reg_set_str(subkey: &str, name: &str, value: &str) -> bool {
    unsafe {
        let mut key = HKEY::default();
        let sub = wide(subkey);
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let nm = wide(name);
        let v: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
        let ok = RegSetValueExW(key, PCWSTR(nm.as_ptr()), 0, REG_SZ, Some(bytes)) == ERROR_SUCCESS;
        let _ = RegCloseKey(key);
        ok
    }
}

fn reg_set_dword(subkey: &str, name: &str, value: u32) -> bool {
    unsafe {
        let mut key = HKEY::default();
        let sub = wide(subkey);
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let nm = wide(name);
        let bytes = value.to_le_bytes();
        let ok =
            RegSetValueExW(key, PCWSTR(nm.as_ptr()), 0, REG_DWORD, Some(&bytes)) == ERROR_SUCCESS;
        let _ = RegCloseKey(key);
        ok
    }
}

fn reg_delete_value(subkey: &str, name: &str) {
    unsafe {
        let mut key = HKEY::default();
        let sub = wide(subkey);
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut key,
        ) == ERROR_SUCCESS
        {
            let nm = wide(name);
            let _ = RegDeleteValueW(key, PCWSTR(nm.as_ptr()));
            let _ = RegCloseKey(key);
        }
    }
}

fn reg_delete_tree(subkey: &str) {
    unsafe {
        let sub = wide(subkey);
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()));
    }
}

/// Arrête les instances de RustDock lancées depuis le dossier d'installation ciblé.
fn kill_running_installed(exe: &Path) {
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W::default();
            pe.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let name = from_wide(&pe.szExeFile);
                    if name.eq_ignore_ascii_case(APP_EXE) || name.eq_ignore_ascii_case("rustdock.exe") {
                        if let Ok(h) = OpenProcess(
                            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                            false,
                            pe.th32ProcessID,
                        ) {
                            let mut buf = [0u16; 1024];
                            let mut len = buf.len() as u32;
                            if QueryFullProcessImageNameW(
                                h,
                                PROCESS_NAME_WIN32,
                                PWSTR(buf.as_mut_ptr()),
                                &mut len,
                            )
                            .is_ok()
                            {
                                let p = from_wide(&buf[..len as usize]);
                                if paths_eq(Path::new(&p), exe) {
                                    let _ = TerminateProcess(h, 1);
                                    let _ = WaitForSingleObject(h, 4000);
                                }
                            }
                            let _ = CloseHandle(h);
                        }
                    }
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
}

fn create_shortcut(lnk: &Path, target: &Path, workdir: &Path, description: &str) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let wt = wide_os(target.as_os_str());
        let ww = wide_os(workdir.as_os_str());
        let wd = wide(description);
        let _ = link.SetPath(PCWSTR(wt.as_ptr()));
        let _ = link.SetWorkingDirectory(PCWSTR(ww.as_ptr()));
        let _ = link.SetDescription(PCWSTR(wd.as_ptr()));
        let _ = link.SetIconLocation(PCWSTR(wt.as_ptr()), 0);
        let persist: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        if let Some(parent) = lnk.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let wl = wide_os(lnk.as_os_str());
        persist
            .Save(PCWSTR(wl.as_ptr()), BOOL(1))
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Plan d'installation / mise à jour / désinstallation
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Install,
    Update,
    Uninstall,
}

struct Plan {
    mode: Mode,
    install_dir: PathBuf,
    exe_path: PathBuf,
    uninstaller_path: PathBuf,
    payload: Vec<u8>,
    self_bytes: Vec<u8>,
    installed_version: Option<String>,
    desktop_shortcut: bool,
    launch: bool,
    purge_config: bool,
    no_shortcuts: bool,
    no_registry: bool,
}

impl Plan {
    fn install_or_update(&self) -> Result<(), String> {
        if self.payload.len() < 64 || &self.payload[..2] != b"MZ" {
            return Err("Le programme RustDock joint au setup est invalide.".to_string());
        }
        std::fs::create_dir_all(&self.install_dir).map_err(|e| {
            format!(
                "Impossible de créer le dossier d'installation « {} » : {e}",
                self.install_dir.display()
            )
        })?;
        kill_running_installed(&self.exe_path);

        // Remplacement atomique de l'exécutable : .new -> renommage de l'ancien -> .new en place.
        let tmp = self.install_dir.join("RustDock.exe.new");
        let old = self.install_dir.join("RustDock.old.exe");
        std::fs::write(&tmp, &self.payload)
            .map_err(|e| format!("Impossible d'écrire le nouveau RustDock.exe : {e}"))?;
        let _ = std::fs::remove_file(&old);
        if self.exe_path.exists() {
            std::fs::rename(&self.exe_path, &old)
                .map_err(|e| format!("Impossible de remplacer RustDock.exe (fichier utilisé ?) : {e}"))?;
        }
        if let Err(e) = std::fs::rename(&tmp, &self.exe_path) {
            let _ = std::fs::rename(&old, &self.exe_path);
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("Impossible d'installer RustDock.exe : {e}"));
        }
        let _ = std::fs::remove_file(&old);

        // Copie du setup lui-même comme désinstalleur (avec son payload).
        if !self.self_bytes.is_empty() {
            std::fs::write(&self.uninstaller_path, &self.self_bytes)
                .map_err(|e| format!("Impossible d'écrire le désinstalleur : {e}"))?;
        }

        // Raccourcis.
        if !self.no_shortcuts {
            let start_lnk = programs_dir().map(|d| d.join("RustDock.lnk"));
            let desk_lnk = desktop_dir().map(|d| d.join("RustDock.lnk"));
            if let Some(lnk) = &start_lnk {
                if let Err(e) = create_shortcut(lnk, &self.exe_path, &self.install_dir, "RustDock - dock Windows natif") {
                    log(&format!("raccourci menu Démarrer impossible : {e}"));
                }
            }
            let write_desktop = self.mode == Mode::Install && self.desktop_shortcut
                || self.mode == Mode::Update
                    && (self.desktop_shortcut
                        || desk_lnk.as_ref().map(|p| p.is_file()).unwrap_or(false));
            if write_desktop {
                if let Some(lnk) = &desk_lnk {
                    if let Err(e) = create_shortcut(lnk, &self.exe_path, &self.install_dir, "RustDock - dock Windows natif") {
                        log(&format!("raccourci Bureau impossible : {e}"));
                    }
                }
            }
        }

        // Entrée « Applications et fonctionnalités » + clé applicative.
        if !self.no_registry {
            let exe_str = self.exe_path.to_string_lossy().to_string();
            let dir_str = self.install_dir.to_string_lossy().to_string();
            let uninstaller_str = self.uninstaller_path.to_string_lossy().to_string();
            let uninst_cmd = format!("\"{uninstaller_str}\" --uninstall");
            let quiet_cmd = format!("\"{uninstaller_str}\" --uninstall --silent");
            let icon = format!("{exe_str},0");
            let lt = unsafe { GetLocalTime() };
            let date = format!("{:04}{:02}{:02}", lt.wYear, lt.wMonth, lt.wDay);
            let size_kb = ((self.payload.len() + self.self_bytes.len()) / 1024).max(1) as u32;
            reg_set_str(UNINSTALL_KEY, "DisplayName", "RustDock");
            reg_set_str(UNINSTALL_KEY, "DisplayVersion", VERSION);
            reg_set_str(UNINSTALL_KEY, "Publisher", "France-OPG");
            reg_set_str(UNINSTALL_KEY, "DisplayIcon", &icon);
            reg_set_str(UNINSTALL_KEY, "InstallLocation", &dir_str);
            reg_set_str(UNINSTALL_KEY, "InstallDate", &date);
            reg_set_str(UNINSTALL_KEY, "UninstallString", &uninst_cmd);
            reg_set_str(UNINSTALL_KEY, "QuietUninstallString", &quiet_cmd);
            reg_set_str(UNINSTALL_KEY, "URLInfoAbout", "https://rustdock.fopg.fr");
            reg_set_str(
                UNINSTALL_KEY,
                "URLUpdateInfo",
                "https://github.com/France-OPG/RustDock/releases",
            );
            reg_set_str(UNINSTALL_KEY, "HelpLink", "https://github.com/France-OPG/RustDock");
            reg_set_str(
                UNINSTALL_KEY,
                "Comments",
                "Dock Windows natif en Rust - projet France-OPG (fopg.fr / rustdock.fopg.fr)",
            );
            reg_set_dword(UNINSTALL_KEY, "NoModify", 1);
            reg_set_dword(UNINSTALL_KEY, "NoRepair", 1);
            reg_set_dword(UNINSTALL_KEY, "EstimatedSize", size_kb);
            reg_set_str(APP_KEY, "InstallDir", &dir_str);
            reg_set_str(APP_KEY, "Version", VERSION);
        }

        if self.launch {
            Command::new(&self.exe_path)
                .current_dir(&self.install_dir)
                .spawn()
                .map_err(|e| {
                    format!(
                        "RustDock {} est installé, mais son lancement a échoué : {e}",
                        VERSION
                    )
                })?;
        }
        Ok(())
    }

    fn uninstall(&self) -> Result<(), String> {
        kill_running_installed(&self.exe_path);
        if let Some(dir) = programs_dir() {
            let _ = std::fs::remove_file(dir.join("RustDock.lnk"));
        }
        if let Some(dir) = desktop_dir() {
            let _ = std::fs::remove_file(dir.join("RustDock.lnk"));
        }
        if !self.no_registry {
            reg_delete_tree(UNINSTALL_KEY);
            reg_delete_tree(APP_KEY);
            reg_delete_value(RUN_KEY, "RustDock");
        }
        // Fichiers du programme (quelques tentatives si le processus vient d'être arrêté).
        for name in [
            APP_EXE,
            "RustDock.old.exe",
            "RustDock.exe.new",
            UNINSTALL_EXE,
        ] {
            let p = self.install_dir.join(name);
            for _ in 0..10 {
                if !p.exists() || std::fs::remove_file(&p).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
        }
        let _ = std::fs::remove_dir_all(self.install_dir.join("updates"));
        let _ = std::fs::remove_dir(&self.install_dir);
        if self.purge_config {
            if let Some(dir) = config_dir() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
        Ok(())
    }
}

/// Supprime le désinstalleur et le dossier d'installation après la sortie du processus
/// (un exécutable en cours d'exécution ne peut pas se supprimer lui-même).
fn schedule_self_cleanup(self_path: &Path, install_dir: &Path) {
    let inside = self_path
        .parent()
        .map(|p| paths_eq(p, install_dir))
        .unwrap_or(false);
    if !inside {
        let _ = std::fs::remove_dir(install_dir);
        return;
    }
    let cmd = format!(
        "ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\"",
        self_path.display(),
        install_dir.display()
    );
    let _ = Command::new("cmd.exe")
        .arg("/C")
        .arg(cmd)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

// ---------------------------------------------------------------------------
// Arguments
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Cli {
    uninstall: bool,
    silent: bool,
    no_launch: bool,
    no_shortcuts: bool,
    no_registry: bool,
    desktop_shortcut: Option<bool>,
    install_dir: Option<PathBuf>,
    purge_config: bool,
}

fn parse_cli(args: &[String], exe_name: &str) -> Cli {
    let mut c = Cli {
        uninstall: exe_name.to_ascii_lowercase().contains("uninstall"),
        ..Default::default()
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--uninstall" => c.uninstall = true,
            "--silent" | "-s" => c.silent = true,
            "--no-launch" => c.no_launch = true,
            "--no-shortcuts" => c.no_shortcuts = true,
            "--no-registry" => c.no_registry = true,
            "--desktop-shortcut" => c.desktop_shortcut = Some(true),
            "--no-desktop-shortcut" => c.desktop_shortcut = Some(false),
            "--purge-config" => c.purge_config = true,
            "--install-dir" if i + 1 < args.len() => {
                c.install_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    c
}

// ---------------------------------------------------------------------------
// Interface graphique (fenêtre Win32 dessinée en GDI)
// ---------------------------------------------------------------------------

const CW: f32 = 620.0;
const CH: f32 = 430.0;
const OPT_Y0: f32 = 264.0;
const OPT_STEP: f32 = 30.0;
const BTN_Y: f32 = 356.0;
const BTN_H: f32 = 42.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Confirm,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    None,
    Primary,
    Cancel,
    Opt(usize),
}

struct SetupUi {
    plan: Plan,
    stage: Stage,
    hover: Hit,
    desktop_checked: bool,
    launch_checked: bool,
    purge_checked: bool,
    status: String,
    status_error: bool,
    scale: f32,
    done_title: String,
    done_line1: String,
    done_line2: String,
    uninstalled: bool,
}

// Palette sombre (assortie à RustDock).
const C_BG: [u8; 3] = [20, 20, 20];
const C_TXT: [u8; 3] = [242, 243, 245];
const C_DIM: [u8; 3] = [160, 164, 172];
const C_FAINT: [u8; 3] = [116, 120, 128];
const C_LINE: [u8; 3] = [42, 44, 51];
const C_FIELD: [u8; 3] = [30, 31, 35];
const C_FIELD_BORDER: [u8; 3] = [70, 72, 80];
const C_ACCENT: [u8; 3] = [244, 245, 247];
const C_DARK: [u8; 3] = [24, 25, 28];
const C_GHOST: [u8; 3] = [28, 29, 33];
const C_GHOST_HOT: [u8; 3] = [40, 41, 46];
const C_GHOST_BORDER: [u8; 3] = [58, 60, 68];
const C_ERR: [u8; 3] = [255, 128, 128];

fn rgb(c: [u8; 3]) -> COLORREF {
    COLORREF((c[0] as u32) | ((c[1] as u32) << 8) | ((c[2] as u32) << 16))
}

fn primary_rect() -> (f32, f32, f32, f32) {
    (388.0, BTN_Y, 196.0, BTN_H)
}

fn cancel_rect() -> (f32, f32, f32, f32) {
    (252.0, BTN_Y, 124.0, BTN_H)
}

fn option_row_rect(i: usize) -> (f32, f32, f32, f32) {
    (30.0, OPT_Y0 + i as f32 * OPT_STEP - 3.0, 566.0, OPT_STEP - 2.0)
}

fn in_rect(r: (f32, f32, f32, f32), x: f32, y: f32) -> bool {
    x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3
}

impl SetupUi {
    fn option_count(&self) -> usize {
        if self.stage != Stage::Confirm {
            return 0;
        }
        match self.plan.mode {
            Mode::Install => 2,
            Mode::Update => 1,
            Mode::Uninstall => 1,
        }
    }

    fn option_label(&self, i: usize) -> &'static str {
        match (self.plan.mode, i) {
            (Mode::Install, 0) => "Créer un raccourci sur le Bureau",
            (Mode::Install, _) => "Lancer RustDock après l'installation",
            (Mode::Update, _) => "Relancer RustDock après la mise à jour",
            (Mode::Uninstall, _) => "Supprimer aussi ma configuration et mes applications",
        }
    }

    fn option_checked(&self, i: usize) -> bool {
        match (self.plan.mode, i) {
            (Mode::Install, 0) => self.desktop_checked,
            (Mode::Install, _) => self.launch_checked,
            (Mode::Update, _) => self.launch_checked,
            (Mode::Uninstall, _) => self.purge_checked,
        }
    }

    fn toggle_option(&mut self, i: usize) {
        match (self.plan.mode, i) {
            (Mode::Install, 0) => self.desktop_checked = !self.desktop_checked,
            (Mode::Install, _) | (Mode::Update, _) => self.launch_checked = !self.launch_checked,
            (Mode::Uninstall, _) => self.purge_checked = !self.purge_checked,
        }
    }

    fn hit_test(&self, x: f32, y: f32) -> Hit {
        if in_rect(primary_rect(), x, y) {
            return Hit::Primary;
        }
        if self.stage == Stage::Confirm && in_rect(cancel_rect(), x, y) {
            return Hit::Cancel;
        }
        if self.stage == Stage::Confirm {
            for i in 0..self.option_count() {
                if in_rect(option_row_rect(i), x, y) {
                    return Hit::Opt(i);
                }
            }
        }
        Hit::None
    }

    fn window_title(&self) -> String {
        let t = match (self.plan.mode, self.stage) {
            (_, Stage::Done) => "Terminé",
            (Mode::Install, Stage::Confirm) => "Installation",
            (Mode::Update, Stage::Confirm) => "Mise à jour",
            (Mode::Uninstall, Stage::Confirm) => "Désinstallation",
        };
        format!("RustDock {VERSION} — {t}")
    }

    fn primary_label(&self) -> &'static str {
        if self.stage == Stage::Done {
            return "Fermer";
        }
        match self.plan.mode {
            Mode::Install => "Installer",
            Mode::Update => {
                if self.plan.installed_version.as_deref() == Some(VERSION) {
                    "Réinstaller"
                } else {
                    "Mettre à jour"
                }
            }
            Mode::Uninstall => "Désinstaller",
        }
    }

    fn execute(&mut self) {
        self.plan.desktop_shortcut = self.plan.mode != Mode::Uninstall && self.desktop_checked;
        self.plan.launch = self.plan.mode != Mode::Uninstall && self.launch_checked;
        self.plan.purge_config = self.plan.mode == Mode::Uninstall && self.purge_checked;
        log(&format!(
            "action mode={:?} dir={}",
            self.plan.mode,
            self.plan.install_dir.display()
        ));
        let res = match self.plan.mode {
            Mode::Uninstall => self.plan.uninstall(),
            _ => self.plan.install_or_update(),
        };
        match res {
            Ok(()) => {
                self.stage = Stage::Done;
                self.status.clear();
                self.status_error = false;
                self.hover = Hit::None;
                match self.plan.mode {
                    Mode::Install => {
                        self.done_title = "Installation terminée".to_string();
                        self.done_line1 =
                            format!("RustDock {VERSION} a été installé avec succès.");
                        self.done_line2 = "Vous pouvez le lancer depuis le menu Démarrer, le Bureau ou le dock.".to_string();
                    }
                    Mode::Update => {
                        self.done_title = "Mise à jour terminée".to_string();
                        self.done_line1 =
                            format!("RustDock a été mis à jour vers la version {VERSION}.");
                        self.done_line2 = "Votre configuration et vos applications ont été conservées.".to_string();
                    }
                    Mode::Uninstall => {
                        self.uninstalled = true;
                        self.done_title = "Désinstallation terminée".to_string();
                        self.done_line1 = "RustDock a été désinstallé de cet ordinateur.".to_string();
                        self.done_line2 = if self.purge_checked {
                            "La configuration et les applications ont également été supprimées.".to_string()
                        } else {
                            "Votre configuration et vos applications ont été conservées.".to_string()
                        };
                    }
                }
                log("action OK");
            }
            Err(e) => {
                log(&format!("action ERREUR: {e}"));
                self.status = e;
                self.status_error = true;
            }
        }
    }
}

static UI: Mutex<Option<SetupUi>> = Mutex::new(None);

fn make_font(px: f32, bold: bool) -> HFONT {
    unsafe {
        CreateFontW(
            -(px.round() as i32).max(8),
            0,
            0,
            0,
            if bold { FW_BOLD.0 as i32 } else { FW_NORMAL.0 as i32 },
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 as u32) | (FF_DONTCARE.0 as u32),
            w!("Segoe UI"),
        )
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_text(
    hdc: HDC,
    font: HFONT,
    color: [u8; 3],
    s: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    text: &str,
    align: DRAW_TEXT_FORMAT,
) {
    if text.is_empty() {
        return;
    }
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, rgb(color));
    let mut wt: Vec<u16> = text.encode_utf16().collect();
    let mut rc = RECT {
        left: (x * s) as i32,
        top: (y * s) as i32,
        right: ((x + w) * s) as i32,
        bottom: ((y + h) * s) as i32,
    };
    DrawTextW(hdc, &mut wt, &mut rc, align | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(hdc, old);
}

unsafe fn fill_round(
    hdc: HDC,
    s: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: [u8; 3],
    border: Option<[u8; 3]>,
) {
    let brush = CreateSolidBrush(rgb(fill));
    let (pen, temp_pen) = match border {
        Some(c) => (CreatePen(PS_SOLID, 1, rgb(c)), true),
        None => (HPEN(GetStockObject(NULL_PEN).0), false),
    };
    let old_b = SelectObject(hdc, HGDIOBJ(brush.0));
    let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = RoundRect(
        hdc,
        (x * s) as i32,
        (y * s) as i32,
        ((x + w) * s) as i32,
        ((y + h) * s) as i32,
        (r * 2.0 * s) as i32,
        (r * 2.0 * s) as i32,
    );
    SelectObject(hdc, old_b);
    SelectObject(hdc, old_p);
    let _ = DeleteObject(brush);
    if temp_pen {
        let _ = DeleteObject(pen);
    }
}

unsafe fn paint(ui: &SetupUi, hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let s = ui.scale;
    let mut crc = RECT::default();
    let _ = GetClientRect(hwnd, &mut crc);
    // Fond.
    let bg = CreateSolidBrush(rgb(C_BG));
    FillRect(hdc, &crc, bg);
    let _ = DeleteObject(bg);

    // Icône de l'application (ressource ICON n°1).
    let hinst = HINSTANCE(
        GetModuleHandleW(None)
            .map(|m| m.0)
            .unwrap_or(std::ptr::null_mut()),
    );
    if let Ok(hi) = LoadImageW(
        hinst,
        PCWSTR(1 as *const u16),
        IMAGE_ICON,
        (58.0 * s) as i32,
        (58.0 * s) as i32,
        LR_DEFAULTCOLOR,
    ) {
        if !hi.0.is_null() {
            let _ = DrawIconEx(
                hdc,
                (36.0 * s) as i32,
                (30.0 * s) as i32,
                HICON(hi.0),
                (58.0 * s) as i32,
                (58.0 * s) as i32,
                0,
                HBRUSH::default(),
                DI_NORMAL,
            );
            let _ = DestroyIcon(HICON(hi.0));
        }
    }

    let f_title = make_font(25.0 * s, true);
    let f_sub = make_font(13.5 * s, false);
    let f_h = make_font(17.0 * s, true);
    let f_body = make_font(14.0 * s, false);
    let f_small = make_font(12.5 * s, false);
    let f_btn = make_font(14.5 * s, true);
    let f_opt = make_font(13.5 * s, false);

    // En-tête.
    let (title, subtitle, a, b, c, d, primary, cancel, done) = match ui.stage {
        Stage::Done => (
            ui.done_title.clone(),
            format!("RustDock {VERSION} — France-OPG"),
            ui.done_line1.clone(),
            ui.done_line2.clone(),
            String::new(),
            String::new(),
            ui.primary_label(),
            "",
            true,
        ),
        Stage::Confirm => {
            let dir = format!("Dossier : {}", ui.plan.install_dir.display());
            match ui.plan.mode {
                Mode::Install => (
                    "Installer RustDock".to_string(),
                    format!("Version {VERSION} — France-OPG"),
                    "RustDock n'est pas encore installé sur cet ordinateur.".to_string(),
                    "Le programme sera installé dans le dossier :".to_string(),
                    dir,
                    "Menu Démarrer, Applications et fonctionnalités et désinstalleur inclus."
                        .to_string(),
                    ui.primary_label(),
                    "Annuler",
                    false,
                ),
                Mode::Update => {
                    let line_b = match &ui.plan.installed_version {
                        Some(v) if v == VERSION => {
                            format!("La version {VERSION} est déjà installée : réinstallation propre.")
                        }
                        Some(v) => format!(
                            "Version installée : {v}   →   Nouvelle version : {VERSION}."
                        ),
                        None => format!("Nouvelle version : {VERSION}."),
                    };
                    let header = if ui.plan.installed_version.as_deref() == Some(VERSION) {
                        "Réinstaller RustDock"
                    } else {
                        "Mettre à jour RustDock"
                    };
                    (
                        header.to_string(),
                        format!("Version {VERSION} — France-OPG"),
                        "Une installation existante de RustDock a été détectée.".to_string(),
                        line_b,
                        dir,
                        "Votre configuration et vos applications sont conservées.".to_string(),
                        ui.primary_label(),
                        "Annuler",
                        false,
                    )
                }
                Mode::Uninstall => (
                    "Désinstaller RustDock".to_string(),
                    format!("Version {VERSION} — France-OPG"),
                    "RustDock va être retiré de cet ordinateur.".to_string(),
                    "Raccourcis, entrée « Applications et fonctionnalités » et programme seront supprimés.".to_string(),
                    dir,
                    "Votre configuration (%APPDATA%\\RustDock) est conservée sauf option cochée."
                        .to_string(),
                    ui.primary_label(),
                    "Annuler",
                    false,
                ),
            }
        }
    };

    draw_text(hdc, f_title, C_TXT, s, 106.0, 30.0, 480.0, 36.0, &title, DT_LEFT | DT_TOP);
    draw_text(hdc, f_sub, C_DIM, s, 108.0, 68.0, 480.0, 20.0, &subtitle, DT_LEFT | DT_TOP);
    fill_round(hdc, s, 36.0, 110.0, 548.0, 1.0, 0.0, C_LINE, None);

    draw_text(hdc, f_h, C_TXT, s, 36.0, 132.0, 548.0, 26.0, &a, DT_LEFT | DT_TOP);
    draw_text(hdc, f_body, C_DIM, s, 36.0, 168.0, 548.0, 22.0, &b, DT_LEFT | DT_TOP);
    if !c.is_empty() {
        draw_text(
            hdc,
            f_body,
            C_TXT,
            s,
            36.0,
            196.0,
            548.0,
            22.0,
            &c,
            DT_LEFT | DT_TOP | DT_END_ELLIPSIS,
        );
    }
    if !d.is_empty() {
        draw_text(hdc, f_small, C_FAINT, s, 36.0, 224.0, 548.0, 20.0, &d, DT_LEFT | DT_TOP);
    }

    // Options (cases à cocher dessinées).
    if ui.stage == Stage::Confirm {
        for i in 0..ui.option_count() {
            let y = OPT_Y0 + i as f32 * OPT_STEP;
            let checked = ui.option_checked(i);
            let hot = ui.hover == Hit::Opt(i);
            let cb = (36.0, y, 18.0, 18.0);
            if checked {
                fill_round(hdc, s, cb.0, cb.1, cb.2, cb.3, 4.0, C_ACCENT, None);
                let pen = CreatePen(PS_SOLID, (2.2 * s).max(1.0) as i32, rgb(C_DARK));
                let old = SelectObject(hdc, HGDIOBJ(pen.0));
                let _ = MoveToEx(hdc, ((cb.0 + 4.0) * s) as i32, ((cb.1 + 9.0) * s) as i32, None);
                let _ = LineTo(hdc, ((cb.0 + 7.5) * s) as i32, ((cb.1 + 12.5) * s) as i32);
                let _ = LineTo(hdc, ((cb.0 + 14.0) * s) as i32, ((cb.1 + 5.0) * s) as i32);
                SelectObject(hdc, old);
                let _ = DeleteObject(pen);
            } else {
                fill_round(
                    hdc,
                    s,
                    cb.0,
                    cb.1,
                    cb.2,
                    cb.3,
                    4.0,
                    C_FIELD,
                    Some(C_FIELD_BORDER),
                );
            }
            draw_text(
                hdc,
                f_opt,
                if hot { C_TXT } else { C_DIM },
                s,
                64.0,
                y - 2.0,
                520.0,
                22.0,
                ui.option_label(i),
                DT_LEFT | DT_TOP,
            );
        }
    }

    // Statut / erreur.
    if !ui.status.is_empty() {
        let col = if ui.status_error { C_ERR } else { C_DIM };
        draw_text(hdc, f_small, col, s, 36.0, 326.0, 548.0, 20.0, &ui.status, DT_LEFT | DT_TOP | DT_END_ELLIPSIS);
    }

    // Boutons.
    let (px, py, pw, ph) = primary_rect();
    let p_hot = ui.hover == Hit::Primary;
    let primary_bg = if p_hot { [255, 255, 255] } else { C_ACCENT };
    fill_round(hdc, s, px, py, pw, ph, 10.0, primary_bg, None);
    draw_text(
        hdc,
        f_btn,
        C_DARK,
        s,
        px,
        py,
        pw,
        ph,
        primary,
        DT_CENTER | DT_VCENTER,
    );
    if !done {
        let (cx, cy, cw, ch) = cancel_rect();
        let c_hot = ui.hover == Hit::Cancel;
        fill_round(
            hdc,
            s,
            cx,
            cy,
            cw,
            ch,
            10.0,
            if c_hot { C_GHOST_HOT } else { C_GHOST },
            Some(C_GHOST_BORDER),
        );
        draw_text(
            hdc,
            f_btn,
            if c_hot { C_TXT } else { C_DIM },
            s,
            cx,
            cy,
            cw,
            ch,
            cancel,
            DT_CENTER | DT_VCENTER,
        );
    }

    let _ = DeleteObject(f_title);
    let _ = DeleteObject(f_sub);
    let _ = DeleteObject(f_h);
    let _ = DeleteObject(f_body);
    let _ = DeleteObject(f_small);
    let _ = DeleteObject(f_btn);
    let _ = DeleteObject(f_opt);
    let _ = EndPaint(hwnd, &ps);
}

fn lparam_xy(lp: LPARAM) -> (f32, f32) {
    let x = (lp.0 & 0xFFFF) as i16 as f32;
    let y = ((lp.0 >> 16) & 0xFFFF) as i16 as f32;
    (x, y)
}

unsafe fn refresh_cursor(ui: &SetupUi) {
    let cur = if ui.hover == Hit::None {
        LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default()
    } else {
        LoadCursorW(HINSTANCE::default(), IDC_HAND).unwrap_or_default()
    };
    SetCursor(cur);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let guard = UI.lock().unwrap();
            if let Some(ui) = guard.as_ref() {
                paint(ui, hwnd);
            } else {
                let mut ps = PAINTSTRUCT::default();
                let _ = BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut guard = UI.lock().unwrap();
            if let Some(ui) = guard.as_mut() {
                let (x, y) = lparam_xy(lp);
                let hit = ui.hit_test(x / ui.scale, y / ui.scale);
                if hit != ui.hover {
                    ui.hover = hit;
                    let _ = InvalidateRect(hwnd, None, false);
                }
                refresh_cursor(ui);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut destroy = false;
            let mut changed = false;
            {
                let mut guard = UI.lock().unwrap();
                if let Some(ui) = guard.as_mut() {
                    let (x, y) = lparam_xy(lp);
                    match ui.hit_test(x / ui.scale, y / ui.scale) {
                        Hit::Primary => {
                            if ui.stage == Stage::Done {
                                destroy = true;
                            } else {
                                ui.execute();
                                let t = wide(&ui.window_title());
                                let _ = SetWindowTextW(hwnd, PCWSTR(t.as_ptr()));
                                changed = true;
                            }
                        }
                        Hit::Cancel => destroy = true,
                        Hit::Opt(i) => {
                            ui.toggle_option(i);
                            changed = true;
                        }
                        Hit::None => {}
                    }
                }
            }
            if destroy {
                let _ = DestroyWindow(hwnd);
            } else if changed {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let mut destroy = false;
            let mut changed = false;
            {
                let mut guard = UI.lock().unwrap();
                if let Some(ui) = guard.as_mut() {
                    let vk = wp.0 as u16;
                    if vk == VK_ESCAPE.0 {
                        destroy = true;
                    } else if vk == VK_RETURN.0 {
                        if ui.stage == Stage::Done {
                            destroy = true;
                        } else {
                            ui.execute();
                            let t = wide(&ui.window_title());
                            let _ = SetWindowTextW(hwnd, PCWSTR(t.as_ptr()));
                            changed = true;
                        }
                    }
                }
            }
            if destroy {
                let _ = DestroyWindow(hwnd);
            } else if changed {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Crée la fenêtre et boucle jusqu'à sa fermeture. Retourne vrai si une désinstallation
/// a réussi (pour programmer l'effacement du désinstalleur).
fn run_ui(ui: SetupUi) -> bool {
    let scale = unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let dpi = GetDpiForSystem();
        if dpi == 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    };
    let ui = SetupUi { scale, ..ui };
    *UI.lock().unwrap() = Some(ui);
    unsafe {
        let hinst = HINSTANCE(
            GetModuleHandleW(None)
                .map(|m| m.0)
                .unwrap_or(std::ptr::null_mut()),
        );
        let cursor = LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default();
        let bg = CreateSolidBrush(rgb(C_BG));
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: HICON::default(),
            hCursor: cursor,
            hbrBackground: HBRUSH(bg.0),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: SETUP_CLASS,
        };
        let _ = RegisterClassW(&wc);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: (CW * scale) as i32,
            bottom: (CH * scale) as i32,
        };
        let _ = AdjustWindowRectEx(&mut rc, style, BOOL(0), WS_EX_APPWINDOW);
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let x = ((sw - w) / 2).max(0);
        let y = ((sh - h) / 2).max(0);
        let title = wide(&UI.lock().unwrap().as_ref().unwrap().window_title());
        let hwnd = match CreateWindowExW(
            WS_EX_APPWINDOW,
            SETUP_CLASS,
            PCWSTR(title.as_ptr()),
            style,
            x,
            y,
            w,
            h,
            None,
            None,
            hinst,
            None,
        ) {
            Ok(h) => h,
            Err(_) => {
                *UI.lock().unwrap() = None;
                return false;
            }
        };
        // Icône de la barre de titre.
        if let Ok(hi) = LoadImageW(
            hinst,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_DEFAULTCOLOR,
        ) {
            let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(1), LPARAM(hi.0 as isize));
        }
        if let Ok(si) = LoadImageW(
            hinst,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        ) {
            let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(0), LPARAM(si.0 as isize));
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
        let _ = DeleteObject(bg);
    }
    let guard = UI.lock().unwrap();
    let cleanup = guard.as_ref().map(|u| (u.uninstalled, u.plan.install_dir.clone()));
    drop(guard);
    if let Some((true, dir)) = cleanup {
        if let Ok(current) = std::env::current_exe() {
            schedule_self_cleanup(&current, &dir);
        }
    }
    *UI.lock().unwrap() = None;
    false
}

// ---------------------------------------------------------------------------
// Point d'entrée
// ---------------------------------------------------------------------------

fn show_error(text: &str) {
    let t = wide(text);
    let c = wide("RustDock");
    unsafe {
        MessageBoxW(
            HWND::default(),
            PCWSTR(t.as_ptr()),
            PCWSTR(c.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn init_log(args: &[String]) {
    let p = std::env::temp_dir().join("RustDockSetup.log");
    let header = format!("RustDock Setup {VERSION} — args: {:?}\n", args);
    let _ = std::fs::write(&p, header);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    init_log(&args);
    let self_path = std::env::current_exe().unwrap_or_default();
    let exe_name = self_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let cli = parse_cli(&args[1..], &exe_name);

    // 1) Payload (inutile pour une désinstallation).
    let self_data = std::fs::read(&self_path).unwrap_or_default();
    let (payload, self_bytes) = if cli.uninstall {
        (Vec::new(), self_data)
    } else {
        match split_setup(&self_data) {
            Ok(v) => v,
            Err(e) => {
                log(&format!("ERREUR payload: {e}"));
                if !cli.silent {
                    show_error(&e);
                }
                std::process::exit(1);
            }
        }
    };

    // 2) Dossier d'installation : --install-dir, sinon dossier du désinstalleur installé,
    //    sinon registre, sinon %LOCALAPPDATA%\Programs\RustDock.
    let exe_name_lower = exe_name.to_ascii_lowercase();
    let from_registry = reg_get_str(APP_KEY, "InstallDir")
        .map(PathBuf::from)
        .filter(|p| p.join(APP_EXE).is_file());
    let install_dir = if let Some(d) = &cli.install_dir {
        d.clone()
    } else if cli.uninstall && exe_name_lower.contains("uninstall") {
        self_path
            .parent()
            .filter(|p| p.join(UNINSTALL_EXE).is_file() || p.join(APP_EXE).is_file())
            .map(PathBuf::from)
            .or(from_registry)
            .unwrap_or_else(default_install_dir)
    } else {
        from_registry.unwrap_or_else(default_install_dir)
    };
    let exe_path = install_dir.join(APP_EXE);
    let uninstaller_path = install_dir.join(UNINSTALL_EXE);
    let mode = if cli.uninstall {
        Mode::Uninstall
    } else if exe_path.is_file() {
        Mode::Update
    } else {
        Mode::Install
    };
    let installed_version = if mode == Mode::Install {
        None
    } else {
        let reg_dir = reg_get_str(UNINSTALL_KEY, "InstallLocation").map(PathBuf::from);
        if reg_dir.as_ref().map(|d| paths_eq(d, &install_dir)).unwrap_or(false) {
            reg_get_str(UNINSTALL_KEY, "DisplayVersion")
        } else if let Some(reg_dir) = reg_dir {
            if paths_eq(&reg_dir, &install_dir) {
                reg_get_str(UNINSTALL_KEY, "DisplayVersion")
            } else {
                None
            }
        } else {
            None
        }
    };
    log(&format!(
        "mode={mode:?} install_dir={} existante={} version_installee={:?}",
        install_dir.display(),
        mode == Mode::Update,
        installed_version
    ));

    let default_desktop = cli
        .desktop_shortcut
        .unwrap_or(mode == Mode::Install && !cli.silent);
    let plan = Plan {
        mode,
        install_dir: install_dir.clone(),
        exe_path,
        uninstaller_path,
        payload,
        self_bytes,
        installed_version,
        desktop_shortcut: default_desktop,
        launch: !cli.no_launch,
        purge_config: cli.purge_config,
        no_shortcuts: cli.no_shortcuts,
        no_registry: cli.no_registry,
    };

    if cli.silent {
        let res = match mode {
            Mode::Uninstall => plan.uninstall(),
            _ => plan.install_or_update(),
        };
        match res {
            Ok(()) => {
                log("silencieux OK");
                if mode == Mode::Uninstall {
                    schedule_self_cleanup(&self_path, &install_dir);
                }
                std::process::exit(0);
            }
            Err(e) => {
                log(&format!("silencieux ERREUR: {e}"));
                std::process::exit(1);
            }
        }
    }

    let ui = SetupUi {
        desktop_checked: mode == Mode::Install && default_desktop,
        launch_checked: !cli.no_launch,
        purge_checked: cli.purge_config,
        plan,
        stage: Stage::Confirm,
        hover: Hit::None,
        status: String::new(),
        status_error: false,
        scale: 1.0,
        done_title: String::new(),
        done_line1: String::new(),
        done_line2: String::new(),
        uninstalled: false,
    };
    run_ui(ui);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_fake_setup(payload: &[u8]) -> Vec<u8> {
        let mut v = b"STUB-STUB".to_vec();
        v.extend_from_slice(payload);
        v.extend_from_slice(TRAILER_MAGIC);
        v.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        v.extend_from_slice(&fnv1a32(payload).to_le_bytes());
        v
    }

    #[test]
    fn fnv1a32_matches_reference_vectors() {
        assert_eq!(fnv1a32(b""), 0x811c_9dc5);
        assert_eq!(fnv1a32(b"a"), 0xe40c_292c);
        assert_eq!(fnv1a32(b"foobar"), 0xbf9c_f968);
    }

    #[test]
    fn split_setup_extracts_payload_and_detects_corruption() {
        let mut payload = vec![b'M', b'Z'];
        payload.resize(128, 0x90);
        let setup = build_fake_setup(&payload);
        let (p, full) = split_setup(&setup).unwrap();
        assert_eq!(p, payload);
        assert_eq!(full, setup);

        // Stub sans remorque.
        assert!(split_setup(b"pas un setup").is_err());
        // Payload corrompu.
        let mut bad = setup.clone();
        bad[10] ^= 0xFF;
        assert!(split_setup(&bad).is_err());
        // Payload qui n'est pas un exécutable Windows.
        let not_pe = vec![b'N', b'O'];
        let setup2 = build_fake_setup(&not_pe);
        assert!(split_setup(&setup2).is_err());
    }

    #[test]
    fn cli_parsing_handles_flags_and_uninstaller_name() {
        let args = vec![
            "--silent".to_string(),
            "--install-dir".to_string(),
            r"D:\Test\RustDock".to_string(),
            "--no-launch".to_string(),
            "--no-shortcuts".to_string(),
            "--no-registry".to_string(),
            "--desktop-shortcut".to_string(),
        ];
        let c = parse_cli(&args, "RustDock-Setup-0.0.2.exe");
        assert!(!c.uninstall);
        assert!(c.silent);
        assert!(c.no_launch && c.no_shortcuts && c.no_registry);
        assert_eq!(c.desktop_shortcut, Some(true));
        assert_eq!(c.install_dir, Some(PathBuf::from(r"D:\Test\RustDock")));
        let c2 = parse_cli(&[], "RustDock-Uninstall.exe");
        assert!(c2.uninstall);
        let c3 = parse_cli(&["--uninstall".to_string(), "--purge-config".to_string()], "setup.exe");
        assert!(c3.uninstall && c3.purge_config);
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }
}
