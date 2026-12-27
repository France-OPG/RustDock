//! Accès Win32 : raccourcis, lancement, fenêtres, boîtes de dialogue, autostart.

use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::ptr;

use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Networking::WinInet::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_LWIN};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::PropertiesSystem::{
    IPropertyStore, PROPERTYKEY, SHGetPropertyStoreForWindow,
};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::{DockItem, Language};
use crate::util::{from_wide, pick, wide};

pub fn co_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

pub fn enable_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn system_scale() -> f32 {
    unsafe {
        let dpi = GetDpiForSystem();
        if dpi == 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    }
}

pub fn primary_work_area() -> RECT {
    unsafe {
        let mut r = RECT::default();
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut r as *mut _ as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if r.right <= r.left || r.bottom <= r.top {
            RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            }
        } else {
            r
        }
    }
}

// ---------------------------------------------------------------------------
// Raccourcis & lancement
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct ShortcutInfo {
    pub target: String,
    pub args: String,
    pub icon_location: String,
    pub icon_index: i32,
}

pub fn resolve_shortcut(lnk: &str) -> Option<ShortcutInfo> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        let wpath = wide(lnk);
        persist.Load(PCWSTR(wpath.as_ptr()), STGM_READ).ok()?;

        let mut buf = [0u16; 1024];
        let mut fd = windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW::default();
        let _ = link.GetPath(&mut buf, &mut fd as *mut _, 0);
        let target = from_wide(&buf);

        let mut abuf = [0u16; 1024];
        let _ = link.GetArguments(&mut abuf);
        let args = from_wide(&abuf);

        let mut ibuf = [0u16; 1024];
        let mut idx = 0i32;
        let _ = link.GetIconLocation(&mut ibuf, &mut idx);
        let icon_location = from_wide(&ibuf);

        Some(ShortcutInfo {
            target,
            args,
            icon_location,
            icon_index: idx,
        })
    }
}

fn ext_lower(path: &str) -> String {
    Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn url_from_internet_shortcut(path: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    for line in text.lines() {
        let t = line.trim();
        if t.len() > 4 && t[..4].eq_ignore_ascii_case("URL=") {
            let u = t[4..].trim();
            if !u.is_empty() {
                return Some(u.to_string());
            }
        }
    }
    None
}

/// Application du Microsoft Store / UWP (ou application empaquetée) listée dans le
/// dossier virtuel `shell:AppsFolder`.
#[derive(Debug, Clone, Default)]
pub struct StoreApp {
    /// AppUserModelID, ex. `Microsoft.Paint_8wekyb3d8bbwe!App`.
    pub aumid: String,
    /// Nom affiché localisé (ex. « Paint », « Outil Capture d'écran », « Paramètres »).
    pub name: String,
}

unsafe fn take_pwstr(p: PWSTR) -> String {
    if p.0.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < 32768 && *p.0.add(len) != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p.0, len));
    CoTaskMemFree(Some(p.0 as *const c_void));
    s
}

/// Énumère les applications UWP / Microsoft Store visibles dans « Toutes les applications »
/// (`FOLDERID_AppsFolder`). Les raccourcis Win32 classiques de ce dossier virtuel sont
/// ignorés (ils sont déjà trouvés via les fichiers .lnk du menu Démarrer) : on ne garde que
/// les identifiants AppUserModelID (contenant `!`, sans chemin).
pub fn enumerate_store_apps() -> Vec<StoreApp> {
    let mut out: Vec<StoreApp> = Vec::new();
    unsafe {
        let folder: IShellFolder = match SHGetKnownFolderItem::<_, IShellItem>(
            &FOLDERID_AppsFolder,
            KF_FLAG_DEFAULT,
            None,
        )
        .and_then(|item| item.BindToHandler(None, &BHID_SFObject))
        {
            Ok(f) => f,
            Err(e) => {
                crate::util::log(&format!("AppsFolder indisponible: {e}"));
                return out;
            }
        };
        let mut enum_ids: Option<IEnumIDList> = None;
        let flags = (SHCONTF_FOLDERS.0 | SHCONTF_NONFOLDERS.0) as u32;
        if folder
            .EnumObjects(HWND::default(), flags, &mut enum_ids)
            .is_err()
        {
            return out;
        }
        let Some(enum_ids) = enum_ids else {
            return out;
        };
        loop {
            let mut pidls: [*mut ITEMIDLIST; 1] = [ptr::null_mut()];
            let mut fetched = 0u32;
            let hr = enum_ids.Next(&mut pidls, Some(&mut fetched));
            if hr.is_err() || fetched == 0 || pidls[0].is_null() {
                break;
            }
            let pidl = pidls[0];
            if let Ok(item) = SHCreateItemWithParent::<_, IShellItem>(None, &folder, pidl) {
                let aumid = item
                    .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                    .map(|p| take_pwstr(p))
                    .unwrap_or_default();
                let aumid = aumid.trim().to_string();
                let valid = aumid.contains('!')
                    && !aumid.contains('\\')
                    && !aumid.contains('/')
                    && !aumid.contains(':')
                    && aumid.len() <= 256;
                if valid {
                    let name = item
                        .GetDisplayName(SIGDN_NORMALDISPLAY)
                        .map(|p| take_pwstr(p))
                        .unwrap_or_default();
                    let name = name.trim().to_string();
                    if !name.is_empty() && !name.starts_with('@') && !name.starts_with('{') {
                        out.push(StoreApp { aumid, name });
                    }
                }
            }
            CoTaskMemFree(Some(pidl as *const c_void));
        }
    }
    out
}

/// Retrouve l'élément shell d'une application du Store par son AppUserModelID (parcours
/// de `FOLDERID_AppsFolder` ; repli si `shell:AppsFolder\...` n'est pas accepté directement).
pub fn find_store_item(aumid: &str) -> Option<IShellItem> {
    unsafe {
        let folder: IShellFolder = SHGetKnownFolderItem::<_, IShellItem>(
            &FOLDERID_AppsFolder,
            KF_FLAG_DEFAULT,
            None,
        )
        .and_then(|item| item.BindToHandler(None, &BHID_SFObject))
        .ok()?;
        let mut enum_ids: Option<IEnumIDList> = None;
        let flags = (SHCONTF_FOLDERS.0 | SHCONTF_NONFOLDERS.0) as u32;
        if folder
            .EnumObjects(HWND::default(), flags, &mut enum_ids)
            .is_err()
        {
            return None;
        }
        let enum_ids = enum_ids?;
        loop {
            let mut pidls: [*mut ITEMIDLIST; 1] = [ptr::null_mut()];
            let mut fetched = 0u32;
            let hr = enum_ids.Next(&mut pidls, Some(&mut fetched));
            if hr.is_err() || fetched == 0 || pidls[0].is_null() {
                break;
            }
            let pidl = pidls[0];
            let item = SHCreateItemWithParent::<_, IShellItem>(None, &folder, pidl).ok();
            CoTaskMemFree(Some(pidl as *const c_void));
            if let Some(item) = item {
                let parsing = item
                    .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                    .map(|p| take_pwstr(p))
                    .unwrap_or_default();
                if parsing.trim().eq_ignore_ascii_case(aumid) {
                    return Some(item);
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, Default)]
pub struct ResolvedItem {
    /// Ce qu'on passe à ShellExecute (exe, dossier, URL, .lnk…).
    pub target: String,
    pub args: String,
    pub is_url: bool,
    /// Exécutable cible (pour associer les fenêtres en cours).
    pub exe_target: Option<String>,
    /// Dossier de travail pour le lancement.
    pub work_dir: Option<String>,
}

impl ResolvedItem {
    pub fn exe_name_lower(&self) -> Option<String> {
        let t = self.exe_target.as_ref()?;
        if !ext_lower(t).eq("exe") {
            return None;
        }
        Some(t.replace('/', "\\").to_lowercase())
    }

    /// Le processus `exe_lower` (chemin complet, minuscules) correspond-il à cet élément ?
    pub fn matches_process(&self, exe_lower: &str) -> bool {
        self.exe_name_lower()
            .map(|t| exe_matches_target(&t, exe_lower))
            .unwrap_or(false)
    }

    /// AppUserModelID d'une application du Microsoft Store / UWP (`shell:AppsFolder\<AUMID>`).
    pub fn store_aumid(&self) -> Option<&str> {
        store_aumid_of(&self.target)
    }

    /// Clé utilisée pour retrouver la fenêtre à mettre au premier plan après lancement :
    /// chemin d'exécutable, ou AUMID pour une application du Store.
    pub fn focus_key(&self) -> Option<String> {
        self.exe_name_lower()
            .or_else(|| self.store_aumid().map(|s| s.to_string()))
    }

    /// Cette fenêtre correspond-elle à l'élément (exécutable, lanceur, ou AUMID Store) ?
    pub fn matches_window(&self, w: &WinInfo) -> bool {
        if self.matches_process(&w.exe) {
            return true;
        }
        if let (Some(a), Some(wa)) = (self.store_aumid(), w.aumid.as_deref()) {
            return a.eq_ignore_ascii_case(wa);
        }
        false
    }
}

/// Extrait l'AppUserModelID d'un chemin `shell:AppsFolder\<AUMID>`.
fn store_aumid_of(path: &str) -> Option<&str> {
    let t = path.trim();
    let lower = t.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("shell:appsfolder\\")
        .or_else(|| lower.strip_prefix("shell:appsfolder/"))?;
    let start = t.len() - rest.len();
    let a = &t[start..];
    if a.is_empty() {
        None
    } else {
        Some(a)
    }
}

/// Une clé de focus (chemin d'exécutable ou AUMID Store) correspond-elle à cette fenêtre ?
pub fn target_matches_window(target: &str, w: &WinInfo) -> bool {
    if let Some(a) = store_aumid_of(target) {
        return w
            .aumid
            .as_deref()
            .map(|wa| a.eq_ignore_ascii_case(wa))
            .unwrap_or(false);
    }
    // Clé de focus d'une application du Store : AUMID nu (ex. `Microsoft.Paint_...!App`).
    let t = target.trim();
    if !t.contains('\\') && !t.contains('/') && t.contains('!') {
        return w
            .aumid
            .as_deref()
            .map(|wa| t.eq_ignore_ascii_case(wa))
            .unwrap_or(false);
    }
    exe_matches_target(t, &w.exe)
}

/// Un chemin d'exécutable de fenêtre correspond-il à la cible `target_lower` ?
/// Gère les lanceurs auto-extractibles : Discord (cible `...\Discord\Discord.exe`, processus
/// réel `...\Discord\app-1.0.x\Discord.exe`) et les noms d'exécutables seuls.
pub fn exe_matches_target(target_lower: &str, exe_lower: &str) -> bool {
    let t = target_lower.trim().replace('/', "\\");
    let w = exe_lower.trim().replace('/', "\\");
    if t.is_empty() || w.is_empty() {
        return false;
    }
    if w.eq_ignore_ascii_case(&t) {
        return true;
    }
    let tp = Path::new(&t);
    let wp = Path::new(&w);
    let (Some(t_file), Some(w_file)) = (tp.file_name(), wp.file_name()) else {
        return false;
    };
    if !t_file
        .to_string_lossy()
        .eq_ignore_ascii_case(&w_file.to_string_lossy())
    {
        return false;
    }
    // Cible réduite au nom de l'exécutable (ex. extrait de `--processStart`) : on compare le nom.
    let Some(t_dir) = tp.parent().and_then(|p| p.to_str()) else {
        return true;
    };
    if t_dir.trim().is_empty() {
        return true;
    }
    let prefix = format!("{}\\", t_dir.trim_end_matches('\\'));
    w.to_lowercase().starts_with(&prefix.to_lowercase())
}

/// Extrait un nom d'exécutable d'arguments de lanceur Squirrel/Update.exe
/// (`--processStart "Discord.exe"`).
fn exe_from_launcher_args(args: &str) -> Option<String> {
    let toks: Vec<&str> = args.split_whitespace().collect();
    let mut i = 0;
    while i < toks.len() {
        let t = toks[i].trim_matches('"');
        if t.eq_ignore_ascii_case("--processStart") || t.eq_ignore_ascii_case("--process-start") {
            if let Some(n) = toks.get(i + 1) {
                let n = n.trim_matches('"');
                if n.to_lowercase().ends_with(".exe") && !n.contains('\\') && !n.contains('/') {
                    return Some(n.to_string());
                }
            }
        }
        i += 1;
    }
    None
}

pub fn resolve_item(item: &DockItem) -> ResolvedItem {
    let path = item.path.trim().to_string();
    let custom_args = item.args.clone().unwrap_or_default();

    if path.starts_with("http://") || path.starts_with("https://") || path.starts_with("shell:") {
        return ResolvedItem {
            target: path.clone(),
            args: custom_args,
            is_url: path.starts_with("http"),
            exe_target: None,
            work_dir: None,
        };
    }

    let ext = ext_lower(&path);
    if ext == "url" {
        if let Some(u) = url_from_internet_shortcut(&path) {
            return ResolvedItem {
                target: u,
                args: custom_args,
                is_url: true,
                    exe_target: None,
                work_dir: None,
            };
        }
    }

    if ext == "lnk" {
        if let Some(sc) = resolve_shortcut(&path) {
            let args = if custom_args.trim().is_empty() {
                sc.args.clone()
            } else {
                custom_args.clone()
            };
            let target_exists = !sc.target.is_empty();
            let target = if target_exists {
                sc.target.clone()
            } else {
                path.clone()
            };
            let work_dir = if target_exists && ext_lower(&target) == "exe" {
                Path::new(&target)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
            } else {
                None
            };
            // Lanceur Squirrel/Update.exe (`Update.exe --processStart "Discord.exe"`) :
            // le processus à suivre pour l'indicateur et le mode barre des tâches est
            // celui mentionné dans les arguments du raccourci.
            let mut exe_target = if target_exists {
                Some(sc.target.clone())
            } else {
                None
            };
            if let Some(t) = &exe_target {
                if ext_lower(t) == "exe" {
                    let base = Path::new(t)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if base == "update.exe" || base == "squirrel.exe" {
                        if let Some(alt) = exe_from_launcher_args(&sc.args) {
                            exe_target = Some(alt);
                        }
                    }
                }
            }
            return ResolvedItem {
                target,
                args,
                is_url: false,
                exe_target,
                work_dir,
            };
        }
        return ResolvedItem {
            target: path.clone(),
            args: custom_args,
            is_url: false,
            exe_target: None,
            work_dir: None,
        };
    }

    let work_dir = if Path::new(&path).is_file() {
        Path::new(&path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
    } else {
        None
    };
    ResolvedItem {
        target: path.clone(),
        args: custom_args,
        is_url: false,
        exe_target: if ext == "exe" { Some(path) } else { None },
        work_dir,
    }
}

/// Lance un élément via ShellExecuteEx. Retourne false et journalise en cas d'échec.
pub fn shell_execute_resolved(res: &ResolvedItem, run_as_admin: bool, hwnd: HWND) -> bool {
    let wfile = wide(&res.target);
    let wargs = if res.args.trim().is_empty() {
        None
    } else {
        Some(wide(&res.args))
    };
    let wdir = res.work_dir.as_ref().map(|d| wide(d));
    let verb: PCWSTR = if run_as_admin {
        w!("runas")
    } else {
        w!("open")
    };
    unsafe {
        let mut info = SHELLEXECUTEINFOW::default();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.hwnd = hwnd;
        info.lpVerb = verb;
        info.lpFile = PCWSTR(wfile.as_ptr());
        info.lpParameters = wargs
            .as_ref()
            .map(|v| PCWSTR(v.as_ptr()))
            .unwrap_or(PCWSTR::null());
        info.lpDirectory = wdir
            .as_ref()
            .map(|v| PCWSTR(v.as_ptr()))
            .unwrap_or(PCWSTR::null());
        info.nShow = SW_SHOWNORMAL.0;
        match ShellExecuteExW(&mut info) {
            Ok(()) => true,
            Err(e) => {
                crate::util::log(&format!("ShellExecuteEx a échoué pour '{}': {e}", res.target));
                if !run_as_admin {
                    // Deuxième tentative sans dossier de travail (cas des chemins exotiques).
                    let mut info2 = info;
                    info2.lpDirectory = PCWSTR::null();
                    if ShellExecuteExW(&mut info2).is_ok() {
                        return true;
                    }
                }
                false
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Heure locale & menu Démarrer
// ---------------------------------------------------------------------------

/// Date et heure locales (horloge du dock, widgets).
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    /// 0 = dimanche … 6 = samedi (comme SYSTEMTIME).
    pub weekday: u16,
    pub hour: u16,
    pub minute: u16,
}

pub fn local_time() -> LocalTime {
    let st = unsafe { GetLocalTime() };
    LocalTime {
        year: st.wYear,
        month: st.wMonth,
        day: st.wDay,
        weekday: st.wDayOfWeek,
        hour: st.wHour,
        minute: st.wMinute,
    }
}

/// Ouvre (ou ferme) le menu Démarrer de Windows par une pression sur la touche Windows.
pub fn toggle_start_menu() {
    unsafe {
        keybd_event(VK_LWIN.0 as u8, 0, Default::default(), 0);
        std::thread::sleep(std::time::Duration::from_millis(25));
        keybd_event(VK_LWIN.0 as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

// ---------------------------------------------------------------------------
// Corbeille
// ---------------------------------------------------------------------------

/// L'élément désigne-t-il la Corbeille Windows ?
pub fn is_recycle_bin_path(path: &str) -> bool {
    let p = path.trim().trim_end_matches('\\').to_lowercase();
    p == "shell:recyclebinfolder" || p == "shell:recyclebin"
}

/// La Corbeille contient-elle au moins un élément ? (icône pleine ou vide)
pub fn recycle_bin_has_items() -> bool {
    unsafe {
        let mut info = SHQUERYRBINFO {
            cbSize: size_of::<SHQUERYRBINFO>() as u32,
            ..Default::default()
        };
        let hr = SHQueryRecycleBinW(PCWSTR::null(), &mut info);
        if hr.is_ok() {
            info.i64NumItems > 0
        } else {
            false
        }
    }
}

/// Envoie les fichiers/dossiers `paths` à la Corbeille (Suppr. avec confirmation désactivée,
/// annulation possible via la Corbeille). Retourne true si l'opération a réussi.
pub fn recycle_paths(parent: HWND, paths: &[String]) -> bool {
    let mut buf: Vec<u16> = Vec::new();
    for p in paths {
        let p = p.trim();
        if p.is_empty() {
            continue;
        }
        buf.extend(p.encode_utf16());
        buf.push(0);
    }
    if buf.is_empty() {
        return false;
    }
    buf.push(0); // double terminateur nul requis par SHFileOperationW
    unsafe {
        let mut op = SHFILEOPSTRUCTW::default();
        op.hwnd = parent;
        op.wFunc = FO_DELETE;
        op.pFrom = PCWSTR(buf.as_ptr());
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16;
        SHFileOperationW(&mut op) == 0
    }
}

/// Réponse HTTP minimale (WinINet) utilisée pour les mises à jour GitHub.
pub struct HttpResponse {
    pub status: u32,
    pub body: Vec<u8>,
}

/// Requête GET HTTP/HTTPS via WinINet : redirections suivies, cache désactivé,
/// délais bornés (connexion 10 s, envoi 15 s, réception 20 s), corps limité à 64 Mio.
pub fn http_get(url: &str) -> Result<HttpResponse, String> {
    const MAX_BODY: usize = 64 * 1024 * 1024;
    unsafe {
        let agent = wide(&format!("RustDock/{}", env!("CARGO_PKG_VERSION")));
        // Serveur de test local : pas de proxy système ; sinon réglages proxy de Windows.
        let access = if url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost") {
            INTERNET_OPEN_TYPE_DIRECT.0
        } else {
            INTERNET_OPEN_TYPE_PRECONFIG.0
        };
        let session = InternetOpenW(
            PCWSTR(agent.as_ptr()),
            access,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err("WinINet indisponible".to_string());
        }
        let set_timeout = |opt: u32, ms: u32| {
            let _ = InternetSetOptionW(
                Some(session),
                opt,
                Some(&ms as *const u32 as *const c_void),
                size_of::<u32>() as u32,
            );
        };
        set_timeout(INTERNET_OPTION_CONNECT_TIMEOUT, 10_000);
        set_timeout(INTERNET_OPTION_SEND_TIMEOUT, 15_000);
        set_timeout(INTERNET_OPTION_RECEIVE_TIMEOUT, 20_000);

        let wurl = wide(url);
        let flags = INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE | INTERNET_FLAG_NO_UI;
        let req = InternetOpenUrlW(session, PCWSTR(wurl.as_ptr()), None, flags, 0);
        if req.is_null() {
            let code = GetLastError().0;
            let _ = InternetCloseHandle(session);
            return Err(format!("connexion impossible (WinINet {code})"));
        }
        let mut status: u32 = 0;
        let mut status_len = size_of::<u32>() as u32;
        let _ = HttpQueryInfoW(
            req,
            HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER,
            Some(&mut status as *mut u32 as *mut c_void),
            &mut status_len,
            None,
        );
        let mut body: Vec<u8> = Vec::new();
        let mut buf = vec![0u8; 32 * 1024];
        let mut failure: Option<String> = None;
        loop {
            let mut read: u32 = 0;
            if InternetReadFile(
                req,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut read,
            )
            .is_err()
            {
                failure = Some(format!(
                    "lecture interrompue (WinINet {})",
                    GetLastError().0
                ));
                break;
            }
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
            if body.len() > MAX_BODY {
                failure = Some("fichier trop volumineux".to_string());
                break;
            }
        }
        let _ = InternetCloseHandle(req);
        let _ = InternetCloseHandle(session);
        match failure {
            Some(e) => Err(e),
            None => Ok(HttpResponse { status, body }),
        }
    }
}

/// Ouvre une URL (http/https) dans le navigateur par défaut.
pub fn open_url(url: &str) {
    let res = ResolvedItem {
        target: url.to_string(),
        is_url: true,
        ..Default::default()
    };
    let _ = shell_execute_resolved(&res, false, HWND::default());
}

/// Ouvre l'Explorateur sur l'emplacement d'un fichier (ou ouvre le dossier).
pub fn reveal_in_explorer(path: &str) {
    let p = Path::new(path);
    if p.is_dir() {
        let res = ResolvedItem {
            target: path.to_string(),
            ..Default::default()
        };
        let _ = shell_execute_resolved(&res, false, HWND::default());
    } else {
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path))
            .spawn();
    }
}

// ---------------------------------------------------------------------------
// Fenêtres en cours
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct WinInfo {
    pub hwnd: HWND,
    pub exe: String,
    /// AppUserModelID de l'application empaquetée / du Store (fenêtre ou processus).
    pub aumid: Option<String>,
    pub minimized: bool,
}

struct EnumCtx {
    out: Vec<WinInfo>,
    exclude_pid: u32,
}

const IGNORED_EXES: &[&str] = &[
    "textinputhost.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "lockapp.exe",
    "widgets.exe",
    "widgetservice.exe",
    "msedgewebview2.exe",
    "searchapp.exe",
    "runtimebroker.exe",
    "dwm.exe",
];

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumCtx);
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW.0 != 0 {
        return BOOL(1);
    }
    if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
        if !owner.0.is_null() {
            return BOOL(1);
        }
    }
    if GetWindowTextLengthW(hwnd) <= 0 {
        return BOOL(1);
    }
    let mut cloaked: u32 = 0;
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut _ as *mut c_void,
        size_of::<u32>() as u32,
    )
    .is_ok()
        && cloaked != 0
    {
        return BOOL(1);
    }

    // Classe de fenêtre : on ignore les fenêtres du bureau et du shell.
    let mut cbuf = [0u16; 128];
    let clen = GetClassNameW(hwnd, &mut cbuf);
    let class = if clen > 0 {
        from_wide(&cbuf[..clen as usize])
    } else {
        String::new()
    };
    if matches!(
        class.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow"
    ) {
        return BOOL(1);
    }

    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == ctx.exclude_pid {
        return BOOL(1);
    }
    let (exe, proc_aumid) = match process_exe_and_aumid(pid) {
        Some(e) => e,
        None => return BOOL(1),
    };
    let exe_lower = exe.to_lowercase();
    let exe_name = Path::new(&exe_lower)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    // AppUserModelID : d'abord la propriété de la fenêtre (indispensable pour les applis
    // UWP hébergées par ApplicationFrameHost, ex. Paramètres), sinon celui du processus
    // (Paint, Outil Capture, Bloc-notes… lancés dans leur propre processus empaqueté).
    let win_aumid = window_aumid(hwnd);
    let aumid = win_aumid.or(proc_aumid);
    if exe_name == "applicationframehost.exe" {
        // Fenêtre hôte : on ne la garde que si elle porte l'AUMID d'une application hébergée.
        if aumid.is_none() {
            return BOOL(1);
        }
    } else if IGNORED_EXES.contains(&exe_name.as_str()) {
        return BOOL(1);
    }

    ctx.out.push(WinInfo {
        hwnd,
        exe: exe_lower,
        aumid,
        minimized: IsIconic(hwnd).as_bool(),
    });
    BOOL(1)
}

/// Exécutable (chemin complet) et AppUserModelID éventuel du processus `pid`.
fn process_exe_and_aumid(pid: u32) -> Option<(String, Option<String>)> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, BOOL(0), pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        if !ok || len == 0 {
            let _ = CloseHandle(handle);
            return None;
        }
        let exe = String::from_utf16_lossy(&buf[..len as usize]);
        let mut abuf = [0u16; 256];
        let mut alen = abuf.len() as u32;
        let err = GetApplicationUserModelId(handle, &mut alen, PWSTR(abuf.as_mut_ptr()));
        let _ = CloseHandle(handle);
        let aumid = if err.0 == 0 && alen > 0 {
            let n = (alen as usize).saturating_sub(1).min(abuf.len());
            let s = String::from_utf16_lossy(&abuf[..n]).trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        } else {
            None
        };
        Some((exe, aumid))
    }
}

/// AppUserModelID porté par une fenêtre (`PKEY_AppUserModel_ID` via son property store).
fn window_aumid(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        // PKEY_AppUserModel_ID = {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, PID 5.
        let key = PROPERTYKEY {
            fmtid: windows::core::GUID::from_u128(0x9F4C_2855_9F79_4B39_A8D0_E1D42DE1D5F3),
            pid: 5,
        };
        let pv = store.GetValue(&key).ok()?;
        let s = pv.to_string().trim().trim_matches('\0').to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

pub fn enumerate_windows(exclude_pid: u32) -> Vec<WinInfo> {
    unsafe {
        let mut ctx = EnumCtx {
            out: Vec::new(),
            exclude_pid,
        };
        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM(&mut ctx as *mut EnumCtx as isize),
        );
        ctx.out
    }
}

pub fn current_pid() -> u32 {
    unsafe { GetCurrentProcessId() }
}

pub fn foreground_window() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// Ramène une fenêtre au premier plan de façon fiable.
pub fn focus_window(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let fg = GetForegroundWindow();
        let fg_tid = if fg.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, None)
        };
        let cur_tid = GetCurrentThreadId();
        let attached = fg_tid != 0 && fg_tid != cur_tid;
        if attached {
            let _ = AttachThreadInput(cur_tid, fg_tid, BOOL(1));
        }
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        SwitchToThisWindow(hwnd, BOOL(1));
        if attached {
            let _ = AttachThreadInput(cur_tid, fg_tid, BOOL(0));
        }
    }
}

/// Réduit toutes les fenêtres d'un groupe.
pub fn minimize_windows(hwnds: &[HWND]) {
    unsafe {
        for h in hwnds {
            let _ = ShowWindow(*h, SW_MINIMIZE);
        }
    }
}

// ---------------------------------------------------------------------------
// Boîtes de dialogue & menus
// ---------------------------------------------------------------------------

fn build_filter(parts: &[&str]) -> Vec<u16> {
    let mut filter: Vec<u16> = Vec::new();
    for part in parts {
        filter.extend(part.encode_utf16());
        filter.push(0);
    }
    filter.push(0);
    filter
}

/// Chemin réel d'un dossier connu de Windows (Documents, Téléchargements, Images…).
pub fn known_folder_path(id: &windows::core::GUID) -> Option<String> {
    unsafe {
        let item: IShellItem = SHGetKnownFolderItem(id, KF_FLAG_DEFAULT, None).ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = take_pwstr(pw);
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

/// Sélecteur de dossier (pour ajouter un dossier du système au dock).
pub fn pick_folder(parent: HWND, lang: Language) -> Option<String> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let title = wide(pick(
            lang,
            "Choisir un dossier à ajouter au dock",
            "Choose a folder to add to the dock",
        ));
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        if let Ok(opts) = dialog.GetOptions() {
            let _ = dialog.SetOptions(
                opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
            );
        }
        if dialog.Show(parent).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = take_pwstr(pw);
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

/// Sélecteur de fichier pour ajouter une application / un raccourci.
pub fn pick_app(parent: HWND, lang: Language) -> Option<String> {
    unsafe {
        let mut file = [0u16; 2048];
        let filter = build_filter(&[
            pick(lang, "Applications et raccourcis", "Applications and shortcuts"),
            "*.lnk;*.exe;*.url;*.bat;*.cmd",
            pick(lang, "Images (icônes)", "Images (icons)"),
            "*.png;*.ico;*.jpg;*.jpeg;*.bmp;*.webp",
            pick(lang, "Tous les fichiers", "All files"),
            "*.*",
        ]);
        let title = wide(pick(lang, "Ajouter un élément au dock", "Add an item to the dock"));
        let mut ofn = OPENFILENAMEW::default();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = parent;
        ofn.lpstrFilter = PCWSTR(filter.as_ptr());
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = PWSTR(file.as_mut_ptr());
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = PCWSTR(title.as_ptr());
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let s = from_wide(&file);
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }
}

/// Sélecteur d'icône (image ou exécutable/bibliothèque contenant des icônes).
pub fn pick_icon(parent: HWND, lang: Language) -> Option<String> {
    unsafe {
        let mut file = [0u16; 2048];
        let filter = build_filter(&[
            pick(lang, "Images (icônes)", "Images (icons)"),
            "*.ico;*.png;*.jpg;*.jpeg;*.bmp;*.webp",
            pick(lang, "Applications et bibliothèques", "Applications and libraries"),
            "*.exe;*.dll",
            pick(lang, "Tous les fichiers", "All files"),
            "*.*",
        ]);
        let title = wide(pick(lang, "Choisir une icône", "Choose an icon"));
        let mut ofn = OPENFILENAMEW::default();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = parent;
        ofn.lpstrFilter = PCWSTR(filter.as_ptr());
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = PWSTR(file.as_mut_ptr());
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = PCWSTR(title.as_ptr());
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let s = from_wide(&file);
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }
}

/// Boîte « Enregistrer » pour exporter une configuration `.rudo`.
/// Propose `conf.rudo` par défaut et garantit l'extension `.rudo`.
pub fn save_rudo_dialog(parent: HWND, lang: Language) -> Option<String> {
    unsafe {
        let mut file = [0u16; 2048];
        let default_name: Vec<u16> = "conf.rudo".encode_utf16().collect();
        file[..default_name.len()].copy_from_slice(&default_name);
        let filter = build_filter(&[
            pick(lang, "Configuration RustDock (*.rudo)", "RustDock configuration (*.rudo)"),
            "*.rudo",
            pick(lang, "Tous les fichiers", "All files"),
            "*.*",
        ]);
        let title = wide(pick(lang, "Enregistrer la configuration", "Save configuration"));
        let def_ext = wide("rudo");
        let mut ofn = OPENFILENAMEW::default();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = parent;
        ofn.lpstrFilter = PCWSTR(filter.as_ptr());
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = PWSTR(file.as_mut_ptr());
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = PCWSTR(title.as_ptr());
        ofn.lpstrDefExt = PCWSTR(def_ext.as_ptr());
        ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetSaveFileNameW(&mut ofn).as_bool() {
            let mut s = from_wide(&file);
            if !s.is_empty() {
                if !s.to_lowercase().ends_with(".rudo") {
                    s.push_str(".rudo");
                }
                return Some(s);
            }
        }
        None
    }
}

/// Boîte « Ouvrir » pour importer une configuration `.rudo`.
pub fn open_rudo_dialog(parent: HWND, lang: Language) -> Option<String> {
    unsafe {
        let mut file = [0u16; 2048];
        let filter = build_filter(&[
            pick(lang, "Configuration RustDock (*.rudo)", "RustDock configuration (*.rudo)"),
            "*.rudo",
            pick(lang, "Tous les fichiers", "All files"),
            "*.*",
        ]);
        let title = wide(pick(lang, "Importer une configuration", "Import a configuration"));
        let mut ofn = OPENFILENAMEW::default();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = parent;
        ofn.lpstrFilter = PCWSTR(filter.as_ptr());
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = PWSTR(file.as_mut_ptr());
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = PCWSTR(title.as_ptr());
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let s = from_wide(&file);
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }
}

pub fn message_box(hwnd: HWND, title: &str, text: &str, warning: bool) {
    let wt = wide(title);
    let wx = wide(text);
    unsafe {
        let style = if warning {
            MB_OK | MB_ICONWARNING
        } else {
            MB_OK | MB_ICONINFORMATION
        };
        MessageBoxW(hwnd, PCWSTR(wx.as_ptr()), PCWSTR(wt.as_ptr()), style);
    }
}

/// Boîte de confirmation Oui / Non (défaut sur Non). Retourne `true` si l'utilisateur
/// confirme.
pub fn confirm(hwnd: HWND, title: &str, text: &str) -> bool {
    let wt = wide(title);
    let wx = wide(text);
    unsafe {
        let r = MessageBoxW(
            hwnd,
            PCWSTR(wx.as_ptr()),
            PCWSTR(wt.as_ptr()),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        );
        r == IDYES
    }
}

/// Texte Unicode du presse-papiers (première ligne), pour le collage dans les champs.
pub fn clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let mut out = None;
        // CF_UNICODETEXT = 13
        if let Ok(h) = GetClipboardData(13) {
            let hglobal = HGLOBAL(h.0);
            let p = GlobalLock(hglobal);
            if !p.is_null() {
                let ptr = p as *const u16;
                let mut len = 0usize;
                while len < 65536 && *ptr.add(len) != 0 {
                    len += 1;
                }
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len)));
            }
            let _ = GlobalUnlock(hglobal);
        }
        let _ = CloseClipboard();
        out
    }
}

// ---------------------------------------------------------------------------
// Démarrage automatique
// ---------------------------------------------------------------------------

pub fn set_autostart(enabled: bool) {
    unsafe {
        let mut hkey = HKEY::default();
        let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let res = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        );
        if res != ERROR_SUCCESS {
            crate::util::log(&format!("autostart: impossible d'ouvrir la clé Run ({res:?})"));
            return;
        }
        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let value = format!("\"{}\"", exe.display());
                let wval: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(wval.as_ptr() as *const u8, wval.len() * 2);
                let r = RegSetValueExW(hkey, w!("RustDock"), 0, REG_SZ, Some(bytes));
                if r != ERROR_SUCCESS {
                    crate::util::log(&format!("autostart: écriture impossible ({r:?})"));
                }
            }
        } else {
            let _ = RegDeleteValueW(hkey, w!("RustDock"));
        }
        let _ = RegCloseKey(hkey);
    }
}

// ---------------------------------------------------------------------------
// Écrans (moniteurs)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct MonitorInfo {
    /// Nom de périphérique, ex. `\\.\DISPLAY1`.
    pub device: String,
    /// Zone de travail (hors barre des tâches).
    pub work: RECT,
    /// Rectangle complet de l'écran.
    #[allow(dead_code)]
    pub rect: RECT,
    pub dpi: u32,
    pub is_primary: bool,
}

fn display_number(name: &str) -> u32 {
    let digits: String = name.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
    let digits: String = digits.chars().rev().collect();
    digits.parse().unwrap_or(u32::MAX)
}

unsafe extern "system" fn enum_monitor_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rc: *mut RECT,
    lp: LPARAM,
) -> BOOL {
    let list = &mut *(lp.0 as *mut Vec<MonitorInfo>);
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmon, &mut mi.monitorInfo as *mut MONITORINFO).as_bool() {
        let device = from_wide(&mi.szDevice);
        let mut dx = 96u32;
        let mut dy = 96u32;
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        list.push(MonitorInfo {
            device,
            work: mi.monitorInfo.rcWork,
            rect: mi.monitorInfo.rcMonitor,
            dpi: dx.max(48),
            is_primary: (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
        });
    }
    BOOL(1)
}

/// Énumère les écrans connectés, triés par numéro de périphérique (DISPLAY1, DISPLAY2…).
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    unsafe {
        let mut list: Vec<MonitorInfo> = Vec::new();
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_monitor_proc),
            LPARAM(&mut list as *mut Vec<MonitorInfo> as isize),
        );
        // L'écran principal d'abord (« Écran 1 »), puis les autres par numéro de périphérique.
        list.sort_by(|a, b| {
            (!a.is_primary)
                .cmp(&(!b.is_primary))
                .then_with(|| display_number(&a.device).cmp(&display_number(&b.device)))
                .then_with(|| a.device.cmp(&b.device))
        });
        if list.is_empty() {
            let work = primary_work_area();
            list.push(MonitorInfo {
                device: r"\\.\DISPLAY1".to_string(),
                work,
                rect: work,
                dpi: (system_scale() * 96.0).round() as u32,
                is_primary: true,
            });
        }
        list
    }
}

// ---------------------------------------------------------------------------
// Utilitaires fenêtre / souris
// ---------------------------------------------------------------------------

pub fn cursor_pos() -> POINT {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        p
    }
}

pub fn screen_to_client(hwnd: HWND, p: POINT) -> POINT {
    let mut p = p;
    unsafe {
        let _ = ScreenToClient(hwnd, &mut p);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_and_squirrel_processes_match() {
        // Discord : cible ...\Discord\Discord.exe, processus réel ...\Discord\app-x\Discord.exe.
        let t = r"c:\users\me\appdata\local\discord\discord.exe";
        assert!(exe_matches_target(t, t));
        assert!(exe_matches_target(
            t,
            r"c:\users\me\appdata\local\discord\app-1.0.9275\discord.exe"
        ));
        assert!(!exe_matches_target(t, r"c:\users\me\appdata\local\discord\helper.exe"));
        assert!(!exe_matches_target(t, r"c:\other\discord.exe"));
        // Cible réduite au nom d'exécutable (issue des arguments --processStart).
        assert!(exe_matches_target(
            "discord.exe",
            r"c:\users\me\appdata\local\discord\app-1.0.9275\discord.exe"
        ));
        // Chrome : correspondance exacte uniquement.
        let c = r"c:\program files\google\chrome\application\chrome.exe";
        assert!(exe_matches_target(c, c));
        assert!(!exe_matches_target(c, r"c:\windows\system32\notepad.exe"));
    }

    #[test]
    fn store_aumid_matches_windows_and_focus_keys() {
        let res = ResolvedItem {
            target: "shell:AppsFolder\\Microsoft.Paint_8wekyb3d8bbwe!App".into(),
            ..Default::default()
        };
        assert_eq!(res.store_aumid(), Some("Microsoft.Paint_8wekyb3d8bbwe!App"));
        assert_eq!(
            res.focus_key().as_deref(),
            Some("Microsoft.Paint_8wekyb3d8bbwe!App")
        );
        let paint = WinInfo {
            hwnd: HWND::default(),
            exe: r"c:\program files\windowsapps\microsoft.paint_11.2609.441.0_x64__8wekyb3d8bbwe\paintapp\mspaint.exe".into(),
            aumid: Some("microsoft.paint_8wekyb3d8bbwe!app".into()),
            minimized: false,
        };
        assert!(res.matches_window(&paint));
        assert!(target_matches_window(
            "Microsoft.Paint_8wekyb3d8bbwe!App",
            &paint
        ));
        let settings = WinInfo {
            hwnd: HWND::default(),
            exe: r"c:\windows\system32\applicationframehost.exe".into(),
            aumid: Some(
                "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(),
            ),
            minimized: false,
        };
        assert!(!res.matches_window(&settings));
        let settings_res = ResolvedItem {
            target: "shell:AppsFolder\\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(),
            ..Default::default()
        };
        assert!(settings_res.matches_window(&settings));
        // Fenêtre sans AUMID (ex. application classique) : pas de correspondance Store.
        let plain = WinInfo {
            hwnd: HWND::default(),
            exe: r"c:\windows\system32\notepad.exe".into(),
            aumid: None,
            minimized: false,
        };
        assert!(!res.matches_window(&plain));
        // Préfixe shell:AppsFolder insensible à la casse / au séparateur.
        let res2 = ResolvedItem {
            target: "SHELL:appsfolder/Microsoft.Paint_8wekyb3d8bbwe!App".into(),
            ..Default::default()
        };
        assert_eq!(res2.store_aumid(), Some("Microsoft.Paint_8wekyb3d8bbwe!App"));
        assert!(res2.matches_window(&paint));
    }

    #[test]
    fn recycle_bin_paths_and_launcher_args() {
        assert!(is_recycle_bin_path("shell:RecycleBinFolder"));
        assert!(is_recycle_bin_path("shell:RecycleBinFolder\\"));
        assert!(!is_recycle_bin_path(r"C:\Windows\explorer.exe"));
        assert_eq!(
            exe_from_launcher_args("--processStart \"Discord.exe\"").as_deref(),
            Some("Discord.exe")
        );
        assert_eq!(
            exe_from_launcher_args("--processStart Slack.exe --process-start-args x"),
            Some("Slack.exe".to_string())
        );
        assert_eq!(exe_from_launcher_args("--foo bar"), None);
    }
}

