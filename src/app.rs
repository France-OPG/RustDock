//! Application : fenêtres Win32, boucle de messages, tray, menus, souris, configuration.

use std::ffi::c_void;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicPtr, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::{
    self, Config, DockItem, DockLevel, DockPosition, IndicatorSide, IndicatorStyle, Language,
    Theme,
};
use crate::dock::{self, Dock, DockChild, DockEntry, DragState, RunState, BOUNCE_TOTAL};
use crate::icons;
use crate::layered::LayeredSurface;
use crate::platform::{self, ResolvedItem, WinInfo};
use crate::render::{self, Renderer};
use crate::settings::{self, Hit, SettingsView};
use crate::update::{self, UpdateStatus};
use crate::util::{self, from_wide, pick, wide};

const WM_TRAY: u32 = WM_APP + 1;
const WM_APP_SHOW: u32 = WM_APP + 2;
/// Clic (bouton + coordonnées écran) intercepté par le crochet souris du menu de groupe.
const WM_APP_POPUP_CLICK: u32 = WM_APP + 10;
/// Relâchement du bouton gauche (coordonnées écran) pour le menu de groupe.
const WM_APP_POPUP_UP: u32 = WM_APP + 11;
/// Un fil de mise à jour a terminé (vérification ou téléchargement) : lire `update_rx`.
const WM_APP_UPDATE: u32 = WM_APP + 12;
/// Le raccourci clavier global d'affichage du dock caché a été pressé.
const WM_APP_HOTKEY: u32 = WM_APP + 13;
/// Une combinaison (ou Échap) a été capturée pour le champ « Raccourci d'affichage ».
const WM_APP_HOTKEY_CAPTURED: u32 = WM_APP + 14;
const TIMER_ANIM: usize = 1;
const TIMER_POLL: usize = 2;
/// Vérification automatique des mises à jour toutes les 30 minutes.
const TIMER_UPDATE: usize = 3;

const CMD_OPEN: usize = 1;
const CMD_RUNAS: usize = 2;
const CMD_REVEAL: usize = 3;
const CMD_REMOVE: usize = 4;
const CMD_MOVE_LEFT: usize = 5;
const CMD_MOVE_RIGHT: usize = 6;
const CMD_ADD: usize = 10;
const CMD_SETTINGS: usize = 11;
const CMD_QUIT: usize = 12;
const CMD_TOGGLE_SHOW: usize = 13;
const CMD_TOGGLE_LOCK: usize = 14;
const CMD_CHANGE_ICON: usize = 15;
const CMD_DEFAULT_ICON: usize = 16;
const CMD_NEW_INSTANCE: usize = 17;
const CMD_UPDATE: usize = 18;

const DOCK_CLASS: PCWSTR = w!("RustDockDockWindow");
const SETTINGS_CLASS: PCWSTR = w!("RustDockSettingsWindow");
const GROUP_MENU_CLASS: PCWSTR = w!("RustDockGroupMenuWindow");

// Menu (thémé) d'un groupe personnalisé : métriques logiques.
const GROUP_POPUP_ROW_H: f32 = 40.0;
const GROUP_POPUP_PAD: f32 = 8.0;
const GROUP_POPUP_SHADOW: f32 = 14.0;
const GROUP_POPUP_ICON: f32 = 26.0;

static APP_PTR: AtomicPtr<App> = AtomicPtr::new(ptr::null_mut());
/// Crochet souris global (WH_MOUSE_LL) actif pendant l'ouverture du menu d'un groupe.
static POPUP_HOOK: AtomicIsize = AtomicIsize::new(0);

// ---- Raccourci clavier global (masquage complet du dock) -------------------
/// Crochet clavier global (WH_KEYBOARD_LL), installé quand le masquage complet est actif.
static HOTKEY_HOOK: AtomicIsize = AtomicIsize::new(0);
/// Vrai quand le crochet doit détecter le raccourci (masquage complet actif).
static HOTKEY_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Vrai pendant l'enregistrement d'une combinaison dans les paramètres : le crochet
/// avale les touches et transmet la combinaison à la fenêtre du dock.
static HOTKEY_CAPTURE: AtomicBool = AtomicBool::new(false);
/// Combinaison active (None si le masquage complet est désactivé).
static HOTKEY_COMBO: Mutex<Option<crate::config::Hotkey>> = Mutex::new(None);
static HOTKEY_STATE: Mutex<HotkeyHookState> = Mutex::new(HotkeyHookState {
    mods_held: 0,
    mods_seen: 0,
    latch: false,
    captured_done: false,
});
static HOTKEY_CAPTURED: Mutex<Option<CapturedHotkey>> = Mutex::new(None);

#[derive(Clone, Copy, Default)]
struct HotkeyHookState {
    /// Modificateurs actuellement enfoncés (bits HK_*).
    mods_held: u8,
    /// Modificateurs pressés depuis le début de l'enregistrement (pour Win+Alt seul).
    mods_seen: u8,
    /// Anti-répétition : le raccourci a déjà été déclenché tant que les touches sont tenues.
    latch: bool,
    /// Une combinaison a déjà été postée pendant l'enregistrement en cours.
    captured_done: bool,
}

#[derive(Clone, Copy)]
enum CapturedHotkey {
    Combo(crate::config::Hotkey),
    Cancel,
}

/// État du glisser-déposer d'une ligne dans l'onglet Applications.
#[derive(Clone, Copy)]
pub(crate) struct AppDragState {
    index: usize,
    start_y: f32,
    active: bool,
}

fn hotkey_modifier_bit(vk: u16) -> u8 {
    use crate::config::{HK_ALT, HK_CTRL, HK_SHIFT, HK_WIN};
    match vk {
        0x11 | 0xA2 | 0xA3 => HK_CTRL,
        0x12 | 0xA4 | 0xA5 => HK_ALT,
        0x10 | 0xA0 | 0xA1 => HK_SHIFT,
        0x5B | 0x5C => HK_WIN,
        _ => 0,
    }
}

fn popcount8(mut v: u8) -> u32 {
    let mut c = 0;
    while v != 0 {
        c += (v & 1) as u32;
        v >>= 1;
    }
    c
}

fn post_to_dock(msg: u32) {
    let p = APP_PTR.load(Ordering::Relaxed);
    if p.is_null() {
        return;
    }
    let hwnd = unsafe { (*p).dock_hwnd };
    if !hwnd.0.is_null() {
        unsafe {
            let _ = PostMessageW(hwnd, msg, WPARAM(0), LPARAM(0));
        }
    }
}

/// Crochet clavier global (WH_KEYBOARD_LL) : détecte le raccourci d'affichage du dock et
/// capture les combinaisons dans les paramètres (en avalant les touches pendant la saisie).
unsafe extern "system" fn hotkey_hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(None, code, wp, lp);
    }
    let msg = wp.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    if !is_down && !is_up {
        return CallNextHookEx(None, code, wp, lp);
    }
    let vk = (*(lp.0 as *const KBDLLHOOKSTRUCT)).vkCode as u16;

    // ---- Enregistrement d'une combinaison dans les paramètres ----
    if HOTKEY_CAPTURE.load(Ordering::Relaxed) {
        let mut st = match HOTKEY_STATE.lock() {
            Ok(g) => g,
            Err(_) => return LRESULT(1),
        };
        let bit = hotkey_modifier_bit(vk);
        let mut post: Option<CapturedHotkey> = None;
        if bit != 0 {
            if is_down {
                st.mods_held |= bit;
                st.mods_seen |= bit;
            } else {
                st.mods_held &= !bit;
                if st.mods_held == 0 {
                    let seen = st.mods_seen;
                    st.mods_seen = 0;
                    // Combinaison de modificateurs seuls (ex. Win + Alt) : validée quand
                    // toutes les touches sont relâchées.
                    if popcount8(seen) >= 2 {
                        post = Some(CapturedHotkey::Combo(crate::config::Hotkey {
                            ctrl: seen & crate::config::HK_CTRL != 0,
                            alt: seen & crate::config::HK_ALT != 0,
                            shift: seen & crate::config::HK_SHIFT != 0,
                            win: seen & crate::config::HK_WIN != 0,
                            key: None,
                        }));
                    }
                }
            }
        } else if is_down {
            if vk == 0x1B {
                post = Some(CapturedHotkey::Cancel);
            } else if st.mods_held != 0
                && crate::config::hotkey_key_token(vk).is_some()
            {
                let held = st.mods_held;
                post = Some(CapturedHotkey::Combo(crate::config::Hotkey {
                    ctrl: held & crate::config::HK_CTRL != 0,
                    alt: held & crate::config::HK_ALT != 0,
                    shift: held & crate::config::HK_SHIFT != 0,
                    win: held & crate::config::HK_WIN != 0,
                    key: Some(vk),
                }));
            }
        }
        if let Some(cap) = post {
            if !st.captured_done {
                st.captured_done = true;
                if let Ok(mut slot) = HOTKEY_CAPTURED.lock() {
                    *slot = Some(cap);
                }
                drop(st);
                post_to_dock(WM_APP_HOTKEY_CAPTURED);
                return LRESULT(1);
            }
        }
        // Tant que l'enregistrement est actif, les touches sont avalées pour éviter
        // d'ouvrir le menu Démarrer (touche Windows) ou de taper dans un champ.
        return LRESULT(1);
    }

    // ---- Détection du raccourci d'affichage du dock ----
    if !HOTKEY_ACTIVE.load(Ordering::Relaxed) {
        return CallNextHookEx(None, code, wp, lp);
    }
    let combo = match HOTKEY_COMBO.lock() {
        Ok(g) => *g,
        Err(_) => None,
    };
    let Some(combo) = combo else {
        return CallNextHookEx(None, code, wp, lp);
    };
    let mut fire = false;
    if let Ok(mut st) = HOTKEY_STATE.lock() {
        let bit = hotkey_modifier_bit(vk);
        if bit != 0 {
            if is_down {
                st.mods_held |= bit;
                if combo.key.is_none()
                    && !st.latch
                    && combo.matches_modifiers(st.mods_held)
                {
                    fire = true;
                    st.latch = true;
                }
            } else {
                st.mods_held &= !bit;
                if !combo.matches_modifiers(st.mods_held) {
                    st.latch = false;
                }
            }
        } else if let Some(ck) = combo.key {
            if vk == ck {
                if is_down {
                    if !st.latch && combo.matches_modifiers(st.mods_held) {
                        fire = true;
                        st.latch = true;
                    }
                } else {
                    st.latch = false;
                }
            }
        }
    }
    if fire {
        post_to_dock(WM_APP_HOTKEY);
    }
    CallNextHookEx(None, code, wp, lp)
}

/// Application suggérée dans la boîte « Ajouter une application ».
pub struct Suggestion {
    pub item: DockItem,
    pub name: String,
    /// Icône chargée à la demande (seulement pour les lignes visibles de la boîte).
    pub icon: Option<Pixmap>,
}

/// Glissement en cours d'une barre de défilement : 0 = boîte « Ajouter », 1 = liste Applications.
#[derive(Clone, Copy)]
pub struct ScrollDrag {
    pub kind: u8,
    /// Décalage entre le curseur et le haut du pouce (px logiques).
    pub grab: f32,
}

/// Dock secondaire (affiché sur un autre écran que le dock principal).
pub struct DockInstance {
    pub hwnd: HWND,
    pub dock: Dock,
}

/// Application d'un groupe personnalisé, affichée dans le menu thémé du dock.
pub struct GroupMenuItem {
    pub name: String,
    pub path: String,
    pub resolved: ResolvedItem,
    pub exe: Option<String>,
    pub icon: Pixmap,
}

/// État du menu d'un groupe personnalisé (fenêtre layered indépendante, thémée comme le dock).
pub struct GroupPopup {
    pub hwnd: HWND,
    /// Fenêtre du dock qui a ouvert le menu (pour le rebond et le lancement).
    pub dock_hwnd: HWND,
    /// Écran du dock qui a ouvert le menu (pour enregistrer l'ordre des enfants).
    pub dock_device: String,
    pub group_idx: usize,
    pub items: Vec<GroupMenuItem>,
    pub hover: Option<usize>,
    /// Glisser-déposer pour réordonner les applications du groupe dans le menu.
    pub pressed: Option<usize>,
    pub press_screen: Option<(i32, i32)>,
    pub drag_active: bool,
    pub drag_index: Option<usize>,
    pub scroll: usize,
    pub visible_rows: usize,
    pub row_h: f32,
    pub pad: f32,
    pub width: f32,
    pub height: f32,
    pub shadow: f32,
    pub dpi: f32,
    /// Position écran du coin haut-gauche de la fenêtre (marges d'ombre comprises).
    pub x: i32,
    pub y: i32,
    pub surface: Option<LayeredSurface>,
    pub canvas: Option<Pixmap>,
    pub theme: Theme,
    pub custom_bg: String,
    pub custom_bg2: String,
    pub custom_gradient: bool,
    /// Afficher le nom des applications dans le menu (sinon icônes seules).
    pub show_labels: bool,
    pub opacity: f32,
    pub radii: [f32; 4],
    pub light_text: bool,
}

pub struct App {
    pub config: Config,
    pub data_dir: PathBuf,
    pub renderer: Renderer,
    pub dock: Dock,
    /// Docks supplémentaires (un par écran ciblé en plus du dock principal).
    pub extra_docks: Vec<DockInstance>,
    /// Pile des docks mis de côté le temps d'un `with_dock` (le dock principal y est
    /// pendant qu'on traite un événement d'un dock secondaire).
    pub parked_docks: Vec<DockInstance>,
    /// Écrans connectés (énumérés au démarrage et à chaque changement d'affichage).
    pub monitors: Vec<platform::MonitorInfo>,
    pub settings: SettingsView,
    pub dock_hwnd: HWND,
    pub settings_hwnd: Option<HWND>,
    pub windows: Vec<WinInfo>,
    pub modal_depth: u32,
    /// Échelle DPI de l'écran principal système (utilisée pour la fenêtre de paramètres).
    pub dpi_scale: f32,
    /// Zone de travail de l'écran principal système (paramètres).
    pub work: RECT,
    pub tray_icon: HICON,
    pub taskbar_created_msg: u32,
    pub show_msg: u32,
    /// Exécutable lancé dont on attend la première fenêtre pour la mettre au premier plan.
    pub pending_focus: Option<(String, Instant)>,
    /// Document `.rudo` en attente du choix « quoi importer » dans les paramètres.
    pub pending_import: Option<config::RudoFile>,
    /// Suggestions de la boîte « Ajouter une application ».
    pub suggestions: Vec<Suggestion>,
    /// Vue filtrée des suggestions (indices dans `suggestions`) selon la recherche saisie.
    pub suggestion_view: Vec<usize>,
    /// Glissement en cours d'une barre de défilement des paramètres.
    pub scroll_drag: Option<ScrollDrag>,
    /// Dernier état connu de la Corbeille (pleine ou vide) pour rafraîchir son icône.
    pub recycle_full: bool,
    pub last_recycle_check: Instant,
    /// Dernière minute affichée par le widget horloge (année, mois, jour, heure, minute).
    pub last_clock_key: (u16, u16, u16, u16, u16),
    /// Canal des fils de mise à jour (vérification GitHub / téléchargement).
    pub update_tx: Sender<update::UpdateMsg>,
    pub update_rx: Receiver<update::UpdateMsg>,
    /// Dernière version pour laquelle une notification système a été affichée.
    pub last_update_notified: Option<String>,
    /// Glisser-déposer en cours d'une ligne de l'onglet Applications.
    pub app_drag: Option<AppDragState>,
    /// Menu ouvert d'un groupe personnalisé (thémé comme le dock).
    pub group_popup: Option<GroupPopup>,
    pub mutex: HANDLE,
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let p = APP_PTR.load(Ordering::Relaxed);
    if p.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *p;

    if app.modal_depth > 0 {
        // Pendant un menu modal ou une boîte de dialogue, on ne ré-entre pas dans nos handlers.
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    app.on_message(hwnd, msg, wp, lp)
}

/// Coordonnées locales (dans le menu, hors marge d'ombre) d'un point écran.
fn group_popup_local(p: &GroupPopup, screen_x: i32, screen_y: i32) -> (f32, f32) {
    (
        (screen_x - p.x) as f32 / p.dpi - p.shadow,
        (screen_y - p.y) as f32 / p.dpi - p.shadow,
    )
}

/// Index de la ligne survolée pour des coordonnées locales au menu.
fn group_popup_row_at(p: &GroupPopup, cx: f32, cy: f32) -> Option<usize> {
    if cx >= p.pad
        && cx <= p.width - p.pad
        && cy >= p.pad
        && cy <= p.pad + p.visible_rows as f32 * p.row_h
    {
        let local = ((cy - p.pad) / p.row_h).floor() as usize;
        let idx = p.scroll + local;
        if idx < p.items.len() {
            return Some(idx);
        }
    }
    None
}

/// Crochet souris global pendant qu'un menu de groupe est ouvert : survol, clics
/// (même en dehors du menu, sans voler le focus), molette. Les clics sont avalés et
/// renvoyés à la fenêtre du menu pour être traités dans le gestionnaire habituel.
unsafe extern "system" fn popup_mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(HHOOK::default(), code, wp, lp);
    }
    let ptr = APP_PTR.load(Ordering::Relaxed);
    if ptr.is_null() {
        return CallNextHookEx(HHOOK::default(), code, wp, lp);
    }
    let app = &mut *ptr;
    let Some(popup_hwnd) = app.group_popup.as_ref().map(|p| p.hwnd) else {
        return CallNextHookEx(HHOOK::default(), code, wp, lp);
    };
    let msg = wp.0 as u32;
    let info = &*(lp.0 as *const MSLLHOOKSTRUCT);
    let (sx, sy) = (info.pt.x, info.pt.y);
    let packed = (((sy as u32) & 0xFFFF) << 16) | ((sx as u32) & 0xFFFF);
    match msg {
        WM_MOUSEMOVE => {
            // Glisser-déposer : tant que le bouton est maintenu, on déplace la ligne
            // sous le curseur (les mouvements ne sont pas avalés pour ne pas gêner le curseur).
            let mut need_render = false;
            if let Some(p) = app.group_popup.as_mut() {
                let (cx, cy) = group_popup_local(p, sx, sy);
                if let Some(start) = p.press_screen {
                    if !p.drag_active
                        && ((sx - start.0).abs() + (sy - start.1).abs()) >= 6
                    {
                        p.drag_active = true;
                        p.drag_index = p.pressed;
                        need_render = true;
                    }
                    if p.drag_active {
                        let max_local = p.visible_rows.saturating_sub(1) as f32;
                        let raw_local = if cy < p.pad {
                            0.0
                        } else {
                            ((cy - p.pad) / p.row_h).floor()
                        };
                        let target = (p.scroll + raw_local.clamp(0.0, max_local) as usize)
                            .min(p.items.len().saturating_sub(1));
                        if let Some(cur) = p.drag_index {
                            if cur != target && cur < p.items.len() && target < p.items.len() {
                                let it = p.items.remove(cur);
                                p.items.insert(target, it);
                                p.drag_index = Some(target);
                                p.hover = Some(target);
                                need_render = true;
                            } else if p.hover != Some(target) {
                                p.hover = Some(target);
                                need_render = true;
                            }
                        }
                    }
                } else {
                    let new_hover = group_popup_row_at(p, cx, cy);
                    if p.hover != new_hover {
                        p.hover = new_hover;
                        need_render = true;
                    }
                }
            }
            if need_render {
                app.render_group_popup();
            }
            CallNextHookEx(HHOOK::default(), code, wp, lp)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let _ = PostMessageW(
                popup_hwnd,
                WM_APP_POPUP_CLICK,
                WPARAM(msg as usize),
                LPARAM(packed as isize),
            );
            LRESULT(1)
        }
        WM_LBUTTONUP => {
            let _ = PostMessageW(
                popup_hwnd,
                WM_APP_POPUP_UP,
                WPARAM(0),
                LPARAM(packed as isize),
            );
            LRESULT(1)
        }
        WM_MOUSEWHEEL => {
            let delta = ((info.mouseData >> 16) as u16) as i16 as i32;
            let wpw = ((delta as u32 & 0xFFFF) << 16) as usize;
            let _ = PostMessageW(
                popup_hwnd,
                WM_MOUSEWHEEL,
                WPARAM(wpw),
                LPARAM(packed as isize),
            );
            LRESULT(1)
        }
        _ => CallNextHookEx(HHOOK::default(), code, wp, lp),
    }
}

pub fn run(start_with_settings: bool) -> i32 {
    let dir = config::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    util::set_log_path(dir.join("rustdock.log"));
    std::panic::set_hook(Box::new(|info| {
        util::log(&format!("PANIC: {info}"));
    }));

    platform::enable_dpi_awareness();
    platform::co_init();
    icons::warmup();

    // Instance unique : si RustDock tourne déjà, on lui demande de s'afficher. Après une
    // mise à jour, le nouveau processus attend que l'ancien libère le mutex (jusqu'à 15 s).
    let mutex_name = wide("Local\\RustDock.SingleInstance");
    let after_update = std::env::var("RUSTDOCK_AFTER_UPDATE_PID").is_ok();
    std::env::remove_var("RUSTDOCK_AFTER_UPDATE_PID");
    let mut attempts = 0;
    let (mutex, already) = loop {
        let m = unsafe { CreateMutexW(None, BOOL(0), PCWSTR(mutex_name.as_ptr())) };
        let already = unsafe { GetLastError() == ERROR_ALREADY_EXISTS };
        if already && after_update && attempts < 150 {
            attempts += 1;
            if let Ok(h) = m {
                unsafe {
                    let _ = CloseHandle(h);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        break (m, already);
    };
    let show_msg = unsafe { RegisterWindowMessageW(w!("RustDockShowMessage")) };
    if already {
        // Réveille l'instance existante (message diffusé à toutes les fenêtres de haut niveau).
        unsafe {
            let _ = PostMessageW(HWND_BROADCAST, show_msg, WPARAM(0), LPARAM(0));
        }
        if let Ok(h) = mutex {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
        return 0;
    }
    // Ancien exécutable laissé par la mise à jour qui vient de nous relancer.
    update::cleanup_old_executable();

    let cfg = config::load_or_default(&dir);
    platform::set_autostart(cfg.start_on_login);
    let (update_tx, update_rx) = mpsc::channel();

    let mut app = Box::new(App {
        config: cfg,
        data_dir: dir,
        renderer: Renderer::new(),
        dock: Dock::new(),
        extra_docks: Vec::new(),
        parked_docks: Vec::new(),
        monitors: Vec::new(),
        settings: SettingsView::new(),
        dock_hwnd: HWND::default(),
        settings_hwnd: None,
        windows: Vec::new(),
        modal_depth: 0,
        dpi_scale: platform::system_scale(),
        work: platform::primary_work_area(),
        tray_icon: HICON::default(),
        taskbar_created_msg: 0,
        show_msg,
        pending_focus: None,
        pending_import: None,
        suggestions: Vec::new(),
        suggestion_view: Vec::new(),
        scroll_drag: None,
        recycle_full: platform::recycle_bin_has_items(),
        last_recycle_check: Instant::now(),
        last_clock_key: {
            let lt = platform::local_time();
            (lt.year, lt.month, lt.day, lt.hour, lt.minute)
        },
        update_tx,
        update_rx,
        last_update_notified: None,
        app_drag: None,
        group_popup: None,
        mutex: mutex.unwrap_or_default(),
    });

    let raw = &mut *app as *mut App;
    APP_PTR.store(raw, Ordering::Relaxed);

    unsafe { app.init(start_with_settings); }
    app.message_loop();
    app.cleanup();

    APP_PTR.store(ptr::null_mut(), Ordering::Relaxed);
    drop(app);
    0
}

impl App {
    unsafe fn init(&mut self, start_with_settings: bool) {
        let hinst = HINSTANCE(GetModuleHandleW(None).map(|h| h.0).unwrap_or(ptr::null_mut()));
        let cursor = LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default();

        let wc = WNDCLASSW {
            style: WNDCLASS_STYLES(0),
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: HICON::default(),
            hCursor: cursor,
            hbrBackground: HBRUSH::default(),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: DOCK_CLASS,
        };
        let _ = RegisterClassW(&wc);
        let wc2 = WNDCLASSW {
            lpszClassName: SETTINGS_CLASS,
            ..wc
        };
        let _ = RegisterClassW(&wc2);
        let wc3 = WNDCLASSW {
            lpszClassName: GROUP_MENU_CLASS,
            ..wc2
        };
        let _ = RegisterClassW(&wc3);

        // Fenêtre du dock : layered, topmost, sans activation, sans bouton dans la barre des tâches.
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        match CreateWindowExW(
            ex,
            DOCK_CLASS,
            w!("RustDock"),
            WS_POPUP,
            0,
            0,
            120,
            120,
            None,
            None,
            hinst,
            None,
        ) {
            Ok(hwnd) => {
                self.dock_hwnd = hwnd;
                self.dock.hwnd = hwnd;
            }
            Err(e) => {
                util::log(&format!("CreateWindowExW(dock) a échoué: {e}"));
                return;
            }
        }

        // Fenêtre de paramètres : vraie fenêtre Windows classique (barre de titre + cadre),
        // opaque, normale (pas topmost) : elle reste ouverte quand on change d'application.
        let ex2 = WS_EX_APPWINDOW;
        match CreateWindowExW(
            ex2,
            SETTINGS_CLASS,
            w!("RustDock — Paramètres"),
            WS_CAPTION | WS_SYSMENU,
            0,
            0,
            640,
            640,
            None,
            None,
            hinst,
            None,
        ) {
            Ok(hwnd) => {
                self.settings.hwnd = hwnd;
                self.settings_hwnd = Some(hwnd);
            }
            Err(e) => util::log(&format!("CreateWindowExW(settings) a échoué: {e}")),
        }

        // Icône de tray (ressource ICON n°1 embarquée par winres, sinon icône par défaut)
        let cx = GetSystemMetrics(SM_CXSMICON);
        let cy = GetSystemMetrics(SM_CYSMICON);
        let mut hicon = HICON::default();
        if let Ok(h) = LoadImageW(
            hinst,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        ) {
            if !h.0.is_null() {
                hicon = HICON(h.0);
            }
        }
        if hicon.0.is_null() {
            hicon = LoadIconW(HINSTANCE::default(), IDI_APPLICATION).unwrap_or_default();
        }
        self.tray_icon = hicon;
        // Icône de la barre de titre de la fenêtre de paramètres (petite + grande).
        if let Some(sh) = self.settings_hwnd {
            let big_ic = LoadImageW(hinst, PCWSTR(1 as *const u16), IMAGE_ICON, 32, 32, LR_DEFAULTCOLOR)
                .map(|h| h.0 as isize)
                .unwrap_or(hicon.0 as isize);
            unsafe {
                let _ = SendMessageW(sh, WM_SETICON, WPARAM(1), LPARAM(big_ic));
                let _ = SendMessageW(sh, WM_SETICON, WPARAM(0), LPARAM(hicon.0 as isize));
            }
        }
        self.add_tray();
        self.taskbar_created_msg = RegisterWindowMessageW(w!("TaskbarCreated"));

        // Écrans connectés et écran principal système (pour la fenêtre de paramètres)
        self.monitors = platform::enumerate_monitors();
        self.normalize_screens();
        let sys_primary = self.system_primary_monitor();
        self.dpi_scale = sys_primary.dpi as f32 / 96.0;
        self.work = sys_primary.work;
        self.dock.monitor = sys_primary;

        let entries = self.build_entries();
        self.dock.sync_entries(entries);
        self.refresh_running_states();

        // Docks supplémentaires selon la sélection d'écrans de la configuration
        self.sync_docks();

        // État initial
        self.dock.visible = true;
        for e in self.extra_docks.iter_mut() {
            e.dock.visible = true;
        }
        self.apply_layout();
        self.dock.last_tick = Instant::now();
        let _ = DragAcceptFiles(self.dock_hwnd, true);
        for i in 0..self.dock_count() {
            self.with_dock(i, |app| {
                let _ = ShowWindow(app.dock_hwnd, SW_SHOWNOACTIVATE);
                app.dock.render(&app.renderer, &app.config);
            });
        }
        SetTimer(self.dock_hwnd, TIMER_POLL, 250, None);
        // Mises à jour : première vérification au lancement, puis toutes les 30 minutes.
        SetTimer(self.dock_hwnd, TIMER_UPDATE, update::CHECK_INTERVAL_MS, None);

        // Premier lancement : on écrit tout de suite la configuration pour qu'elle soit
        // facile à consulter / modifier dans %APPDATA%\RustDock\config.json.
        if !config::config_path(&self.data_dir).exists() {
            self.persist();
        }

        if start_with_settings {
            self.open_settings();
        }
        self.update_hotkey_hook();
        self.start_update_check(false);
    }

    fn message_loop(&mut self) {
        let mut msg = MSG::default();
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
    }

    fn cleanup(&mut self) {
        self.close_group_popup();
        self.uninstall_hotkey_hook();
        self.persist();
        self.remove_tray();
        unsafe {
            if let Some(h) = self.settings_hwnd {
                if !h.0.is_null() {
                    let _ = DestroyWindow(h);
                }
            }
            if !self.dock_hwnd.0.is_null() {
                let _ = DestroyWindow(self.dock_hwnd);
            }
            for e in self.extra_docks.drain(..) {
                if !e.hwnd.0.is_null() {
                    let _ = DestroyWindow(e.hwnd);
                }
            }
        }
        if !self.tray_icon.0.is_null() {
            unsafe {
                let _ = DestroyIcon(self.tray_icon);
            }
            self.tray_icon = HICON::default();
        }
        unsafe {
            if !self.mutex.0.is_null() {
                let _ = CloseHandle(self.mutex);
                self.mutex = HANDLE::default();
            }
        }
    }

    // -----------------------------------------------------------------------
    // Construction des entrées & icônes
    // -----------------------------------------------------------------------

    /// Charge une icône depuis une « source » : image, exécutable, raccourci, dossier,
    /// emplacement shell (`shell:RecycleBinFolder`, `shell:AppsFolder\…`) ou URL.
    /// Sert pour l'icône d'une application comme pour une icône personnalisée / de groupe.
    fn load_icon_source(&self, src: &str, name: &str) -> Option<Pixmap> {
        self.load_icon_source_depth(src, name, 0)
    }

    fn load_icon_source_depth(&self, src: &str, name: &str, depth: u32) -> Option<Pixmap> {
        if depth > 4 {
            return None;
        }
        let c = src.trim();
        if c.is_empty() {
            return None;
        }
        let lower = c.to_lowercase();
        // Application du Microsoft Store / UWP (chemin virtuel AppsFolder).
        if let Some(rest) = lower
            .strip_prefix("shell:appsfolder\\")
            .or_else(|| lower.strip_prefix("shell:appsfolder/"))
        {
            let aumid = &c[c.len() - rest.len()..];
            if let Some(p) = icons::store_app_icon(aumid) {
                return Some(p);
            }
        }
        if lower.starts_with("shell:") {
            // Emplacement shell (Corbeille, dossiers spéciaux, applications du Store…).
            if let Some(p) = icons::shell_item_icon(c) {
                return Some(p);
            }
            return icons::shell_icon(c);
        }
        if lower.starts_with("http://") || lower.starts_with("https://") {
            return Some(self.renderer.letter_icon(name, 256));
        }
        let path = std::path::Path::new(c);
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if matches!(ext.as_str(), "png" | "ico" | "jpg" | "jpeg" | "bmp" | "webp") {
            if let Some(p) = icons::load_image_file(c) {
                return Some(p);
            }
        }
        if matches!(ext.as_str(), "exe" | "dll" | "cpl" | "scr") {
            if let Some(p) = icons::file_icon_clean(c, 0) {
                return Some(p);
            }
        }
        if ext == "url" {
            return Some(self.renderer.letter_icon(name, 256));
        }
        if ext == "lnk" {
            // Icône de la cible du raccourci (propre, sans flèche), puis du raccourci lui-même.
            if let Some(sc) = platform::resolve_shortcut(c) {
                let loc = sc.icon_location.trim();
                let lext = std::path::Path::new(loc)
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if !loc.is_empty() && std::path::Path::new(loc).exists() {
                    if matches!(lext.as_str(), "png" | "ico" | "jpg" | "jpeg" | "bmp" | "webp") {
                        if let Some(p) = icons::load_image_file(loc) {
                            return Some(p);
                        }
                    }
                    if let Some(p) = icons::file_icon_clean(loc, sc.icon_index) {
                        return Some(p);
                    }
                }
                let target = sc.target.trim();
                if !target.is_empty() && std::path::Path::new(target).exists() {
                    let text = target.to_lowercase();
                    if text.ends_with(".exe") || text.ends_with(".dll") {
                        if let Some(p) = icons::file_icon_clean(target, 0) {
                            return Some(p);
                        }
                    }
                }
            }
            if let Some(p) = icons::shell_item_icon(c) {
                return Some(p);
            }
            return icons::shell_icon(c);
        }
        if path.is_dir() {
            // Dossier : icône shell 256 px par son élément (sans badge de raccourci).
            if let Some(p) = icons::shell_item_icon(c) {
                return Some(p);
            }
            return icons::shell_icon(c);
        }
        // Fichier quelconque : icône shell de l'élément, puis extraction directe.
        if let Some(p) = icons::shell_item_icon(c) {
            return Some(p);
        }
        if let Some(p) = icons::file_icon_clean(c, 0) {
            return Some(p);
        }
        icons::shell_icon(c)
    }

    fn load_item_icon(&self, item: &DockItem, name: &str, resolved: &ResolvedItem) -> Pixmap {
        // Icône personnalisée (chemin d'image, exécutable, dossier, appli du Store ou
        // icône d'une application d'un groupe).
        if let Some(custom) = &item.icon {
            if let Some(p) = self.load_icon_source(custom, name) {
                return p;
            }
        }
        // Application du Microsoft Store / UWP : icône via son AppUserModelID.
        if let Some(aumid) = item
            .path
            .strip_prefix("shell:AppsFolder\\")
            .or_else(|| item.path.strip_prefix("shell:AppsFolder/"))
        {
            if let Some(p) = icons::store_app_icon(aumid) {
                return p;
            }
        }
        if resolved.is_url {
            return self.renderer.letter_icon(name, 256);
        }
        if item.path.to_lowercase().starts_with("shell:") {
            if let Some(p) = self.load_icon_source(&item.path, name) {
                return p;
            }
        }
        let ext = std::path::Path::new(&item.path)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "png" | "ico" | "jpg" | "jpeg" | "bmp" | "webp" => {
                if let Some(p) = icons::load_image_file(&item.path) {
                    return p;
                }
            }
            "exe" | "dll" | "cpl" | "scr" => {
                if let Some(p) = icons::file_icon_clean(&item.path, 0) {
                    return p;
                }
            }
            "lnk" => {
                if let Some(p) = self.load_icon_source(&item.path, name) {
                    return p;
                }
            }
            "url" => {
                return self.renderer.letter_icon(name, 256);
            }
            _ => {}
        }
        // Dossiers, fichiers et emplacements shell : icône 256 px propre (Documents,
        // Téléchargements, Corbeille…) ; repli sur l'ancienne extraction.
        if let Some(p) = icons::shell_item_icon(&item.path) {
            return p;
        }
        if let Some(p) = icons::shell_icon(&item.path) {
            return p;
        }
        self.renderer.letter_icon(name, 256)
    }

    /// Icône d'aperçu (liste Applications) pour le widget horloge : cadran analogique.
    fn make_clock_list_icon(&self) -> Pixmap {
        let Some(mut pm) = Pixmap::new(128, 128) else {
            return self.renderer.letter_icon("H", 128);
        };
        render::fill_round_rect_color(&mut pm, 6.0, 6.0, 116.0, 116.0, 58.0, render::rgba(238, 242, 250, 248));
        render::stroke_round_rect(
            &mut pm,
            6.5,
            6.5,
            115.0,
            115.0,
            57.5,
            render::rgba(96, 110, 138, 225),
            5.0,
        );
        let tick = render::rgba(96, 110, 138, 190);
        for (x, y, w, h) in [
            (60.0, 16.0, 8.0, 11.0),
            (60.0, 101.0, 8.0, 11.0),
            (16.0, 60.0, 11.0, 8.0),
            (101.0, 60.0, 11.0, 8.0),
        ] {
            render::fill_round_rect_color(&mut pm, x, y, w, h, 3.0, tick);
        }
        let draw_hand = |pm: &mut Pixmap, angle_deg: f32, len: f32, width: f32| {
            let a = angle_deg.to_radians();
            let ex = 64.0 + a.sin() * len;
            let ey = 64.0 - a.cos() * len;
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(64.0, 64.0);
            pb.line_to(ex, ey);
            if let Some(path) = pb.finish() {
                let mut paint = tiny_skia::Paint::default();
                paint.anti_alias = true;
                paint.set_color(render::rgba(38, 44, 58, 245));
                let stroke = tiny_skia::Stroke {
                    width,
                    line_cap: tiny_skia::LineCap::Round,
                    ..Default::default()
                };
                pm.stroke_path(
                    &path,
                    &paint,
                    &stroke,
                    tiny_skia::Transform::identity(),
                    None,
                );
            }
        };
        draw_hand(&mut pm, 305.0, 28.0, 7.0); // aiguille des heures (~10 h)
        draw_hand(&mut pm, 60.0, 40.0, 4.5); // aiguille des minutes (~10 min)
        render::fill_round_rect_color(&mut pm, 57.0, 57.0, 14.0, 14.0, 7.0, render::rgba(38, 44, 58, 245));
        render::fill_round_rect_color(&mut pm, 60.0, 60.0, 8.0, 8.0, 4.0, render::rgba(255, 255, 255, 240));
        pm
    }

    /// Icône du bouton « Démarrer » (logo Windows à quatre carrés bleus).
    fn make_start_menu_icon(&self) -> Pixmap {
        let Some(mut pm) = Pixmap::new(256, 256) else {
            return self.renderer.letter_icon("⊞", 256);
        };
        let quads: [(f32, f32, [u8; 3]); 4] = [
            (24.0, 24.0, [76, 194, 255]),
            (138.0, 24.0, [0, 164, 239]),
            (24.0, 138.0, [0, 164, 239]),
            (138.0, 138.0, [0, 110, 200]),
        ];
        for (x, y, c) in quads {
            render::fill_round_rect_color(&mut pm, x, y, 94.0, 94.0, 16.0, render::rgba(c[0], c[1], c[2], 255));
        }
        pm
    }

    fn make_entry(&self, item: &DockItem) -> DockEntry {
        let name = item.display_name();
        // Widget horloge : dessiné dynamiquement dans le dock (icône = cadran pour la liste).
        if item.clock {
            return DockEntry {
                icon: self.make_clock_list_icon(),
                resolved: ResolvedItem::default(),
                name: String::new(),
                run: RunState::default(),
                children: Vec::new(),
                is_group: false,
                separator: false,
                clock: true,
                start_menu: false,
            };
        }
        // Bouton « Démarrer » : ouvre le menu Démarrer de Windows.
        if item.start_menu {
            return DockEntry {
                icon: self.make_start_menu_icon(),
                resolved: ResolvedItem::default(),
                name: pick(self.config.language, "Démarrer", "Start").to_string(),
                run: RunState::default(),
                children: Vec::new(),
                is_group: false,
                separator: false,
                clock: false,
                start_menu: true,
            };
        }
        // Séparateur visuel : petit trait (icône d'aperçu pour la liste Applications).
        if item.separator {
            let mut pm = Pixmap::new(64, 64)
                .unwrap_or_else(|| self.renderer.letter_icon("|", 64));
            render::fill_round_rect_color(
                &mut pm,
                29.0,
                10.0,
                6.0,
                44.0,
                3.0,
                render::rgba(210, 214, 222, 220),
            );
            return DockEntry {
                icon: pm,
                resolved: ResolvedItem::default(),
                name: String::new(),
                run: RunState::default(),
                children: Vec::new(),
                is_group: false,
                separator: true,
                clock: false,
                start_menu: false,
            };
        }
        // Groupe personnalisé : icône de dossier (ou icône personnalisée) ouvrant un menu
        // listant ses applications.
        if let Some(kids) = &item.children {
            let mut children = Vec::new();
            for c in kids {
                let cname = c.display_name();
                let resolved = if c.children.is_some() {
                    ResolvedItem::default()
                } else {
                    platform::resolve_item(c)
                };
                let icon = if c.children.is_some() {
                    self.renderer.letter_icon(&cname, 256)
                } else {
                    self.load_item_icon(c, &cname, &resolved)
                };
                children.push(DockChild {
                    icon,
                    resolved,
                    name: cname,
                    path: c.path.clone(),
                });
            }
            let has_custom = item
                .icon
                .as_ref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            let icon = if has_custom {
                self.load_item_icon(item, &name, &ResolvedItem::default())
            } else {
                self.make_group_icon(&children)
            };
            return DockEntry {
                icon,
                resolved: ResolvedItem::default(),
                name,
                run: RunState::default(),
                children,
                is_group: true,
                separator: false,
                clock: false,
                start_menu: false,
            };
        }
        let resolved = platform::resolve_item(item);
        let icon = self.load_item_icon(item, &name, &resolved);
        DockEntry {
            icon,
            resolved,
            name,
            run: RunState::default(),
            children: Vec::new(),
            is_group: false,
            separator: false,
            clock: false,
            start_menu: false,
        }
    }

    /// Icône par défaut d'un groupe : dossier translucide avec un aperçu des applications.
    fn make_group_icon(&self, children: &[DockChild]) -> Pixmap {
        let Some(mut pm) = Pixmap::new(256, 256) else {
            return self.renderer.letter_icon("Groupe", 256);
        };
        let tile = render::rgba(244, 248, 255, 236);
        // Silhouette de dossier : onglet + corps.
        render::fill_round_rect_color(&mut pm, 30.0, 26.0, 108.0, 64.0, 24.0, tile);
        render::fill_round_rect_color(&mut pm, 24.0, 58.0, 208.0, 176.0, 34.0, tile);
        render::stroke_round_rect(&mut pm, 26.0, 60.0, 204.0, 172.0, 32.0, render::rgba(120, 140, 175, 110), 3.0);
        match children.len() {
            0 => {
                // Groupe vide : quatre emplacements en pointillés discrets.
                for (gx, gy) in [(64.0, 96.0), (132.0, 96.0), (64.0, 152.0), (132.0, 152.0)] {
                    render::fill_round_rect_color(&mut pm, gx, gy, 56.0, 44.0, 12.0, render::rgba(130, 145, 172, 70));
                }
            }
            1 => {
                render::blit_scaled(&mut pm, &children[0].icon, 66.0, 82.0, 124.0, 124.0, 1.0, 22.0);
            }
            2 => {
                for (i, c) in children.iter().take(2).enumerate() {
                    let x = if i == 0 { 46.0 } else { 126.0 };
                    render::blit_scaled(&mut pm, &c.icon, x, 104.0, 84.0, 84.0, 1.0, 16.0);
                }
            }
            _ => {
                let mut k = 0;
                for row in 0..2 {
                    for col in 0..2 {
                        if let Some(c) = children.get(k) {
                            let x = 52.0 + col as f32 * 78.0;
                            let y = 82.0 + row as f32 * 66.0;
                            render::blit_scaled(&mut pm, &c.icon, x, y, 66.0, 66.0, 1.0, 12.0);
                        }
                        k += 1;
                    }
                }
            }
        }
        pm
    }

    fn build_entries(&self) -> Vec<DockEntry> {
        // Chaque dock prend sa propre liste en mode « une liste par écran »,
        // ou la liste commune sinon.
        let items = self.config.items_ref(&self.dock.monitor.device);
        items.iter().map(|it| self.make_entry(it)).collect()
    }

    // -----------------------------------------------------------------------
    // Config, géométrie, sauvegarde
    // -----------------------------------------------------------------------

    fn persist(&mut self) {
        if let Err(e) = config::save(&self.data_dir, &self.config) {
            util::log(&format!("échec de sauvegarde de la config: {e}"));
        }
    }

    // -----------------------------------------------------------------------
    // Multi-écrans : gestion des docks (principal + secondaires)
    // -----------------------------------------------------------------------

    /// Nombre total de docks (courant + secondaires + ceux garés par un `with_dock`).
    fn dock_count(&self) -> usize {
        1 + self.extra_docks.len() + self.parked_docks.len()
    }

    /// Exécute `f` avec le dock d'index `idx` (parmi TOUS les docks) installé comme dock
    /// courant (`self.dock` / `self.dock_hwnd`), puis remet le dock précédent en place.
    /// Compatible avec les appels imbriqués : les docks mis de côté vont dans `parked_docks`.
    fn with_dock<R>(&mut self, idx: usize, f: impl FnOnce(&mut App) -> R) -> R {
        if idx == 0 {
            return f(self);
        }
        enum Origin {
            Extra(usize),
            Parked,
        }
        let (target_hwnd, target_dock, origin) = if idx - 1 < self.extra_docks.len() {
            let pos = idx - 1;
            let e = self.extra_docks.remove(pos);
            (e.hwnd, e.dock, Origin::Extra(pos))
        } else {
            let k = (idx - 1 - self.extra_docks.len()).min(self.parked_docks.len().saturating_sub(1));
            let e = self.parked_docks.remove(k);
            (e.hwnd, e.dock, Origin::Parked)
        };
        let saved_dock = std::mem::replace(&mut self.dock, target_dock);
        let saved_hwnd = std::mem::replace(&mut self.dock_hwnd, target_hwnd);
        self.parked_docks.push(DockInstance {
            hwnd: saved_hwnd,
            dock: saved_dock,
        });
        let r = f(self);
        // `f` a pu imbriquer des with_dock : le dock d'origine est au sommet de la pile.
        let saved = self.parked_docks.pop().unwrap_or(DockInstance {
            hwnd: self.dock_hwnd,
            dock: Dock::new(),
        });
        let used_dock = std::mem::replace(&mut self.dock, saved.dock);
        self.dock_hwnd = saved.hwnd;
        match origin {
            Origin::Extra(pos) => {
                let pos = pos.min(self.extra_docks.len());
                self.extra_docks.insert(
                    pos,
                    DockInstance {
                        hwnd: target_hwnd,
                        dock: used_dock,
                    },
                );
            }
            Origin::Parked => {
                self.parked_docks.push(DockInstance {
                    hwnd: target_hwnd,
                    dock: used_dock,
                });
            }
        }
        r
    }

    /// Reconstruit les entrées de TOUS les docks depuis la configuration.
    fn rebuild_all_docks(&mut self) {
        let n = self.dock_count();
        for i in 0..n {
            self.with_dock(i, |app| {
                let entries = app.build_entries();
                app.dock.sync_entries(entries);
                app.dock.reset_motion();
            });
        }
    }

    fn system_primary_monitor(&self) -> platform::MonitorInfo {
        self.monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| self.monitors.first())
            .cloned()
            .unwrap_or_default()
    }

    /// Écrans sur lesquels le dock doit être affiché (ceux cochés dans les réglages ;
    /// au moins l'écran principal en secours).
    fn selected_monitors(&self) -> Vec<platform::MonitorInfo> {
        let primary = self.system_primary_monitor();
        if self.config.screens.is_empty() {
            return vec![primary];
        }
        let v: Vec<platform::MonitorInfo> = self
            .monitors
            .iter()
            .filter(|m| self.config.screen_or_default(&m.device).enabled)
            .cloned()
            .collect();
        if v.is_empty() {
            vec![primary]
        } else {
            v
        }
    }

    /// Complète les réglages par écran pour les moniteurs détectés et borne l'écran édité.
    fn normalize_screens(&mut self) {
        let list: Vec<(String, bool)> = self
            .monitors
            .iter()
            .map(|m| (m.device.clone(), m.is_primary))
            .collect();
        self.config.ensure_screens(&list);
        // Ne jamais laisser le dock sans aucun écran actif (config par défaut prévue pour
        // une autre machine, écran débranché…) : on réactive l'écran principal détecté.
        if !self.config.screens.iter().any(|s| s.enabled) {
            if let Some(m) = self
                .monitors
                .iter()
                .find(|m| m.is_primary)
                .or_else(|| self.monitors.first())
            {
                self.config.ensure_screen(&m.device).enabled = true;
            }
        }
        let devices: Vec<String> = self.monitors.iter().map(|m| m.device.clone()).collect();
        self.config.ensure_screen_apps(&devices);
        self.config.ensure_screen_icons(&devices);
        let n = self.monitors.len();
        if n == 0 {
            self.settings.edit_screen = 0;
            self.settings.icon_screen = 0;
        } else {
            if self.settings.edit_screen >= n {
                self.settings.edit_screen = n - 1;
            }
            if self.settings.icon_screen >= n {
                self.settings.icon_screen = n - 1;
            }
        }
    }

    /// Périphérique de l'écran en cours de réglage dans les paramètres.
    fn edit_screen_device(&self) -> String {
        if self.monitors.is_empty() {
            return String::new();
        }
        let i = self.settings.edit_screen.min(self.monitors.len() - 1);
        self.monitors[i].device.clone()
    }

    /// Portée des applications éditée dans l'onglet Applications : chaîne vide en mode
    /// « mêmes applications partout », périphérique de l'écran réglé sinon.
    fn edit_apps_device(&self) -> String {
        if self.config.shared_apps {
            String::new()
        } else {
            self.edit_screen_device()
        }
    }

    /// Périphérique du dock en cours (pour ses propres applications en mode indépendant).
    fn cur_device(&self) -> String {
        self.dock.monitor.device.clone()
    }

    /// Portée d'un curseur : les 4 curseurs d'icônes suivent l'écran de l'onglet Icône,
    /// les autres (coins, délai, marge, opacité) suivent l'écran de Position / Style.
    fn slider_scope_device(&self, i: usize) -> String {
        if settings::is_icon_slider(i) {
            self.icon_scope_device()
        } else {
            self.edit_screen_device()
        }
    }

    /// Échange deux éléments de la liste de la portée `dev` et répercute l'ordre sur les
    /// docks concernés (tous en mode partagé, ceux de l'écran `dev` en mode indépendant).
    fn swap_apps_in_scope(&mut self, dev: &str, a: usize, b: usize) -> bool {
        if !self.config.swap_items_scoped(dev, a, b) {
            return false;
        }
        if self.config.shared_apps {
            self.dock.swap_entries(a, b);
            for e in self.extra_docks.iter_mut() {
                e.dock.swap_entries(a, b);
            }
            for e in self.parked_docks.iter_mut() {
                e.dock.swap_entries(a, b);
            }
        } else {
            if self.dock.monitor.device.eq_ignore_ascii_case(dev) {
                self.dock.swap_entries(a, b);
            }
            for e in self.extra_docks.iter_mut() {
                if e.dock.monitor.device.eq_ignore_ascii_case(dev) {
                    e.dock.swap_entries(a, b);
                }
            }
            for e in self.parked_docks.iter_mut() {
                if e.dock.monitor.device.eq_ignore_ascii_case(dev) {
                    e.dock.swap_entries(a, b);
                }
            }
        }
        true
    }

    /// Met à jour les infos écran (zone de travail, DPI) de tous les docks existants.
    fn refresh_dock_monitors(&mut self) {
        let find = |monitors: &[platform::MonitorInfo], dev: &str| -> Option<platform::MonitorInfo> {
            monitors
                .iter()
                .find(|m| m.device.eq_ignore_ascii_case(dev))
                .cloned()
        };
        if let Some(m) = find(&self.monitors, &self.dock.monitor.device) {
            self.dock.monitor = m;
        }
        for e in self.extra_docks.iter_mut() {
            if let Some(m) = find(&self.monitors, &e.dock.monitor.device) {
                e.dock.monitor = m;
            }
        }
        for e in self.parked_docks.iter_mut() {
            if let Some(m) = find(&self.monitors, &e.dock.monitor.device) {
                e.dock.monitor = m;
            }
        }
    }

    fn create_extra_dock(&mut self, monitor: platform::MonitorInfo) {
        let hinst = unsafe {
            HINSTANCE(GetModuleHandleW(None).map(|h| h.0).unwrap_or(ptr::null_mut()))
        };
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        match unsafe {
            CreateWindowExW(
                ex,
                DOCK_CLASS,
                w!("RustDock"),
                WS_POPUP,
                0,
                0,
                120,
                120,
                None,
                None,
                hinst,
                None,
            )
        } {
            Ok(hwnd) => {
                let mut d = Dock::new();
                d.hwnd = hwnd;
                d.monitor = monitor;
                d.dpi_scale = d.monitor.dpi as f32 / 96.0;
                d.visible = self.dock.visible;
                let show = d.visible;
                self.extra_docks.push(DockInstance { hwnd, dock: d });
                unsafe {
                    let _ = DragAcceptFiles(hwnd, true);
                    if show {
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    }
                }
            }
            Err(e) => util::log(&format!("CreateWindowExW(dock secondaire) a échoué: {e}")),
        }
    }

    /// Aligne les fenêtres de dock sur les écrans sélectionnés dans la configuration.
    fn sync_docks(&mut self) {
        if self.monitors.is_empty() {
            self.monitors = platform::enumerate_monitors();
        }
        let targets = self.selected_monitors();

        // 1) Retirer les docks secondaires dont l'écran n'est plus ciblé.
        let mut kept = Vec::new();
        for e in self.extra_docks.drain(..) {
            if targets
                .iter()
                .any(|t| t.device.eq_ignore_ascii_case(&e.dock.monitor.device))
            {
                kept.push(e);
            } else {
                unsafe {
                    let _ = DestroyWindow(e.hwnd);
                }
            }
        }
        self.extra_docks = kept;

        // 2) Le dock principal doit être sur un écran ciblé.
        let primary_ok = targets
            .iter()
            .any(|t| t.device.eq_ignore_ascii_case(&self.dock.monitor.device));
        if !primary_ok {
            let first = targets[0].clone();
            let mut kept = Vec::new();
            for e in self.extra_docks.drain(..) {
                if e.dock.monitor.device.eq_ignore_ascii_case(&first.device) {
                    unsafe {
                        let _ = DestroyWindow(e.hwnd);
                    }
                } else {
                    kept.push(e);
                }
            }
            self.extra_docks = kept;
            self.dock.monitor = first;
            self.dock.dpi_scale = self.dock.monitor.dpi as f32 / 96.0;
        }

        // 3) Créer les docks manquants pour les autres écrans ciblés.
        let missing: Vec<platform::MonitorInfo> = targets
            .iter()
            .filter(|t| {
                !self
                    .dock
                    .monitor
                    .device
                    .eq_ignore_ascii_case(&t.device)
                    && !self
                        .extra_docks
                        .iter()
                        .any(|e| e.dock.monitor.device.eq_ignore_ascii_case(&t.device))
            })
            .cloned()
            .collect();
        for t in missing {
            self.create_extra_dock(t);
        }

        // 4) Construire les entrées de tous les docks.
        self.rebuild_all_docks();
        self.refresh_running_states();
    }

    /// Demande une image d'animation sur tous les docks.
    fn request_frame_all(&mut self) {
        let n = self.dock_count();
        for i in 0..n {
            self.with_dock(i, |app| app.request_frame());
        }
    }

    /// Position z de insertion pour `SetWindowPos` selon l'option « Niveau » :
    /// `HWND_BOTTOM` (derrière les fenêtres, défaut) ou `HWND_TOPMOST` (premier plan).
    fn dock_insert_after(&self) -> HWND {
        match self.config.dock_level {
            DockLevel::Top => HWND_TOPMOST,
            DockLevel::Bottom => HWND_BOTTOM,
        }
    }

    /// Dispose le dock courant sur son écran (géométrie, position, rendu).
    fn layout_current_dock(&mut self) {
        if self.dock_hwnd.0.is_null() {
            return;
        }
        let work = self.dock.monitor.work;
        let dpi = (self.dock.monitor.dpi as f32 / 96.0).max(0.5);
        // Position et arrondi des coins propres à l'écran de ce dock.
        let setting = self.config.screen_or_default(&self.dock.monitor.device);
        let edge = setting.position;
        let is_vert = edge.is_vertical();
        let work_w_px = work.right - work.left;
        let work_h_px = work.bottom - work.top;
        let across_work_px = if is_vert { work_h_px } else { work_w_px };
        let across_work_l = across_work_px as f32 / dpi;
        // Réglages d'icônes effectifs de cet écran (communs ou propres à l'écran) et
        // nombre réel d'éléments de CE dock (listes d'applications indépendantes).
        let icons = self.config.icons_scoped(&self.dock.monitor.device);
        let n_items = self.dock.entries.len();
        let geo = dock::compute_geometry_for(&self.config, &icons, n_items, across_work_l, edge);
        let pixel_w = ((if is_vert { geo.depth } else { geo.across }) * dpi).round() as i32;
        let pixel_h = ((if is_vert { geo.across } else { geo.depth }) * dpi).round() as i32;
        let margin_px = (self.config.edge_margin * dpi).round() as i32;
        let (raw_x, raw_y) = match edge {
            DockPosition::Bottom => (
                work.left + (work_w_px - pixel_w) / 2,
                work.bottom - margin_px - pixel_h,
            ),
            DockPosition::Top => (
                work.left + (work_w_px - pixel_w) / 2,
                work.top + margin_px,
            ),
            DockPosition::Left => (
                work.left + margin_px,
                work.top + (work_h_px - pixel_h) / 2,
            ),
            DockPosition::Right => (
                work.right - margin_px - pixel_w,
                work.top + (work_h_px - pixel_h) / 2,
            ),
        };
        let win_x = raw_x.clamp(work.left, (work.right - pixel_w).max(work.left));
        let win_y = raw_y.clamp(work.top, (work.bottom - pixel_h).max(work.top));
        let hwnd = self.dock_hwnd;
        self.dock
            .configure_geometry(geo, win_x, win_y, pixel_w, pixel_h, dpi, setting.radii());
        // Niveau du dock : toujours au premier plan, ou derrière les fenêtres (défaut).
        let insert_after = self.dock_insert_after();
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                insert_after,
                win_x,
                win_y,
                pixel_w,
                pixel_h,
                SWP_NOACTIVATE,
            );
        }
        if self.dock.visible {
            self.dock.render(&self.renderer, &self.config);
        }
    }

    /// Recalcule la géométrie de tous les docks et de la fenêtre de paramètres, puis redessine.
    fn apply_layout(&mut self) {
        if self.dock_hwnd.0.is_null() {
            return;
        }
        let n = self.dock_count();
        for i in 0..n {
            self.with_dock(i, |app| app.layout_current_dock());
        }
        // On ne déplace pas la fenêtre de paramètres pendant qu'elle est ouverte
        // (sinon elle saute quand on change la position ou la taille des icônes).
        if self.settings_hwnd.is_some() && !self.settings.visible {
            self.position_settings();
        }
        if self.settings.visible {
            self.raise_settings_above_dock();
        }
    }

    /// La fenêtre de paramètres reste toujours AU-DESSUS du dock, y compris quand le dock
    /// est réglé « Au premier plan » (seule fenêtre autorisée à passer devant le dock).
    fn raise_settings_above_dock(&self) {
        let Some(hwnd) = self.settings_hwnd else { return };
        if !self.settings.visible || hwnd.0.is_null() {
            return;
        }
        let after = match self.config.dock_level {
            DockLevel::Top => HWND_TOPMOST,
            DockLevel::Bottom => HWND_NOTOPMOST,
        };
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    fn position_settings(&mut self) {
        let Some(hwnd) = self.settings_hwnd else { return };
        let dpi = self.dpi_scale.max(0.5);
        let cw = (settings::WIN_W * dpi).round() as i32;
        let ch = (settings::WIN_H * dpi).round() as i32;
        let style = WS_CAPTION | WS_SYSMENU;
        let ex = WS_EX_APPWINDOW;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        unsafe {
            let _ = AdjustWindowRectEx(&mut rc, style, false, ex);
        }
        let ww = rc.right - rc.left;
        let wh = rc.bottom - rc.top;
        let bw = self.work.right - self.work.left;
        let bh = self.work.bottom - self.work.top;
        let x = (self.work.left + (bw - ww) / 2).clamp(self.work.left, (self.work.right - ww).max(self.work.left));
        let y = (self.work.top + (bh - wh) / 2 - (18.0 * dpi) as i32)
            .clamp(self.work.top, (self.work.bottom - wh).max(self.work.top));
        self.settings.configure(dpi);
        let after = match self.config.dock_level {
            DockLevel::Top => HWND_TOPMOST,
            DockLevel::Bottom => HWND_NOTOPMOST,
        };
        unsafe {
            let _ = SetWindowPos(hwnd, after, x, y, ww, wh, SWP_NOACTIVATE);
        }
    }

    /// Ramène la taille d'icône et l'espacement de la portée éditée dans l'onglet Icône
    /// (commune ou écran sélectionné) dans les limites qui tiennent sur son écran.
    fn clamp_slider_fit(&mut self) {
        if !self.settings.visible {
            return;
        }
        let ctx = self.settings_ctx();
        let device = self.icon_scope_device();
        let mut icons = self.config.icons_scoped(&device);
        let mut changed = false;
        let max_i =
            config::max_icon_size_for_screen(ctx.work_across, ctx.n_items, icons.spacing);
        if icons.icon_size > max_i {
            icons.icon_size = max_i;
            changed = true;
        }
        let max_s =
            config::max_spacing_for_screen(ctx.work_across, ctx.n_items, icons.icon_size);
        if icons.spacing > max_s {
            icons.spacing = max_s;
            changed = true;
        }
        if changed {
            self.config.set_icons_scoped(&device, icons);
            self.persist();
        }
    }

    /// Redessine la fenêtre de paramètres (si elle existe).
    fn render_settings(&mut self) {
        self.clamp_slider_fit();
        let dir = self.data_dir.to_string_lossy().to_string();
        let tab_apps = self.settings.tab == settings::Tab::Applications;

        // Suggestions : filtre de recherche puis chargement des icônes des seules lignes visibles.
        let has_add_modal = self.settings.add_modal.is_some();
        self.suggestion_view.clear();
        if has_add_modal {
            let q = fold_search(
                self.settings
                    .add_modal
                    .as_ref()
                    .map(|m| m.search.trim())
                    .unwrap_or(""),
            );
            for (i, s) in self.suggestions.iter().enumerate() {
                if q.is_empty()
                    || fold_search(&s.name).contains(&q)
                    || fold_search(&s.item.path).contains(&q)
                {
                    self.suggestion_view.push(i);
                }
            }
            let n = self.suggestion_view.len();
            let scroll = self
                .settings
                .add_modal
                .as_ref()
                .map(|m| m.scroll)
                .unwrap_or(0)
                .min(n.saturating_sub(settings::ADD_MODAL_VISIBLE));
            if let Some(am) = self.settings.add_modal.as_mut() {
                am.scroll = scroll;
            }
            let end = (scroll + settings::ADD_MODAL_VISIBLE).min(n);
            for pos in scroll..end {
                let si = self.suggestion_view[pos];
                if self.suggestions[si].icon.is_none() {
                    let item = self.suggestions[si].item.clone();
                    let name = self.suggestions[si].name.clone();
                    let resolved = platform::resolve_item(&item);
                    let icon = self.load_item_icon(&item, &name, &resolved);
                    self.suggestions[si].icon = Some(icon);
                }
            }
        }
        let lang = self.config.language;
        let suggestions: Vec<settings::SuggestedRow> = if has_add_modal {
            self.suggestion_view
                .iter()
                .map(|&si| {
                    let s = &self.suggestions[si];
                    settings::SuggestedRow {
                        icon: s.icon.as_ref(),
                        name: s.name.clone(),
                        detail: if s.item.path.starts_with("shell:AppsFolder") {
                            pick(
                                lang,
                                "Application du Microsoft Store",
                                "Microsoft Store application",
                            )
                            .to_string()
                        } else if s.item.path.eq_ignore_ascii_case("shell:RecycleBinFolder") {
                            pick(lang, "Corbeille Windows", "Windows Recycle Bin").to_string()
                        } else {
                            s.item.path.clone()
                        },
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

        // Applications du dock de la portée éditée (commune ou écran sélectionné).
        let scope = self.edit_apps_device();
        let items_active: Vec<DockItem> = self.config.items_ref(&scope).to_vec();
        let mut rows: Vec<settings::AppRow> = Vec::new();
        let mut local_icons: Vec<Pixmap> = Vec::new();
        if tab_apps {
            let lang = self.config.language;
            // Icônes : celles du dock du même écran si possible (sinon extraction locale).
            let entries_opt: Option<&[DockEntry]> = if self.config.shared_apps {
                Some(self.dock.entries.as_slice())
            } else if self.dock.monitor.device.eq_ignore_ascii_case(&scope) {
                Some(self.dock.entries.as_slice())
            } else {
                self.extra_docks
                    .iter()
                    .find(|e| e.dock.monitor.device.eq_ignore_ascii_case(&scope))
                    .map(|e| e.dock.entries.as_slice())
            };
            let use_entries = entries_opt
                .map(|e| e.len() == items_active.len())
                .unwrap_or(false);
            if !use_entries {
                for it in &items_active {
                    if it.children.is_some() || it.separator || it.clock || it.start_menu {
                        local_icons.push(self.make_entry(it).icon);
                    } else {
                        let resolved = platform::resolve_item(it);
                        let name = it.display_name();
                        local_icons.push(self.load_item_icon(it, &name, &resolved));
                    }
                }
            }
            rows.reserve(items_active.len());
            for (i, it) in items_active.iter().enumerate() {
                let icon: &Pixmap = if use_entries {
                    &entries_opt.unwrap()[i].icon
                } else {
                    &local_icons[i]
                };
                if it.separator {
                    rows.push(settings::AppRow {
                        icon,
                        name: pick(lang, "Séparateur", "Separator").to_string(),
                        detail: pick(
                            lang,
                            "Sépare deux groupes d'icônes sur le dock",
                            "Separates two groups of icons on the dock",
                        )
                        .to_string(),
                        editable: false,
                    });
                    continue;
                }
                if it.clock {
                    rows.push(settings::AppRow {
                        icon,
                        name: pick(lang, "Horloge", "Clock").to_string(),
                        detail: pick(
                            lang,
                            "Affiche l'heure et la date du jour sur le dock",
                            "Shows the current time and date on the dock",
                        )
                        .to_string(),
                        editable: false,
                    });
                    continue;
                }
                if it.start_menu {
                    rows.push(settings::AppRow {
                        icon,
                        name: pick(lang, "Menu Démarrer", "Start menu").to_string(),
                        detail: pick(
                            lang,
                            "Ouvre le menu Démarrer de Windows",
                            "Opens the Windows Start menu",
                        )
                        .to_string(),
                        editable: false,
                    });
                    continue;
                }
                let detail = match &it.children {
                    Some(kids) => format!(
                        "{} · {} {}",
                        pick(lang, "Groupe", "Group"),
                        kids.len(),
                        pick(lang, "application(s)", "app(s)")
                    ),
                    None => it.path.clone(),
                };
                rows.push(settings::AppRow {
                    icon,
                    name: it.display_name(),
                    detail,
                    editable: true,
                });
            }
        }        let screens = self.build_screen_choices();
        let ctx = self.settings_ctx();
        self.settings
            .render(&self.renderer, &self.config, &dir, &rows, &suggestions, &screens, &ctx);
    }

    /// Index de l'écran de référence pour l'onglet Icône : en mode « mêmes icônes
    /// partout », l'écran principal actif (ou le premier écran actif) ; en mode
    /// « icônes différentes selon l'écran », l'écran choisi par les chips de l'onglet
    /// Icône (`icon_screen`), indépendamment de l'onglet Position.
    fn icon_scope_monitor_idx(&self) -> usize {
        if self.monitors.is_empty() {
            return 0;
        }
        if self.config.shared_icons {
            let enabled = |m: &platform::MonitorInfo| {
                self.config.screen_or_default(&m.device).enabled
            };
            self.monitors
                .iter()
                .position(|m| m.is_primary && enabled(m))
                .or_else(|| self.monitors.iter().position(enabled))
                .unwrap_or(0)
        } else {
            self.settings.icon_screen.min(self.monitors.len() - 1)
        }
    }

    /// Périphérique de l'écran de référence de l'onglet Icône.
    fn icon_scope_device(&self) -> String {
        let idx = self.icon_scope_monitor_idx();
        self.monitors
            .get(idx)
            .map(|m| m.device.clone())
            .unwrap_or_default()
    }

    /// Sélectionne l'écran réglé dans l'onglet Icône (chips du mode indépendant).
    fn select_icon_screen(&mut self, i: usize) {
        if i < self.monitors.len() && self.settings.icon_screen != i {
            self.settings.icon_screen = i;
            self.settings.hover = Hit::None;
            self.render_settings();
        }
    }

    /// Mode « icônes différentes selon l'écran » : chaque écran reçoit une copie des
    /// réglages d'icônes communs actuels, puis chaque écran peut être réglé séparément.
    fn enable_independent_icons(&mut self) {
        if self.config.shared_icons {
            let devices: Vec<String> = self.monitors.iter().map(|m| m.device.clone()).collect();
            self.config.enable_independent_icons(&devices);
            self.after_icons_mode_change();
        }
    }

    /// Mode « mêmes icônes partout » : les réglages de l'écran choisi dans l'onglet Icône
    /// deviennent les réglages communs.
    fn enable_shared_icons(&mut self) {
        if !self.config.shared_icons {
            let dev = self.icon_scope_device();
            self.config.enable_shared_icons(&dev);
            self.after_icons_mode_change();
        }
    }

    fn after_icons_mode_change(&mut self) {
        self.settings.hover = Hit::None;
        self.persist();
        self.update_hotkey_hook();
        if self.settings.visible {
            self.render_settings();
        }
        self.apply_layout();
        self.request_frame_all();
    }

    /// Contexte des curseurs de l'onglet Icône : largeur logique de l'écran de référence,
    /// nombre d'éléments de son dock et réglages d'icônes effectifs de cette portée.
    fn settings_ctx(&self) -> settings::SettingsCtx {
        let idx = self.icon_scope_monitor_idx();
        let (work_across, device) = if let Some(m) = self.monitors.get(idx) {
            let st = self.config.screen_or_default(&m.device);
            let px = if st.position.is_vertical() {
                m.work.bottom - m.work.top
            } else {
                m.work.right - m.work.left
            };
            let dpi = (m.dpi as f32 / 96.0).max(0.5);
            (px as f32 / dpi, m.device.clone())
        } else {
            (1920.0, String::new())
        };
        let n_items = self.config.items_ref(&device).len();
        let icons = self.config.icons_scoped(&device);
        settings::SettingsCtx {
            work_across,
            n_items,
            icons,
        }
    }

    /// Construit la liste des écrans détectés (Écran 1, 2, 3…) avec leur case à cocher
    /// et le réglage de l'écran en cours d'édition.
    fn build_screen_choices(&self) -> settings::ScreenChoices {
        let lang = self.config.language;
        let n = self.monitors.len();
        let edit = if n == 0 {
            0
        } else {
            self.settings.edit_screen.min(n - 1)
        };
        let mut rows = Vec::with_capacity(n);
        for (i, m) in self.monitors.iter().enumerate() {
            let st = self.config.screen_or_default(&m.device);
            let short = format!("{} {}", pick(lang, "Écran", "Display"), i + 1);
            let label = if m.is_primary {
                format!("{} ({})", short, pick(lang, "principal", "primary"))
            } else {
                short.clone()
            };
            let w = m.rect.right - m.rect.left;
            let h = m.rect.bottom - m.rect.top;
            rows.push(settings::ScreenRow {
                label,
                short,
                detail: format!("{} × {} px", w, h),
                enabled: st.enabled,
            });
        }
        let edit_setting = self
            .monitors
            .get(edit)
            .map(|m| self.config.screen_or_default(&m.device))
            .unwrap_or_default();
        let edit_label = rows
            .get(edit)
            .map(|r| r.label.clone())
            .unwrap_or_else(|| "—".to_string());
        let icon = if n == 0 {
            0
        } else {
            self.settings.icon_screen.min(n - 1)
        };
        settings::ScreenChoices {
            rows,
            edit,
            icon,
            edit_setting,
            edit_label,
        }
    }

    /// Sélectionne l'écran en cours de réglage (position, coins).
    fn select_edit_screen(&mut self, i: usize) {
        if i < self.monitors.len() && self.settings.edit_screen != i {
            self.settings.edit_screen = i;
            self.settings.app_scroll = 0;
            self.settings.hover = Hit::None;
            self.render_settings();
        }
    }

    /// Mode « une liste indépendante par écran » : chaque écran démarre avec une copie
    /// de la liste commune, puis les docks deviennent indépendants.
    fn enable_independent_apps(&mut self) {
        if self.config.shared_apps {
            let devices: Vec<String> = self.monitors.iter().map(|m| m.device.clone()).collect();
            self.config.enable_independent_apps(&devices);
            self.after_apps_mode_change();
        }
    }

    /// Mode « mêmes applications sur tous les écrans » : la liste de l'écran en cours de
    /// réglage devient la liste commune (le reste du catalogue passe en masqué).
    fn enable_shared_apps(&mut self) {
        if !self.config.shared_apps {
            let dev = self.edit_screen_device();
            self.config.enable_shared_apps(&dev);
            self.after_apps_mode_change();
        }
    }

    fn after_apps_mode_change(&mut self) {
        self.settings.app_scroll = 0;
        self.settings.hover = Hit::None;
        self.rebuild_all_docks();
        self.refresh_running_states();
        self.persist();
        self.apply_layout();
        if self.settings.visible {
            self.render_settings();
        }
        self.request_frame_all();
    }

    /// Coche / décoche un écran (afficher le dock sur cet écran).
    fn toggle_screen_enabled(&mut self, i: usize) {
        let Some(dev) = self.monitors.get(i).map(|m| m.device.clone()) else {
            return;
        };
        let cur = self.config.screen_or_default(&dev);
        let new_val = !cur.enabled;
        if !new_val {
            let enabled_count = self
                .monitors
                .iter()
                .filter(|m| self.config.screen_or_default(&m.device).enabled)
                .count();
            if enabled_count <= 1 {
                // Au moins un écran doit rester coché pour afficher le dock.
                self.render_settings();
                return;
            }
        }
        self.config.ensure_screen(&dev).enabled = new_val;
        self.persist();
        self.sync_docks();
        self.apply_layout();
        self.render_settings();
        self.request_frame_all();
    }

    /// Applique un changement de config fait depuis les paramètres (live), sans sauvegarder.
    fn apply_live(&mut self) {
        self.update_hotkey_hook();
        if self.dock.visible {
            self.apply_layout();
        }
        if self.settings.visible {
            self.render_settings();
        }
        self.request_frame_all();
    }

    // -----------------------------------------------------------------------
    // Raccourci clavier global et masquage complet du dock
    // -----------------------------------------------------------------------

    /// Retire le crochet clavier global (fermeture de l'application).
    fn uninstall_hotkey_hook(&self) {
        let hook = HOTKEY_HOOK.swap(0, Ordering::Relaxed);
        if hook != 0 {
            unsafe {
                let _ = UnhookWindowsHookEx(HHOOK(hook as *mut c_void));
            }
        }
        HOTKEY_ACTIVE.store(false, Ordering::Relaxed);
        HOTKEY_CAPTURE.store(false, Ordering::Relaxed);
    }

    /// (Ré)installe ou retire le crochet clavier selon que le masquage complet est actif
    /// et que le raccourci est valide.
    fn update_hotkey_hook(&mut self) {
        let active = self.config.auto_hide && self.config.auto_hide_full;
        let parsed = crate::config::Hotkey::parse(&self.config.show_hotkey);
        if let Ok(mut c) = HOTKEY_COMBO.lock() {
            *c = if active { parsed } else { None };
        }
        if !active {
            HOTKEY_CAPTURE.store(false, Ordering::Relaxed);
            self.settings.hotkey_capture = false;
        }
        let hook_now = HOTKEY_HOOK.load(Ordering::Relaxed);
        if active {
            HOTKEY_ACTIVE.store(true, Ordering::Relaxed);
            if hook_now == 0 {
                unsafe {
                    let hinst = HINSTANCE(
                        GetModuleHandleW(None)
                            .map(|m| m.0)
                            .unwrap_or(ptr::null_mut()),
                    );
                    match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hotkey_hook_proc), hinst, 0) {
                        Ok(h) => {
                            HOTKEY_HOOK.store(h.0 as isize, Ordering::Relaxed);
                        }
                        Err(e) => {
                            util::log(&format!("crochet clavier global indisponible : {e}"));
                            HOTKEY_ACTIVE.store(false, Ordering::Relaxed);
                        }
                    }
                }
            }
        } else {
            if hook_now != 0 {
                HOTKEY_HOOK.store(0, Ordering::Relaxed);
                unsafe {
                    let _ = UnhookWindowsHookEx(HHOOK(hook_now as *mut c_void));
                }
            }
            HOTKEY_ACTIVE.store(false, Ordering::Relaxed);
        }
        if !HOTKEY_CAPTURE.load(Ordering::Relaxed) {
            if let Ok(mut st) = HOTKEY_STATE.lock() {
                st.mods_held = 0;
                st.mods_seen = 0;
                st.latch = false;
            }
        }
    }

    /// Démarre l'enregistrement d'une combinaison dans les paramètres : le crochet clavier
    /// avale les touches jusqu'à ce qu'une combinaison valide (ou Échap) soit détectée.
    fn begin_hotkey_capture(&mut self) {
        if !(self.config.auto_hide && self.config.auto_hide_full) {
            return;
        }
        self.update_hotkey_hook();
        if HOTKEY_HOOK.load(Ordering::Relaxed) == 0 {
            return;
        }
        if let Ok(mut st) = HOTKEY_STATE.lock() {
            st.mods_held = 0;
            st.mods_seen = 0;
            st.latch = false;
            st.captured_done = false;
        }
        if let Ok(mut slot) = HOTKEY_CAPTURED.lock() {
            *slot = None;
        }
        HOTKEY_CAPTURE.store(true, Ordering::Relaxed);
        self.settings.hotkey_capture = true;
        self.settings.hover = Hit::HotkeyField;
        if self.settings.visible {
            self.render_settings();
        }
    }

    /// Annule l'enregistrement du raccourci (Échap, clic ailleurs, fermeture…).
    fn cancel_hotkey_capture(&mut self) {
        HOTKEY_CAPTURE.store(false, Ordering::Relaxed);
        if let Ok(mut st) = HOTKEY_STATE.lock() {
            st.mods_held = 0;
            st.mods_seen = 0;
            st.captured_done = false;
        }
        if let Ok(mut slot) = HOTKEY_CAPTURED.lock() {
            *slot = None;
        }
        if self.settings.hotkey_capture {
            self.settings.hotkey_capture = false;
            if self.settings.visible {
                self.render_settings();
            }
        }
    }

    /// Applique la combinaison capturée par le crochet clavier (ou annule).
    fn finish_hotkey_capture(&mut self) {
        let cap = HOTKEY_CAPTURED.lock().ok().and_then(|mut g| g.take());
        HOTKEY_CAPTURE.store(false, Ordering::Relaxed);
        if let Ok(mut st) = HOTKEY_STATE.lock() {
            st.mods_held = 0;
            st.mods_seen = 0;
            st.captured_done = false;
        }
        self.settings.hotkey_capture = false;
        if let Some(CapturedHotkey::Combo(hk)) = cap {
            self.config.show_hotkey = hk.canonical();
            self.config.sanitize();
            self.persist();
        }
        self.update_hotkey_hook();
        if self.settings.visible {
            self.render_settings();
        }
    }

    /// Affiche / masque les docks complètement cachés (raccourci clavier global).
    fn toggle_full_hide_docks(&mut self) {
        if !(self.config.auto_hide && self.config.auto_hide_full) {
            return;
        }
        let now = Instant::now();
        let showing = self.with_dock(0, |app| app.dock.reveal > 0.5);
        let n = self.dock_count();
        for i in 0..n {
            self.with_dock(i, |app| {
                app.dock.inside = false;
                if showing {
                    // Repli immédiat : le dock glisse hors de l'écran.
                    app.dock.hotkey_revealed = false;
                    app.dock.hide_at = Some(now);
                } else {
                    // Réapparition : le dock reste affiché tant que le curseur ne l'a pas
                    // survolé (puis le délai d'auto-masquage reprend quand il en sort).
                    app.dock.hide_at = None;
                    app.dock.hotkey_revealed = true;
                }
                app.request_frame();
            });
        }
    }

    fn on_display_changed(&mut self) {
        self.monitors = platform::enumerate_monitors();
        self.normalize_screens();
        let sys_primary = self.system_primary_monitor();
        self.dpi_scale = sys_primary.dpi as f32 / 96.0;
        self.work = sys_primary.work;
        self.refresh_dock_monitors();
        self.sync_docks();
        self.apply_layout();
        if self.settings_hwnd.is_some() {
            self.position_settings();
        }
        if self.settings.visible {
            self.render_settings();
        }
        self.request_frame_all();
    }

    // -----------------------------------------------------------------------
    // Tray
    // -----------------------------------------------------------------------

    fn add_tray(&mut self) {
        unsafe {
            let mut nid = NOTIFYICONDATAW::default();
            nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.dock_hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = self.tray_icon;
            let tip = "RustDock - clic : afficher/masquer";
            for (dst, ch) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
                *dst = ch;
            }
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
    }

    fn remove_tray(&mut self) {
        unsafe {
            let mut nid = NOTIFYICONDATAW::default();
            nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.dock_hwnd;
            nid.uID = 1;
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    fn toggle_show(&mut self) {
        self.close_group_popup();
        let n = self.dock_count();
        let now = Instant::now();
        if self.dock.visible {
            if self.settings.visible {
                self.close_settings();
            }
            for i in 0..n {
                self.with_dock(i, |app| {
                    unsafe {
                        let _ = ShowWindow(app.dock_hwnd, SW_HIDE);
                    }
                    app.dock.visible = false;
                });
            }
        } else {
            for i in 0..n {
                self.with_dock(i, |app| {
                    app.dock.visible = true;
                    app.dock.inside = false;
                    if app.config.auto_hide {
                        app.dock.hide_at = Some(
                            now + Duration::from_millis(app.config.auto_hide_delay_ms as u64 + 1200),
                        );
                    }
                    unsafe {
                        let _ = ShowWindow(app.dock_hwnd, SW_SHOWNOACTIVATE);
                        let after = app.dock_insert_after();
                        let _ = SetWindowPos(
                            app.dock_hwnd,
                            after,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                    app.dock.render(&app.renderer, &app.config);
                    app.request_frame();
                });
            }
        }
    }

    // -----------------------------------------------------------------------
    // Paramètres
    // -----------------------------------------------------------------------

    fn settings_title(lang: Language) -> &'static str {
        pick(lang, "RustDock — Paramètres", "RustDock — Settings")
    }

    fn set_settings_title(&self) {
        if let Some(hwnd) = self.settings_hwnd {
            let title = wide(Self::settings_title(self.config.language));
            unsafe {
                let _ = SetWindowTextW(hwnd, PCWSTR(title.as_ptr()));
            }
        }
    }

    fn open_settings(&mut self) {
        if self.settings_hwnd.is_none() || !self.dock.visible {
            return;
        }
        self.close_group_popup();
        self.position_settings();
        self.set_settings_title();
        self.settings.visible = true;
        self.render_settings();
        if let Some(hwnd) = self.settings_hwnd {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            }
            // Amène la fenêtre au premier plan de façon fiable (notre dock est sans activation).
            platform::focus_window(hwnd);
        }
        // Les paramètres restent toujours au-dessus du dock (même en niveau « Au premier plan »).
        self.raise_settings_above_dock();
        // Tant que les paramètres sont ouverts, tous les docks restent affichés (auto-hide suspendu).
        self.request_frame_all();
    }

    fn close_settings(&mut self) {
        if !self.settings.visible {
            return;
        }
        // Annule un éventuel enregistrement de raccourci ou glisser-déposer en cours.
        HOTKEY_CAPTURE.store(false, Ordering::Relaxed);
        if let Ok(mut st) = HOTKEY_STATE.lock() {
            st.mods_held = 0;
            st.mods_seen = 0;
            st.captured_done = false;
        }
        self.settings.hotkey_capture = false;
        self.app_drag = None;
        if let Some(hwnd) = self.settings_hwnd {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        self.settings.visible = false;
        self.settings.active_slider = None;
        self.settings.close_overlays();
        self.settings.app_scroll = 0;
        self.pending_import = None;
        self.suggestions.clear();
        self.persist();
        self.request_frame_all();
    }

    fn reset_settings(&mut self) {
        // Réinitialise RustDock dans sa configuration par défaut embarquée
        // (`assets/conf-default.rudo`) : réglages ET applications.
        self.config = config::default_config();
        self.settings.edit_screen = 0;
        self.settings.icon_screen = 0;
        self.settings.app_scroll = 0;
        self.settings.hotkey_capture = false;
        HOTKEY_CAPTURE.store(false, Ordering::Relaxed);
        self.app_drag = None;
        self.normalize_screens();
        self.sync_docks();
        platform::set_autostart(self.config.start_on_login);
        self.update_hotkey_hook();
        self.persist();
        self.settings.active_slider = None;
        self.settings.close_overlays();
        self.settings.app_scroll = 0;
        self.pending_import = None;
        self.settings.clear_status();
        self.set_settings_title();
        self.apply_layout();
        if self.settings.visible {
            self.render_settings();
        }
        self.request_frame_all();
    }

    // -----------------------------------------------------------------------
    // Mises à jour (GitHub : France-OPG/RustDock)
    // -----------------------------------------------------------------------

    /// Lance une vérification en arrière-plan (manuelle ou toutes les 30 minutes).
    fn start_update_check(&mut self, manual: bool) {
        if self.settings.update.is_busy() {
            return;
        }
        self.settings.update = UpdateStatus::Checking;
        if manual {
            self.render_update_about();
        }
        let hwnd = self.dock_hwnd.0 as isize;
        update::spawn_check(self.update_tx.clone(), hwnd, WM_APP_UPDATE);
    }

    fn render_update_about(&mut self) {
        if self.settings.visible && self.settings.tab == settings::Tab::About {
            self.render_settings();
        }
    }

    /// Traite les messages des fils de mise à jour (vérification terminée, téléchargement).
    fn handle_update_messages(&mut self) {
        loop {
            match self.update_rx.try_recv() {
                Ok(update::UpdateMsg::Checked(result)) => {
                    let at = Self::clock_hhmm();
                    match result {
                        Ok(update::CheckOutcome::Update(release)) => {
                            let notify = self.last_update_notified.as_deref()
                                != Some(release.version.as_str());
                            util::log(&format!("mise à jour {} disponible", release.version));
                            if notify {
                                self.last_update_notified = Some(release.version.clone());
                                self.show_update_notification(&release);
                            }
                            self.settings.update =
                                UpdateStatus::Available { release, checked_at: at };
                        }
                        Ok(update::CheckOutcome::UpToDate(rel)) => {
                            util::log(&format!(
                                "RustDock à jour (dernière version : {})",
                                rel.version
                            ));
                            self.settings.update = UpdateStatus::UpToDate {
                                version: rel.version,
                                checked_at: at,
                            };
                        }
                        Err(update::CheckError::NoRelease) => {
                            util::log("aucune release publiée sur GitHub pour l'instant");
                            self.settings.update = UpdateStatus::NoRelease { checked_at: at };
                        }
                        Err(e) => {
                            util::log(&format!(
                                "vérification des mises à jour impossible : {e:?}"
                            ));
                            self.settings.update =
                                UpdateStatus::Failed { error: e, checked_at: at };
                        }
                    }
                    self.render_update_about();
                }
                Ok(update::UpdateMsg::Downloaded { release, result }) => {
                    let at = Self::clock_hhmm();
                    match result {
                        Ok(path) => {
                            util::log(&format!(
                                "mise à jour {} téléchargée : {}",
                                release.version,
                                path.display()
                            ));
                            self.settings.update = UpdateStatus::Installing {
                                release: release.clone(),
                            };
                            self.render_update_about();
                            match update::install_update(&path) {
                                Ok(_) => {
                                    util::log(&format!(
                                        "mise à jour {} installée, redémarrage",
                                        release.version
                                    ));
                                    self.persist();
                                    std::process::exit(0);
                                }
                                Err(e) => {
                                    util::log(&format!(
                                        "installation de la mise à jour impossible : {e:?}"
                                    ));
                                    self.settings.update = UpdateStatus::Failed {
                                        error: e,
                                        checked_at: at,
                                    };
                                    // Repli : la page GitHub permet de télécharger à la main.
                                    platform::open_url(&release.html_url);
                                }
                            }
                        }
                        Err(e) => {
                            util::log(&format!(
                                "téléchargement de la mise à jour impossible : {e:?}"
                            ));
                            self.settings.update = UpdateStatus::Failed {
                                error: e,
                                checked_at: at,
                            };
                        }
                    }
                    self.render_update_about();
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    fn clock_hhmm() -> String {
        let lt = platform::local_time();
        format!("{:02}:{:02}", lt.hour, lt.minute)
    }

    /// Télécharge puis installe la mise à jour disponible (ou ouvre la page GitHub si la
    /// release ne contient pas d'exécutable).
    fn install_available_update(&mut self) {
        let Some(release) = self.settings.update.available().cloned() else {
            return;
        };
        if release.asset_url.is_none() {
            platform::open_url(&release.html_url);
            return;
        }
        self.settings.update = UpdateStatus::Downloading {
            release: release.clone(),
        };
        self.render_update_about();
        let dir = self.data_dir.join("updates");
        let hwnd = self.dock_hwnd.0 as isize;
        update::spawn_download(self.update_tx.clone(), hwnd, WM_APP_UPDATE, release, dir);
    }

    /// Notification système (bulle de la zone de notification) quand une release est publiée.
    fn show_update_notification(&self, release: &update::ReleaseInfo) {
        let lang = self.config.language;
        let title = pick(
            lang,
            "Mise à jour RustDock disponible",
            "RustDock update available",
        );
        let text = match lang {
            Language::Fr => format!(
                "RustDock {} est disponible (version installée : {}). Cliquez pour l'installer depuis GitHub.",
                release.version,
                update::CURRENT_VERSION
            ),
            Language::En => format!(
                "RustDock {} is available (installed version: {}). Click to install it from GitHub.",
                release.version,
                update::CURRENT_VERSION
            ),
        };
        unsafe {
            let mut nid = NOTIFYICONDATAW::default();
            nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.dock_hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_INFO;
            nid.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
            for (dst, ch) in nid.szInfoTitle.iter_mut().zip(title.encode_utf16().take(63)) {
                *dst = ch;
            }
            for (dst, ch) in nid.szInfo.iter_mut().zip(text.encode_utf16().take(255)) {
                *dst = ch;
            }
            let ok = Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool();
            util::log(&format!(
                "notification de mise à jour {} : {}",
                release.version, ok
            ));
        }
    }

    /// Ouvre les paramètres directement sur l'onglet À propos (clic sur la notification).
    fn open_settings_about(&mut self) {
        if !self.dock.visible {
            self.toggle_show();
        }
        self.settings.tab = settings::Tab::About;
        self.settings.close_overlays();
        self.open_settings();
    }

    // -----------------------------------------------------------------------
    // Ajout / retrait / déplacement d'éléments
    // -----------------------------------------------------------------------

    fn add_item_from_path(
        &mut self,
        device: &str,
        path: &str,
        insert_at: Option<usize>,
        bounce: bool,
    ) {
        let path = path.trim().trim_matches('"').to_string();
        if path.is_empty() {
            return;
        }
        self.add_dock_item(device, DockItem::new(path, None), insert_at, bounce);
    }

    /// Ajoute un élément complet (nom/icône éventuels conservés, ex. application du Store)
    /// au dock de la portée `device`.
    fn add_dock_item(
        &mut self,
        device: &str,
        item: DockItem,
        insert_at: Option<usize>,
        bounce: bool,
    ) {
        let idx = self.config.add_item_scoped(device, item, insert_at);
        let len_after = self.config.items_ref(device).len();
        let shared = self.config.shared_apps;
        self.rebuild_all_docks();
        self.refresh_running_states();
        self.persist();
        self.apply_layout();
        if bounce {
            let n = self.dock_count();
            let target = idx.min(len_after.saturating_sub(1));
            for i in 0..n {
                self.with_dock(i, |app| {
                    if (shared || app.dock.monitor.device.eq_ignore_ascii_case(device))
                        && target < app.dock.bounces.len()
                    {
                        app.dock.bounces[target] = BOUNCE_TOTAL;
                    }
                });
            }
        }
        self.request_frame_all();
    }

    fn remove_item(&mut self, idx: usize) {
        let dev = self.cur_device();
        if !self.config.remove_item_scoped(&dev, idx) {
            return;
        }
        self.rebuild_all_docks();
        self.refresh_running_states();
        self.persist();
        self.apply_layout();
        self.render_settings();
        self.request_frame_all();
    }

    fn move_item_live(&mut self, a: usize, b: usize) {
        let dev = self.cur_device();
        if !self.config.swap_items_scoped(&dev, a, b) {
            return;
        }
        if self.config.shared_apps {
            // Liste commune : toutes les fenêtres de dock affichent le même ordre.
            self.dock.swap_entries(a, b);
            for e in self.extra_docks.iter_mut() {
                e.dock.swap_entries(a, b);
            }
            for e in self.parked_docks.iter_mut() {
                e.dock.swap_entries(a, b);
            }
        } else {
            // Dock indépendant : seul ce dock change d'ordre.
            self.dock.swap_entries(a, b);
        }
    }

    fn move_item(&mut self, a: usize, b: usize) {
        let dev = self.cur_device();
        let len = self.config.items_ref(&dev).len();
        if a >= len || b >= len || a == b {
            return;
        }
        if self.dock.drag.is_some() {
            return;
        }
        self.move_item_live(a, b);
        self.persist();
        self.apply_layout();
    }

    fn add_app_dialog(&mut self) {
        let owner = if self.settings.visible {
            self.settings.hwnd
        } else {
            self.dock_hwnd
        };
        unsafe {
            let _ = SetForegroundWindow(owner);
        }
        let device = if self.settings.visible {
            self.edit_apps_device()
        } else {
            self.cur_device()
        };
        self.modal_depth += 1;
        let picked = platform::pick_app(owner, self.config.language);
        self.modal_depth -= 1;
        if let Some(p) = picked {
            // Fichier choisi pour compléter un groupe personnalisé ?
            if self.settings.edit_modal.as_ref().map(|em| em.is_group()).unwrap_or(false) {
                let item = DockItem::new(p, None);
                let name = item.display_name();
                let resolved = platform::resolve_item(&item);
                let icon = self.load_item_icon(&item, &name, &resolved);
                if let Some(em) = self.settings.edit_modal.as_mut() {
                    em.children.push(item);
                    em.child_icons.push(icon);
                    em.child_scroll = em
                        .children
                        .len()
                        .saturating_sub(settings::EDIT_MODAL_VISIBLE_CHILDREN);
                }
            } else {
                self.add_item_from_path(&device, &p, None, true);
            }
        }
        if self.settings.visible {
            if let Some(hwnd) = self.settings_hwnd {
                unsafe {
                    let _ = SetForegroundWindow(hwnd);
                }
            }
            self.render_settings();
        }
    }

    /// Ajoute un séparateur visuel à la fin du dock réglé (puis on fait défiler la liste
    /// Applications jusqu'à lui pour qu'il soit visible).
    fn add_separator(&mut self) {
        let dev = self.edit_apps_device();
        self.add_dock_item(&dev, DockItem::separator(), None, false);
        let total = self.config.items_ref(&dev).len();
        self.settings.app_scroll = total.saturating_sub(settings::APP_VISIBLE);
        self.settings.hover = Hit::None;
        if self.settings.visible {
            self.render_settings();
        }
    }

    /// Ajoute un élément unique (horloge, menu Démarrer) s'il n'est pas déjà présent, puis
    /// fait défiler la liste Applications jusqu'à lui.
    fn add_special_item(&mut self, item: DockItem, same_kind: fn(&DockItem) -> bool) {
        let dev = self.edit_apps_device();
        let existing = self.config.items_ref(&dev).iter().position(same_kind);
        let idx = match existing {
            Some(i) => i,
            None => {
                self.add_dock_item(&dev, item, None, true);
                self.config.items_ref(&dev).len().saturating_sub(1)
            }
        };
        let total = self.config.items_ref(&dev).len();
        let max_scroll = total.saturating_sub(settings::APP_VISIBLE);
        let mut sc = self.settings.app_scroll.min(max_scroll);
        if idx < sc {
            sc = idx;
        }
        if idx >= sc + settings::APP_VISIBLE {
            sc = idx + 1 - settings::APP_VISIBLE;
        }
        self.settings.app_scroll = sc.min(max_scroll);
        self.settings.hover = Hit::None;
        if self.settings.visible {
            self.render_settings();
        }
    }

    fn add_clock(&mut self) {
        self.add_special_item(DockItem::clock(), |it| it.clock);
    }

    fn add_start_menu(&mut self) {
        self.add_special_item(DockItem::start_menu(), |it| it.start_menu);
    }

    /// Ajoute un dossier du système (Documents, Téléchargements, dossier quelconque…)
    /// au dock réglé, via le sélecteur de dossier Windows.
    fn add_folder_dialog(&mut self) {
        let owner = self.settings_owner();
        unsafe {
            let _ = SetForegroundWindow(owner);
        }
        let device = if self.settings.visible {
            self.edit_apps_device()
        } else {
            self.cur_device()
        };
        self.modal_depth += 1;
        let picked = platform::pick_folder(owner, self.config.language);
        self.modal_depth -= 1;
        if let Some(p) = picked {
            if self.settings.edit_modal.as_ref().map(|em| em.is_group()).unwrap_or(false) {
                let item = DockItem::new(p, None);
                let name = item.display_name();
                let resolved = platform::resolve_item(&item);
                let icon = self.load_item_icon(&item, &name, &resolved);
                if let Some(em) = self.settings.edit_modal.as_mut() {
                    em.children.push(item);
                    em.child_icons.push(icon);
                    em.child_scroll = em
                        .children
                        .len()
                        .saturating_sub(settings::EDIT_MODAL_VISIBLE_CHILDREN);
                }
            } else {
                let name = std::path::Path::new(&p)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .filter(|s| !s.is_empty());
                self.add_dock_item(&device, DockItem::new(p, name), None, true);
                let total = self.config.items_ref(&device).len();
                self.settings.app_scroll = self
                    .settings
                    .app_scroll
                    .min(total.saturating_sub(settings::APP_VISIBLE));
            }
        }
        if self.settings.visible {
            if let Some(hwnd) = self.settings_hwnd {
                unsafe {
                    let _ = SetForegroundWindow(hwnd);
                }
            }
            self.render_settings();
        }
    }

    fn settings_owner(&self) -> HWND {
        if self.settings.visible {
            self.settings.hwnd
        } else {
            self.dock_hwnd
        }
    }

    /// Hit-test de la fenêtre de paramètres selon l'état (boîtes de dialogue, menu, page).
    fn settings_hit(&self, lx: f32, ly: f32) -> Hit {
        if self.settings.color_modal.is_some() {
            return settings::hit_test_color_modal(lx, ly);
        }
        if let Some(m) = &self.settings.add_modal {
            let n = self.suggestion_view.len();
            if settings::hit_add_scrollbar(m, n, lx, ly) {
                return Hit::AddScrollbar;
            }
            return settings::hit_test_add_modal(m, n, lx, ly);
        }
        if let Some(m) = &self.settings.modal {
            return settings::hit_test_modal(m, lx, ly);
        }
        if let Some(m) = &self.settings.edit_modal {
            return settings::hit_test_edit_modal(m, lx, ly);
        }
        if self.settings.lang_open {
            return settings::hit_test_lang_dropdown(lx, ly);
        }
        if self.settings.tab == settings::Tab::Applications && self.app_scrollbar_hit(lx, ly) {
            return Hit::AppScrollbar;
        }
        settings::hit_test_screens(
            self.settings.tab,
            &self.config,
            self.settings.app_scroll,
            self.monitors.len(),
            !self.config.shared_apps,
            lx,
            ly,
        )
    }

    /// Nombre d'éléments de la liste de l'onglet Applications pour la portée éditée.
    fn app_list_scope_total(&self) -> usize {
        let dev = self.edit_apps_device();
        self.config.items_ref(&dev).len()
    }

    /// Le point est-il sur la barre de défilement de la liste Applications ?
    fn app_scrollbar_hit(&self, lx: f32, ly: f32) -> bool {
        let independent = !self.config.shared_apps;
        let total = self.app_list_scope_total();
        let Some(g) = settings::app_list_scrollbar(independent, total, self.settings.app_scroll)
        else {
            return false;
        };
        let (tx, ty, tw, th) = g.track;
        lx >= tx - 7.0 && lx <= tx + tw + 7.0 && ly >= ty - 2.0 && ly <= ty + th + 2.0
    }

    /// Démarre le glissement d'une barre de défilement (0 = boîte Ajouter, 1 = liste Applications).
    fn begin_scroll_drag(&mut self, kind: u8, ly: f32) {
        let hwnd = self.settings.hwnd;
        let thumb = if kind == 0 {
            let Some(am) = self.settings.add_modal.as_ref() else {
                return;
            };
            let n = self.suggestion_view.len();
            let Some(g) = settings::add_modal_scrollbar(am, n) else {
                return;
            };
            (g.thumb.1, g.thumb.3)
        } else {
            let independent = !self.config.shared_apps;
            let total = self.app_list_scope_total();
            let Some(g) = settings::app_list_scrollbar(independent, total, self.settings.app_scroll)
            else {
                return;
            };
            (g.thumb.1, g.thumb.3)
        };
        let (thumb_y, thumb_h) = thumb;
        let grab = if ly >= thumb_y && ly <= thumb_y + thumb_h {
            ly - thumb_y
        } else {
            thumb_h * 0.5
        };
        self.scroll_drag = Some(ScrollDrag { kind, grab });
        unsafe {
            let _ = SetCapture(hwnd);
        }
        self.apply_scroll_drag(ly);
    }

    /// Met à jour le défilement selon la position verticale du curseur pendant le glissement.
    fn apply_scroll_drag(&mut self, ly: f32) {
        let Some(drag) = self.scroll_drag else {
            return;
        };
        if drag.kind == 0 {
            let Some(am) = self.settings.add_modal.as_ref() else {
                return;
            };
            let n = self.suggestion_view.len();
            let Some(g) = settings::add_modal_scrollbar(am, n) else {
                return;
            };
            let center = ly - drag.grab + g.thumb.3 * 0.5;
            let new_scroll = settings::scroll_from_thumb_center(
                g.track.1,
                g.track.3,
                g.thumb.3,
                n,
                settings::ADD_MODAL_VISIBLE,
                center,
            );
            if new_scroll != am.scroll {
                if let Some(am) = self.settings.add_modal.as_mut() {
                    am.scroll = new_scroll;
                }
                self.settings.hover = Hit::None;
                self.render_settings();
            }
        } else {
            let independent = !self.config.shared_apps;
            let total = self.app_list_scope_total();
            let Some(g) = settings::app_list_scrollbar(independent, total, self.settings.app_scroll)
            else {
                return;
            };
            let center = ly - drag.grab + g.thumb.3 * 0.5;
            let new_scroll = settings::scroll_from_thumb_center(
                g.track.1,
                g.track.3,
                g.thumb.3,
                total,
                settings::APP_VISIBLE,
                center,
            );
            if new_scroll != self.settings.app_scroll {
                self.settings.app_scroll = new_scroll;
                self.settings.hover = Hit::None;
                self.render_settings();
            }
        }
    }

    // -----------------------------------------------------------------------
    // Sélecteur de couleur intégré (thémé, dans la fenêtre de paramètres)
    // -----------------------------------------------------------------------

    /// Ouvre le sélecteur de couleur pour la cible donnée (couleur personnalisée ou plaque).
    fn open_color_modal(&mut self, target: settings::ColorTarget) {
        let cur = match target {
            settings::ColorTarget::CustomBg => self.config.custom_bg.clone(),
            settings::ColorTarget::CustomBg2 => self.config.custom_bg2.clone(),
            settings::ColorTarget::Plate => self.config.plate_color.clone(),
        };
        let rgb = config::parse_hex_color(&cur).unwrap_or([31, 34, 41]);
        let (h, s, v) = settings::rgb_to_hsv(rgb);
        self.settings.color_modal = Some(settings::ColorPickerModal {
            target,
            initial: cur,
            h,
            s,
            v,
            drag: None,
        });
        self.settings.hover = Hit::None;
        self.render_settings();
    }

    fn color_target_set(&mut self, target: settings::ColorTarget, hex: String) {
        match target {
            settings::ColorTarget::CustomBg => self.config.custom_bg = hex,
            settings::ColorTarget::CustomBg2 => self.config.custom_bg2 = hex,
            settings::ColorTarget::Plate => self.config.plate_color = hex,
        }
    }

    /// Applique la couleur courante du sélecteur en direct (aperçu sur le dock).
    fn update_color_live(&mut self) {
        let Some(cm) = self.settings.color_modal.clone() else {
            return;
        };
        let hex = settings::color_modal_hex(&cm);
        self.color_target_set(cm.target, hex);
        self.apply_live();
    }

    /// Met à jour saturation/valeur ou teinte pendant un glissement dans le sélecteur.
    fn color_drag_to(&mut self, lx: f32, ly: f32) {
        let l = settings::color_layout();
        let Some(cm) = self.settings.color_modal.as_mut() else {
            return;
        };
        match cm.drag {
            Some(0) => {
                cm.s = ((lx - l.sv.0) / l.sv.2).clamp(0.0, 1.0);
                cm.v = (1.0 - (ly - l.sv.1) / l.sv.3).clamp(0.0, 1.0);
            }
            Some(1) => {
                let inner_h = (l.hue.3 - 3.0).max(1.0);
                let t = ((ly - l.hue.1 - 1.5) / inner_h).clamp(0.0, 1.0);
                cm.h = (t * 360.0).min(359.99);
            }
            _ => return,
        }
        self.update_color_live();
    }

    /// Valide le sélecteur : enregistre la couleur et ferme la boîte.
    fn confirm_color_modal(&mut self) {
        let Some(cm) = self.settings.color_modal.take() else {
            return;
        };
        let hex = settings::color_modal_hex(&cm);
        self.color_target_set(cm.target, hex);
        self.config.sanitize();
        self.persist();
        self.settings.hover = Hit::None;
        self.apply_live();
    }

    /// Annule le sélecteur : restaure la couleur d'origine et ferme la boîte.
    fn cancel_color_modal(&mut self) {
        let Some(cm) = self.settings.color_modal.take() else {
            return;
        };
        self.color_target_set(cm.target, cm.initial);
        self.settings.hover = Hit::None;
        self.apply_live();
    }

    // -----------------------------------------------------------------------
    // Applications : modifier les propriétés / supprimer / groupes personnalisés
    // -----------------------------------------------------------------------

    /// Ouvre la boîte « Modifier » pour l'élément d'index `idx` du dock édité.
    fn open_app_edit_modal(&mut self, idx: usize) {
        let dev = self.edit_apps_device();
        let Some(item) = self.config.item_scoped(&dev, idx).cloned() else {
            return;
        };
        if item.separator || item.clock || item.start_menu {
            return;
        }
        self.settings.lang_open = false;
        self.settings.add_modal = None;
        self.settings.modal = None;
        if let Some(children) = item.children.clone() {
            self.settings.edit_modal = Some(settings::EditAppModal {
                kind: settings::EditKind::GroupEdit,
                idx,
                name: item.display_name(),
                path: String::new(),
                icon: item.icon.clone().unwrap_or_default(),
                focus: 0,
                children,
                child_icons: Vec::new(),
                child_scroll: 0,
            });
        } else {
            self.settings.edit_modal = Some(settings::EditAppModal {
                kind: settings::EditKind::App,
                idx,
                name: item.display_name(),
                path: item.path.clone(),
                icon: item.icon.clone().unwrap_or_default(),
                focus: 0,
                children: Vec::new(),
                child_icons: Vec::new(),
                child_scroll: 0,
            });
        }
        self.refresh_edit_child_icons();
        self.settings.hover = Hit::None;
        self.render_settings();
    }

    /// Ouvre la boîte de création d'un groupe personnalisé.
    fn open_new_group_modal(&mut self) {
        self.settings.lang_open = false;
        self.settings.add_modal = None;
        self.settings.modal = None;
        self.settings.edit_modal = Some(settings::EditAppModal {
            kind: settings::EditKind::GroupNew,
            idx: 0,
            name: pick(self.config.language, "Nouveau groupe", "New group").to_string(),
            path: String::new(),
            icon: String::new(),
            focus: 0,
            children: Vec::new(),
            child_icons: Vec::new(),
            child_scroll: 0,
        });
        self.settings.hover = Hit::None;
        self.render_settings();
    }

    /// (Re)charge les icônes des applications du groupe affiché dans la boîte « Modifier ».
    fn refresh_edit_child_icons(&mut self) {
        let kids: Vec<DockItem> = match &self.settings.edit_modal {
            Some(em) if em.is_group() => em.children.clone(),
            _ => return,
        };
        let mut icons = Vec::with_capacity(kids.len());
        for it in &kids {
            let resolved = platform::resolve_item(it);
            let name = it.display_name();
            icons.push(self.load_item_icon(it, &name, &resolved));
        }
        if let Some(em) = self.settings.edit_modal.as_mut() {
            em.child_icons = icons;
            let n = em.children.len();
            em.child_scroll = em
                .child_scroll
                .min(n.saturating_sub(settings::EDIT_MODAL_VISIBLE_CHILDREN));
        }
    }

    /// Enregistre la boîte « Modifier » (application ou groupe) puis rafraîchit tout.
    fn save_edit_modal(&mut self) {
        let Some(em) = self.settings.edit_modal.take() else {
            return;
        };
        let dev = self.edit_apps_device();
        let lang = self.config.language;
        let name = em.name.trim().to_string();
        let icon = if em.icon.trim().is_empty() {
            None
        } else {
            Some(em.icon.trim().to_string())
        };
        match em.kind {
            settings::EditKind::GroupNew => {
                let fallback = pick(lang, "Groupe", "Group").to_string();
                let item = DockItem {
                    path: String::new(),
                    name: Some(if name.is_empty() { fallback } else { name }),
                    args: None,
                    icon,
                    children: Some(em.children.clone()),
                    separator: false,
                    clock: false,
                    start_menu: false,
                };
                self.config.push_item_scoped(&dev, item);
            }
            settings::EditKind::GroupEdit => {
                if let Some(it) = self.config.item_mut_scoped(&dev, em.idx) {
                    let fallback = pick(lang, "Groupe", "Group").to_string();
                    it.name = Some(if name.is_empty() { fallback } else { name });
                    it.icon = icon;
                    it.children = Some(em.children.clone());
                }
            }
            settings::EditKind::App => {
                let path = em.path.trim().to_string();
                if path.is_empty() {
                    // Chemin obligatoire : on garde la boîte ouverte.
                    self.settings.edit_modal = Some(em);
                    self.render_settings();
                    return;
                }
                if let Some(it) = self.config.item_mut_scoped(&dev, em.idx) {
                    it.name = if name.is_empty() { None } else { Some(name) };
                    it.path = path;
                    it.icon = icon;
                }
            }
        }
        self.rebuild_all_docks();
        self.refresh_running_states();
        self.persist();
        self.apply_layout();
        self.settings.hover = Hit::None;
        if self.settings.visible {
            self.render_settings();
        }
        self.request_frame_all();
    }

    /// Demande confirmation puis retire l'application du dock (bouton croix).
    fn confirm_and_remove_app(&mut self, idx: usize) {
        let dev = self.edit_apps_device();
        let Some(item) = self.config.item_scoped(&dev, idx).cloned() else {
            return;
        };
        let lang = self.config.language;
        let name = if item.separator {
            pick(lang, "Séparateur", "Separator").to_string()
        } else if item.clock {
            pick(lang, "Horloge", "Clock").to_string()
        } else if item.start_menu {
            pick(lang, "Menu Démarrer", "Start menu").to_string()
        } else {
            item.display_name()
        };
        let msg = match lang {
            Language::Fr => format!("Retirer « {name} » du dock ?"),
            Language::En => format!("Remove \"{name}\" from the dock?"),
        };
        self.modal_depth += 1;
        let yes = platform::confirm(self.settings.hwnd, "RustDock", &msg);
        self.modal_depth -= 1;
        if !yes {
            self.settings.hover = Hit::None;
            self.render_settings();
            return;
        }
        // Suppression par index (pas par chemin) pour ne pas retirer une autre entrée
        // qui pointerait vers le même fichier.
        if !self.config.remove_item_scoped(&dev, idx) {
            return;
        }
        let remain = self.config.items_ref(&dev).len();
        self.settings.app_scroll = self
            .settings
            .app_scroll
            .min(remain.saturating_sub(settings::APP_VISIBLE));
        self.rebuild_all_docks();
        self.refresh_running_states();
        self.persist();
        self.apply_layout();
        self.settings.hover = Hit::None;
        self.render_settings();
        self.request_frame_all();
    }

    /// Analyse le menu Démarrer pour proposer des applications à ajouter.
    fn build_suggestions(&self) -> Vec<Suggestion> {
        use std::collections::HashSet;
        use std::path::Path;

        fn scan(dir: &Path, out: &mut Vec<std::path::PathBuf>, depth: u32) {
            if depth > 6 {
                return;
            }
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    scan(&p, out, depth + 1);
                } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                    let ext = ext.to_lowercase();
                    if ext == "lnk" || ext == "url" {
                        out.push(p);
                    }
                }
            }
        }

        let mut files: Vec<std::path::PathBuf> = Vec::new();
        for var in ["APPDATA", "ProgramData"] {
            if let Some(base) = std::env::var_os(var) {
                let dir = std::path::PathBuf::from(base)
                    .join(r"Microsoft\Windows\Start Menu\Programs");
                if dir.is_dir() {
                    scan(&dir, &mut files, 0);
                }
            }
        }
        files.sort_by(|a, b| {
            let na = a.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let nb = b.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            na.cmp(&nb)
        });

        // Applications déjà connues (catalogue complet de la portée éditée : tous les docks).
        // On ne résout pas les raccourcis ici : l'analyse reste instantanée même avec
        // plusieurs centaines de raccourcis ; les cibles/icônes sont résolues à l'ajout
        // ou au chargement des seules lignes visibles.
        let scope = self.edit_apps_device();
        let catalog: Vec<DockItem> = match &self.settings.edit_modal {
            // Ajout dans un groupe : on n'exclut que les applications déjà dans le groupe.
            Some(em) if em.is_group() => em.children.clone(),
            // Dock indépendant : on n'exclut que les applications déjà sur CE dock (une
            // application supprimée peut être réajoutée, comme celle d'un autre écran).
            _ if !self.config.shared_apps => self.config.items_ref(&scope).to_vec(),
            _ => self.config.apps_catalog(&scope),
        };
        let mut existing_paths: HashSet<String> = HashSet::new();
        let mut existing_names: HashSet<String> = HashSet::new();
        for it in catalog.iter() {
            existing_paths.insert(it.path.to_lowercase());
            existing_names.insert(it.display_name().to_lowercase());
        }

        let mut seen_names: HashSet<String> = HashSet::new();
        let mut out: Vec<Suggestion> = Vec::new();
        // Pas de plafond bas : le menu Démarrer peut contenir plusieurs centaines de
        // raccourcis (l'ancien plafond de 40 coupait la liste alphabétique vers la lettre D).
        let max_suggestions = 2000usize;
        for f in files {
            if out.len() >= max_suggestions {
                break;
            }
            let path = f.to_string_lossy().to_string();
            if existing_paths.contains(&path.to_lowercase()) {
                continue;
            }
            let item = DockItem::new(path, None);
            let name = item.display_name();
            let key = name.to_lowercase();
            if key.is_empty() || seen_names.contains(&key) || existing_names.contains(&key) {
                continue;
            }
            seen_names.insert(key);
            out.push(Suggestion {
                item,
                name,
                icon: None,
            });
        }
        // Applications du Microsoft Store / UWP (Paint, Outil Capture d'écran, Paramètres,
        // Calculatrice, Photos, Microsoft Store…) listées dans le dossier virtuel AppsFolder.
        for app in platform::enumerate_store_apps() {
            if out.len() >= max_suggestions {
                break;
            }
            let shell_path = format!("shell:AppsFolder\\{}", app.aumid);
            if existing_paths.contains(&shell_path.to_lowercase()) {
                continue;
            }
            let key = app.name.to_lowercase();
            if key.is_empty() || seen_names.contains(&key) || existing_names.contains(&key) {
                continue;
            }
            seen_names.insert(key);
            out.push(Suggestion {
                item: DockItem::new(shell_path, Some(app.name.clone())),
                name: app.name,
                icon: None,
            });
        }
        // Dossiers utiles de Windows et Corbeille (ajout de dossiers au dock).
        let lang = self.config.language;
        let folders: [(Option<String>, &str, &str); 7] = [
            (platform::known_folder_path(&FOLDERID_Documents), "Documents", "Documents"),
            (
                platform::known_folder_path(&FOLDERID_Downloads),
                "Téléchargements",
                "Downloads",
            ),
            (platform::known_folder_path(&FOLDERID_Pictures), "Images", "Pictures"),
            (platform::known_folder_path(&FOLDERID_Music), "Musique", "Music"),
            (platform::known_folder_path(&FOLDERID_Videos), "Vidéos", "Videos"),
            (platform::known_folder_path(&FOLDERID_Desktop), "Bureau", "Desktop"),
            (
                Some("shell:RecycleBinFolder".to_string()),
                "Corbeille",
                "Recycle Bin",
            ),
        ];
        for (path, fr, en) in folders {
            if out.len() >= max_suggestions {
                break;
            }
            let Some(path) = path else { continue };
            if existing_paths.contains(&path.to_lowercase()) {
                continue;
            }
            let display = match lang {
                Language::Fr => fr,
                Language::En => en,
            }
            .to_string();
            let key = display.to_lowercase();
            if key.is_empty() || seen_names.contains(&key) || existing_names.contains(&key) {
                continue;
            }
            seen_names.insert(key);
            out.push(Suggestion {
                item: DockItem::new(path, Some(display.clone())),
                name: display,
                icon: None,
            });
        }
        // Liste alphabétique unique (applications classiques + applications du Store).
        out.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
        out
    }

    /// Ouvre la boîte « Ajouter une application » avec les suggestions du menu Démarrer.
    fn open_add_modal(&mut self) {
        self.suggestions = self.build_suggestions();
        self.settings.modal = None;
        self.settings.lang_open = false;
        self.settings.add_modal = Some(settings::AddAppsModal {
            scroll: 0,
            search: String::new(),
        });
        self.settings.hover = Hit::None;
        self.render_settings();
    }

    /// Ajoute la suggestion affichée à la position `view_idx` (index dans la vue filtrée).
    fn add_suggestion(&mut self, view_idx: usize) {
        let Some(actual) = self.suggestion_view.get(view_idx).copied() else {
            return;
        };
        let Some(item) = self.suggestions.get(actual).map(|s| s.item.clone()) else {
            return;
        };
        // Suggestion ajoutée comme application d'un groupe personnalisé ?
        if self.settings.edit_modal.is_some() {
            let name = item.display_name();
            let resolved = platform::resolve_item(&item);
            let icon = self.load_item_icon(&item, &name, &resolved);
            if let Some(em) = self.settings.edit_modal.as_mut() {
                em.children.push(item);
                em.child_icons.push(icon);
                em.child_scroll = em
                    .children
                    .len()
                    .saturating_sub(settings::EDIT_MODAL_VISIBLE_CHILDREN);
            }
            self.settings.add_modal = None;
            self.settings.hover = Hit::None;
            self.render_settings();
            return;
        }
        let sug = self.suggestions.remove(actual);
        self.suggestion_view.clear();
        let device = self.edit_apps_device();
        self.add_dock_item(&device, sug.item, None, true);
        if let Some(am) = self.settings.add_modal.as_mut() {
            let max = self
                .suggestions
                .len()
                .saturating_sub(settings::ADD_MODAL_VISIBLE);
            am.scroll = am.scroll.min(max);
        }
        self.settings.hover = Hit::None;
        self.render_settings();
    }

    /// Exporte la configuration dans un fichier `.rudo` (style, applications, ou les deux).
    fn export_config(&mut self, with_style: bool, with_items: bool) {
        let owner = self.settings_owner();
        unsafe {
            let _ = SetForegroundWindow(owner);
        }
        self.modal_depth += 1;
        let picked = platform::save_rudo_dialog(owner, self.config.language);
        self.modal_depth -= 1;
        if let Some(path) = picked {
            let lang = self.config.language;
            // En mode « une liste par écran », la sauvegarde des applications exporte la
            // liste de l'écran en cours de réglage.
            let doc = if with_items && !self.config.shared_apps {
                let mut eff = self.config.clone();
                let dev = self.edit_screen_device();
                eff.items = self.config.items_ref(&dev).to_vec();
                eff.disabled_items.clear();
                config::make_rudo(&eff, with_style, with_items)
            } else {
                config::make_rudo(&self.config, with_style, with_items)
            };
            let text = serde_json::to_string_pretty(&doc).unwrap_or_default();
            let res = std::fs::write(&path, text);
            let fname = std::path::Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.clone());
            match res {
                Ok(_) => {
                    let msg = format!("{} {fname}", pick(lang, "Enregistré :", "Saved:"));
                    self.settings.set_status(msg, false);
                }
                Err(e) => {
                    let msg = format!("{} {e}", pick(lang, "Erreur :", "Error:"));
                    self.settings.set_status(msg, true);
                }
            }
        }
        if self.settings.visible {
            unsafe {
                let _ = SetForegroundWindow(self.settings.hwnd);
            }
            self.render_settings();
        }
    }

    /// Étape 1 de l'import : choisir le fichier `.rudo`, puis demander quoi importer.
    fn import_config(&mut self) {
        let owner = self.settings_owner();
        unsafe {
            let _ = SetForegroundWindow(owner);
        }
        self.settings.close_overlays();
        self.modal_depth += 1;
        let picked = platform::open_rudo_dialog(owner, self.config.language);
        self.modal_depth -= 1;
        if let Some(path) = picked {
            let parsed = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str::<config::RudoFile>(&t).ok())
                .filter(|d| d.format == config::RUDO_FORMAT);
            match parsed {
                Some(doc) => {
                    let has_style = doc.style.is_some();
                    let has_items = doc.items.is_some();
                    if !has_style && !has_items {
                        let msg = format!(
                            "{} (.rudo)",
                            pick(self.config.language, "Erreur : fichier invalide", "Error: invalid file")
                        );
                        self.settings.set_status(msg, true);
                    } else {
                        // Le fichier dit lui-même ce qu'il contient : on propose uniquement
                        // les sections disponibles dans la boîte de dialogue de choix.
                        self.pending_import = Some(doc);
                        self.settings.modal = Some(settings::ChoiceModal {
                            kind: settings::ModalKind::Import,
                            has_style,
                            has_items,
                        });
                        self.settings.hover = Hit::None;
                    }
                }
                None => {
                    let msg = format!(
                        "{} (.rudo)",
                        pick(self.config.language, "Erreur : fichier invalide", "Error: invalid file")
                    );
                    self.settings.set_status(msg, true);
                }
            }
        }
        if self.settings.visible {
            unsafe {
                let _ = SetForegroundWindow(self.settings.hwnd);
            }
            self.render_settings();
        }
    }

    /// Choix effectué dans la boîte de dialogue « Sauvegarder / Importer ».
    fn handle_modal_choice(&mut self, choice: settings::Choice) {
        let Some(modal) = self.settings.modal.take() else {
            return;
        };
        self.settings.hover = Hit::None;
        if choice == settings::Choice::Cancel {
            self.pending_import = None;
            self.render_settings();
            return;
        }
        let with_style = matches!(choice, settings::Choice::Style | settings::Choice::All)
            && modal.has_style;
        let with_items = matches!(choice, settings::Choice::Apps | settings::Choice::All)
            && modal.has_items;
        match modal.kind {
            settings::ModalKind::Save => self.export_config(with_style, with_items),
            settings::ModalKind::Import => self.apply_pending_import(with_style, with_items),
        }
    }

    /// Étape 2 de l'import : appliquer uniquement les sections choisies.
    fn apply_pending_import(&mut self, with_style: bool, with_items: bool) {
        let Some(doc) = self.pending_import.take() else {
            return;
        };
        let mut doc = doc;
        if !with_style {
            doc.style = None;
        }
        if !with_items {
            doc.items = None;
        }
        let (style_done, items_done) = config::apply_rudo(&mut self.config, &doc);
        if !style_done && !items_done {
            let msg = format!(
                "{} (.rudo)",
                pick(self.config.language, "Erreur : fichier invalide", "Error: invalid file")
            );
            self.settings.set_status(msg, true);
        } else {
            self.config.sanitize();
            self.normalize_screens();
            self.sync_docks();
            platform::set_autostart(self.config.start_on_login);
            if items_done {
                // Les applications du fichier remplacent entièrement celles du dock.
                self.config.disabled_items.clear();
                if !self.config.shared_apps {
                    // Mode indépendant : la liste importée remplace celle de chaque écran.
                    let imported = self.config.items.clone();
                    for sa in &mut self.config.screen_apps {
                        sa.items = imported.clone();
                    }
                }
                self.settings.app_scroll = 0;
                        self.rebuild_all_docks();
            }
            self.refresh_running_states();
            self.persist();
            self.set_settings_title();
            self.apply_layout();
            // Le style importé peut activer/désactiver le masquage complet ou changer le
            // raccourci d'affichage : le crochet clavier doit suivre immédiatement.
            self.update_hotkey_hook();
            let lang = self.config.language;
            let msg = match (style_done, items_done) {
                (true, true) => pick(
                    lang,
                    "Importé : style + applications",
                    "Imported: style + applications",
                )
                .to_string(),
                (true, false) => pick(
                    lang,
                    "Importé : style graphique",
                    "Imported: graphic style",
                )
                .to_string(),
                _ => pick(
                    lang,
                    "Importé : applications et ordre",
                    "Imported: applications and order",
                )
                .to_string(),
            };
            self.settings.set_status(msg, false);
            self.request_frame_all();
        }
        self.render_settings();
    }

    fn change_icon_dialog(&mut self, idx: usize) {
        let dev = self.cur_device();
        if self.config.items_ref(&dev).get(idx).is_none() {
            return;
        }
        unsafe {
            let _ = SetForegroundWindow(self.dock_hwnd);
        }
        self.modal_depth += 1;
        let picked = platform::pick_icon(self.dock_hwnd, self.config.language);
        self.modal_depth -= 1;
        if let Some(path) = picked {
            if let Some(it) = self.config.item_mut_scoped(&dev, idx) {
                it.icon = Some(path);
            }
            self.reload_item_icon(idx);
        }
    }

    /// Recharge l'icône d'un seul élément après modification (sur les docks concernés).
    fn reload_item_icon(&mut self, idx: usize) {
        let dev = self.cur_device();
        if idx >= self.config.items_ref(&dev).len() {
            return;
        }
        let shared = self.config.shared_apps;
        self.rebuild_all_docks();
        self.refresh_running_states();
        let n = self.dock_count();
        for i in 0..n {
            self.with_dock(i, |app| {
                if (shared || app.dock.monitor.device.eq_ignore_ascii_case(&dev))
                    && idx < app.dock.bounces.len()
                {
                    app.dock.bounces[idx] = BOUNCE_TOTAL * 0.6;
                }
            });
        }
        self.persist();
        self.apply_layout();
        self.render_settings();
        self.request_frame_all();
    }

    // -----------------------------------------------------------------------
    // Fenêtres en cours & état des applications
    // -----------------------------------------------------------------------

    fn refresh_running_states(&mut self) -> bool {
        let wins = platform::enumerate_windows(platform::current_pid());
        let fg = platform::foreground_window();
        let mut changed = false;
        let apply = |entries: &mut Vec<DockEntry>, changed: &mut bool| {
            for e in entries.iter_mut() {
                let mut rs = RunState::default();
                for w in &wins {
                    if e.resolved.matches_window(w) {
                        rs.count += 1;
                        if w.hwnd == fg {
                            rs.active = true;
                        }
                    }
                }
                if rs.count != e.run.count || rs.active != e.run.active {
                    *changed = true;
                }
                e.run = rs;
            }
        };
        apply(&mut self.dock.entries, &mut changed);
        for e in self.extra_docks.iter_mut() {
            apply(&mut e.dock.entries, &mut changed);
        }
        for e in self.parked_docks.iter_mut() {
            apply(&mut e.dock.entries, &mut changed);
        }
        self.windows = wins;
        changed
    }

    fn poll_running(&mut self) -> bool {
        self.refresh_running_states()
    }

    // -----------------------------------------------------------------------
    // Animation
    // -----------------------------------------------------------------------

    fn request_frame(&mut self) {
        if self.dock.anim_timer || self.dock_hwnd.0.is_null() {
            return;
        }
        self.dock.last_tick = Instant::now();
        unsafe {
            SetTimer(self.dock_hwnd, TIMER_ANIM, 15, None);
        }
        self.dock.anim_timer = true;
    }

    fn stop_anim_timer(&mut self) {
        if self.dock.anim_timer {
            unsafe {
                let _ = KillTimer(self.dock_hwnd, TIMER_ANIM);
            }
            self.dock.anim_timer = false;
        }
    }

    fn cursor_logical(&self) -> (f32, f32) {
        let cp = platform::cursor_pos();
        let cp = platform::screen_to_client(self.dock_hwnd, cp);
        let s = self.dock.dpi_scale.max(0.5);
        (cp.x as f32 / s, cp.y as f32 / s)
    }

    fn on_anim_tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.dock.last_tick).as_secs_f32();
        self.dock.last_tick = now;
        let cursor = if self.dock.inside && !self.dock.drag.map(|d| d.active).unwrap_or(false) {
            Some(self.cursor_logical())
        } else {
            None
        };
        let hold = self.settings.visible;
        let r0 = self.dock.reveal;
        let animating = self.dock.animate(&self.config, dt, now, cursor, hold);
        let r1 = self.dock.reveal;
        trace(format!(
            "tick reveal {:.2}->{:.2} animating={} inside={} hold={} hide_in={:?}",
            r0,
            r1,
            animating,
            self.dock.inside,
            hold,
            self.dock
                .hide_at
                .map(|t| t.saturating_duration_since(now).as_millis() as i64)
        ));
        self.dock.render(&self.renderer, &self.config);
        if !animating {
            self.stop_anim_timer();
        }
    }

    /// Vérifie la position réelle du curseur (fiable même sans WM_MOUSELEAVE).
    fn update_cursor_inside(&mut self, now: Instant) -> bool {
        if self.dock.drag.map(|d| d.active).unwrap_or(false) {
            return false;
        }
        let (lx, ly) = self.cursor_logical();
        let over = self.dock.is_interactive_at(&self.config, lx, ly);
        if over {
            let changed = !self.dock.inside;
            self.dock.inside = true;
            self.dock.hide_at = None;
            self.dock.hotkey_revealed = false;
            changed
        } else if self.dock.inside {
            self.dock.inside = false;
            self.dock.hide_at =
                Some(now + Duration::from_millis(self.config.auto_hide_delay_ms as u64));
            true
        } else {
            false
        }
    }

    /// Recharge l'icône de la Corbeille sur tous les docks quand elle passe de pleine à
    /// vide (ou inversement) — l'icône du shell change selon l'état de la Corbeille.
    fn refresh_recycle_bin_icons(&mut self) {
        let n = self.dock_count();
        let mut any = false;
        for i in 0..n {
            let updates: Vec<(usize, Pixmap)> = self.with_dock(i, |app| {
                let mut out = Vec::new();
                for (idx, e) in app.dock.entries.iter().enumerate() {
                    if e.separator || !platform::is_recycle_bin_path(&e.resolved.target) {
                        continue;
                    }
                    let item = DockItem::new(e.resolved.target.clone(), None);
                    let icon = app.load_item_icon(&item, &e.name, &e.resolved);
                    out.push((idx, icon));
                }
                out
            });
            if !updates.is_empty() {
                any = true;
                self.with_dock(i, |app| {
                    for (idx, icon) in updates {
                        if let Some(e) = app.dock.entries.get_mut(idx) {
                            e.icon = icon;
                        }
                    }
                });
            }
        }
        if any {
            if self.settings.visible {
                self.render_settings();
            }
            self.request_frame_all();
        }
    }

    fn on_poll(&mut self) {
        if !self.dock.visible {
            return;
        }
        let now = Instant::now();
        // Horloge du dock : redessine les docks au changement de minute.
        let lt = platform::local_time();
        let clock_key = (lt.year, lt.month, lt.day, lt.hour, lt.minute);
        if clock_key != self.last_clock_key {
            self.last_clock_key = clock_key;
            self.request_frame_all();
        }
        // Icône dynamique de la Corbeille (pleine / vide), vérifiée ~1 fois par seconde.
        if now.duration_since(self.last_recycle_check) >= Duration::from_millis(700) {
            self.last_recycle_check = now;
            let has = platform::recycle_bin_has_items();
            if has != self.recycle_full {
                self.recycle_full = has;
                self.refresh_recycle_bin_icons();
            }
        }
        let mut run_changed = self.poll_running();
        if let Some((target, deadline)) = self.pending_focus.clone() {
            if let Some(w) = self
                .windows
                .iter()
                .find(|w| platform::target_matches_window(&target, w) && !w.minimized)
            {
                let hwnd = w.hwnd;
                platform::focus_window(hwnd);
                self.pending_focus = None;
                run_changed |= self.poll_running();
            } else if now >= deadline {
                self.pending_focus = None;
            }
        }
        // Curseur, auto-masquage et compte à rebours : pour CHAQUE dock (chaque écran).
        let n = self.dock_count();
        for i in 0..n {
            let visible = self.with_dock(i, |app| app.dock.visible);
            if !visible {
                continue;
            }
            let (inside_changed, fire) = self.with_dock(i, |app| {
                let inside_changed = app.update_cursor_inside(now);
                let mut fire = false;
                if app.config.auto_hide
                    && !app.settings.visible
                    && !app.dock.inside
                    && !app.dock.hotkey_revealed
                    && app.dock.drag.is_none()
                    && app.group_popup.is_none()
                {
                    if app.dock.hide_at.is_none() {
                        app.dock.hide_at = Some(
                            now + Duration::from_millis(app.config.auto_hide_delay_ms as u64),
                        );
                    }
                    if let Some(t) = app.dock.hide_at {
                        if now >= t && app.dock.reveal > 0.002 {
                            fire = true;
                        }
                    }
                } else if !app.config.auto_hide {
                    app.dock.hide_at = None;
                }
                (inside_changed, fire)
            });
            if inside_changed || fire || run_changed {
                self.with_dock(i, |app| app.request_frame());
            }
        }
        // Garantit que le dock reste au niveau demandé (surtout « À l'arrière plan »).
        self.enforce_all_docks_zorder();
    }

    // -----------------------------------------------------------------------
    // Lancement / activation
    // -----------------------------------------------------------------------

    fn activate_entry(&mut self, idx: usize) {
        if self.dock.entries.is_empty() {
            self.add_app_dialog();
            return;
        }
        let Some(entry) = self.dock.entries.get(idx) else {
            return;
        };
        if entry.separator || entry.clock {
            // Un séparateur ou l'horloge ne lancent rien.
            return;
        }
        if entry.start_menu {
            // Ouvre (ou ferme) le menu Démarrer de Windows.
            platform::toggle_start_menu();
            return;
        }
        if entry.is_group {
            // Un groupe ouvre son menu d'applications (thémé comme le dock).
            self.open_group_popup(idx);
            return;
        }
        // Mode « lanceur uniquement » (défaut) : chaque clic lance une nouvelle instance,
        // même si l'application est déjà ouverte.
        if self.config.launcher_only {
            self.launch_entry(idx);
            return;
        }
        let group: Vec<HWND> = self
            .windows
            .iter()
            .filter(|w| entry.resolved.matches_window(w))
            .map(|w| w.hwnd)
            .collect();
        if group.is_empty() {
            self.launch_entry(idx);
        } else {
            // Mode barre des tâches / dock macOS : ramène, réduit ou restaure les fenêtres.
            let fg = platform::foreground_window();
            if group.contains(&fg) {
                platform::minimize_windows(&group);
            } else {
                let target = self
                    .windows
                    .iter()
                    .find(|w| group.contains(&w.hwnd) && !w.minimized)
                    .map(|w| w.hwnd)
                    .unwrap_or(group[0]);
                platform::focus_window(target);
            }
            self.poll_running();
            self.request_frame_all();
        }
    }

    /// Lance l'élément `idx` dans une nouvelle instance (ou ouvre le menu d'un groupe).
    /// Utilisé par le mode « lanceur uniquement » et par le menu « Nouvelle instance ».
    fn launch_entry(&mut self, idx: usize) {
        let Some(entry) = self.dock.entries.get(idx) else {
            return;
        };
        if entry.separator || entry.clock {
            return;
        }
        if entry.start_menu {
            platform::toggle_start_menu();
            return;
        }
        if entry.is_group {
            self.open_group_popup(idx);
            return;
        }
        let focus_key = entry.resolved.focus_key();
        let res = entry.resolved.clone();
        let name = entry.name.clone();
        trace(format!("launch[{idx}] '{}' args='{}'", res.target, res.args));
        let ok = platform::shell_execute_resolved(&res, false, self.dock_hwnd);
        trace(format!("launch[{idx}] shell_execute ok={ok}"));
        if ok {
            if idx < self.dock.bounces.len() {
                self.dock.bounces[idx] = BOUNCE_TOTAL;
            }
            // Si l'application ne passe pas au premier plan toute seule (notre dock
            // est sans activation), on l'y amène dès que sa fenêtre apparaît.
            if let Some(key) = focus_key {
                self.pending_focus = Some((key, Instant::now() + Duration::from_millis(4000)));
            }
            self.request_frame_all();
        } else {
            let text = match self.config.language {
                Language::Fr => format!(
                    "Impossible de lancer « {name} ».\nVérifie que le fichier existe toujours."
                ),
                Language::En => format!(
                    "Could not launch \"{name}\".\nCheck that the file still exists."
                ),
            };
            platform::message_box(self.dock_hwnd, "RustDock", &text, true);
        }
    }

    /// Ferme le menu (thémé) d'un groupe personnalisé s'il est ouvert.
    fn close_group_popup(&mut self) {
        let hook = POPUP_HOOK.swap(0, Ordering::Relaxed);
        if hook != 0 {
            unsafe {
                let _ = UnhookWindowsHookEx(HHOOK(hook as *mut c_void));
            }
        }
        if let Some(p) = self.group_popup.take() {
            unsafe {
                if !p.hwnd.0.is_null() {
                    let _ = DestroyWindow(p.hwnd);
                }
            }
        }
    }

    /// Ouvre le menu des applications d'un groupe, dessiné avec le thème du dock
    /// (mêmes couleurs, opacité, coins et texte clair/sombre que le dock), ancré près
    /// de l'icône du groupe et orienté selon le bord du dock.
    fn open_group_popup(&mut self, group_idx: usize) {
        self.close_group_popup();
        let Some(entry) = self.dock.entries.get(group_idx) else {
            return;
        };
        if entry.children.is_empty() {
            let msg = pick(
                self.config.language,
                "Ce groupe est vide. Ajoutez des applications depuis Paramètres → Applications.",
                "This group is empty. Add applications from Settings → Applications.",
            );
            platform::message_box(self.dock_hwnd, "RustDock", msg, false);
            return;
        }
        let items: Vec<GroupMenuItem> = entry
            .children
            .iter()
            .map(|c| GroupMenuItem {
                name: c.name.clone(),
                path: c.path.clone(),
                resolved: c.resolved.clone(),
                exe: c.resolved.focus_key(),
                icon: c.icon.clone(),
            })
            .collect();
        // Le menu remplace le survol : on remet le dock au repos (plus d'étiquette ni de
        // zoom derrière le menu) et on recalcule les emplacements pour l'ancrage.
        self.dock.reset_motion();
        if self.dock.visible {
            self.dock.render(&self.renderer, &self.config);
        }
        let dpi = self.dock.dpi_scale.max(0.5);
        let work = self.dock.monitor.work;
        let work_h_px = work.bottom - work.top;
        let row_h = GROUP_POPUP_ROW_H;
        let pad = GROUP_POPUP_PAD;
        let shadow = GROUP_POPUP_SHADOW;
        let max_rows = (((work_h_px as f32 / dpi) - 32.0) / row_h)
            .floor()
            .max(1.0) as usize;
        let visible_rows = items.len().min(max_rows.max(1));
        // Par défaut, le menu d'un groupe n'affiche que les icônes (noms masqués) ;
        // l'option « Afficher le nom dans les dossiers » ajoute les libellés.
        let show_labels = self.config.group_labels;
        let width = if show_labels {
            let mut max_text = 0.0f32;
            for it in &items {
                let w = self.renderer.text_width(true, 14.5 * dpi, &it.name) / dpi;
                if w > max_text {
                    max_text = w;
                }
            }
            (pad * 2.0 + 6.0 + GROUP_POPUP_ICON + 10.0 + max_text + 16.0).clamp(180.0, 360.0)
        } else {
            // Icône seule : petite colonne compacte (icône centrée).
            64.0
        };
        let height = pad * 2.0 + visible_rows as f32 * row_h;
        let pixel_w = ((width + 2.0 * shadow) * dpi).round() as i32;
        let pixel_h = ((height + 2.0 * shadow) * dpi).round() as i32;

        // Texte clair ou sombre selon le thème du dock.
        let theme = self.config.theme;
        let custom_bg = self.config.custom_bg.clone();
        let custom_bg2 = self.config.custom_bg2.clone();
        let custom_gradient = self.config.custom_gradient;
        let light_text =
            render::theme_is_light(theme, &custom_bg, &custom_bg2, custom_gradient);

        // Ancrage près de l'icône du groupe, du côté intérieur de l'écran.
        let edge = self.dock.geo.edge;
        let vertical = edge.is_vertical();
        let center_a = self
            .dock
            .slots
            .get(group_idx)
            .map(|s| s.center_x)
            .unwrap_or(self.dock.geo.across * 0.5);
        let bg = self.dock.bg_screen;
        let menu_w_px = (width * dpi).round() as i32;
        let menu_h_px = (height * dpi).round() as i32;
        let gap_px = (8.0 * dpi).round() as i32;
        let icon_cx = (self.dock.win_x as f32 + center_a * dpi).round() as i32;
        let icon_cy = (self.dock.win_y as f32 + center_a * dpi).round() as i32;
        let (mut mx, mut my) = match edge {
            DockPosition::Bottom => (icon_cx - menu_w_px / 2, bg.1 - gap_px - menu_h_px),
            DockPosition::Top => (icon_cx - menu_w_px / 2, bg.1 + bg.3 + gap_px),
            DockPosition::Left => (bg.0 + bg.2 + gap_px, icon_cy - menu_h_px / 2),
            DockPosition::Right => (bg.0 - gap_px - menu_w_px, icon_cy - menu_h_px / 2),
        };
        let margin = (4.0 * dpi).round() as i32;
        mx = mx.clamp(
            work.left + margin,
            (work.right - margin - menu_w_px).max(work.left + margin),
        );
        my = my.clamp(
            work.top + margin,
            (work.bottom - margin - menu_h_px).max(work.top + margin),
        );
        // Si le menu dépasse de l'autre côté du dock (écran étroit), on le recolle au bord.
        if !vertical {
            if edge == DockPosition::Bottom && my + menu_h_px + gap_px > bg.1 {
                my = (bg.1 - gap_px - menu_h_px).max(work.top + margin);
            }
        }
        let shadow_px = (shadow * dpi).round() as i32;
        let win_x = mx - shadow_px;
        let win_y = my - shadow_px;

        let hinst = HINSTANCE(
            unsafe { GetModuleHandleW(None) }
                .map(|h| h.0)
                .unwrap_or(ptr::null_mut()),
        );
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let Ok(hwnd) = (unsafe {
            CreateWindowExW(
                ex,
                GROUP_MENU_CLASS,
                w!("RustDock"),
                WS_POPUP,
                win_x,
                win_y,
                pixel_w.max(1),
                pixel_h.max(1),
                None,
                None,
                hinst,
                None,
            )
        }) else {
            return;
        };
        let popup = GroupPopup {
            hwnd,
            dock_hwnd: self.dock_hwnd,
            dock_device: self.dock.monitor.device.clone(),
            group_idx,
            items,
            hover: None,
            pressed: None,
            press_screen: None,
            drag_active: false,
            drag_index: None,
            scroll: 0,
            visible_rows,
            row_h,
            pad,
            width,
            height,
            shadow,
            dpi,
            x: win_x,
            y: win_y,
            surface: LayeredSurface::new(pixel_w.max(1), pixel_h.max(1)),
            canvas: Pixmap::new(pixel_w.max(1) as u32, pixel_h.max(1) as u32),
            theme,
            custom_bg,
            custom_bg2,
            custom_gradient,
            show_labels,
            opacity: self.config.background_opacity,
            radii: self.dock.corner_radii,
            light_text,
        };
        self.group_popup = Some(popup);
        self.render_group_popup();
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                win_x,
                win_y,
                pixel_w.max(1),
                pixel_h.max(1),
                SWP_NOACTIVATE,
            );
            // Crochet souris global : ferme le menu sur clic extérieur et avale ces clics.
            if let Ok(h) = SetWindowsHookExW(WH_MOUSE_LL, Some(popup_mouse_proc), hinst, 0) {
                POPUP_HOOK.store(h.0 as isize, Ordering::Relaxed);
            }
        }
    }

    /// Traite un clic dans le menu de groupe (ligne = lancement, extérieur = fermeture).
    fn handle_group_popup_click(&mut self, inside: bool, row: Option<usize>) {
        if let Some(idx) = row {
            let Some((name, res, exe, dock_hwnd, group_idx)) =
                self.group_popup.as_ref().and_then(|p| {
                    p.items.get(idx).map(|it| {
                        (
                            it.name.clone(),
                            it.resolved.clone(),
                            it.exe.clone(),
                            p.dock_hwnd,
                            p.group_idx,
                        )
                    })
                })
            else {
                return;
            };
            self.close_group_popup();
            let di = if self.dock_hwnd == dock_hwnd {
                Some(0)
            } else {
                self.extra_docks
                    .iter()
                    .position(|e| e.hwnd == dock_hwnd)
                    .map(|i| i + 1)
            };
            if let Some(di) = di {
                self.with_dock(di, |app| {
                    app.launch_group_child(group_idx, &name, &res, exe.as_deref())
                });
            } else {
                self.launch_group_child(group_idx, &name, &res, exe.as_deref());
            }
        } else if !inside {
            self.close_group_popup();
        }
    }

    /// Enregistre le nouvel ordre des applications d'un groupe après un glisser-déposer
    /// dans son menu (met à jour la configuration, le dock et l'aperçu du dossier).
    fn commit_group_reorder(
        &mut self,
        order: &[(String, String)],
        device: &str,
        group_idx: usize,
    ) {
        {
            let Some(item) = self.config.item_mut_scoped(device, group_idx) else {
                return;
            };
            let Some(children) = item.children.as_mut() else {
                return;
            };
            let mut old = std::mem::take(children);
            let mut new_children = Vec::with_capacity(old.len());
            for (path, name) in order {
                let pos = old
                    .iter()
                    .position(|c| c.path.eq_ignore_ascii_case(path) && c.display_name() == *name)
                    .or_else(|| old.iter().position(|c| c.path.eq_ignore_ascii_case(path)));
                if let Some(p) = pos {
                    new_children.push(old.remove(p));
                }
            }
            new_children.extend(old);
            *children = new_children;
        }
        self.rebuild_all_docks();
        self.refresh_running_states();
        self.persist();
        self.apply_layout();
        if self.settings.visible {
            self.render_settings();
        }
        self.request_frame_all();
    }

    /// Dessine le menu de groupe dans son canevas puis met à jour la fenêtre layered.
    fn render_group_popup(&mut self) {
        let Some(p) = self.group_popup.as_mut() else {
            return;
        };
        let Some(mut canvas) = p.canvas.take() else {
            return;
        };
        let s = p.dpi;
        canvas.fill(tiny_skia::Color::TRANSPARENT);
        let bx = (p.shadow * s).round();
        let by = bx;
        let bw = (p.width * s).round();
        let bh = (p.height * s).round();
        let radii = p.radii.map(|v| v * s);
        render::soft_shadow_corners(&mut canvas, bx, by, bw, bh, radii, 0.42, 6, 2.0 * s);
        let pal = render::palette(
            p.theme,
            &p.custom_bg,
            &p.custom_bg2,
            p.custom_gradient,
        );
        let opacity = p.opacity.clamp(0.0, 1.0);
        let c_top = render::with_alpha(pal.dock_top, opacity);
        let c_bottom = render::with_alpha(pal.dock_bottom, opacity);
        let bg_paint = render::vgradient(bx, by, by + bh, c_top, c_bottom);
        render::fill_round_rect_corners(&mut canvas, bx, by, bw, bh, radii, &bg_paint);
        // Reflet discret, comme le fond du dock.
        let gloss = render::vgradient(
            bx,
            by,
            by + bh * 0.42,
            render::rgba(255, 255, 255, (22.0 * opacity) as u8),
            render::rgba(255, 255, 255, 0),
        );
        let gr = [
            (radii[0] - 1.0 * s).max(0.0),
            (radii[1] - 1.0 * s).max(0.0),
            0.0,
            0.0,
        ];
        if let Some(path) = render::round_rect_path_corners(
            bx + 1.0 * s,
            by + 1.0 * s,
            bw - 2.0 * s,
            bh * 0.42,
            gr,
        ) {
            canvas.fill_path(
                &path,
                &gloss,
                tiny_skia::FillRule::Winding,
                tiny_skia::Transform::identity(),
                None,
            );
        }
        let inner = radii.map(|v| (v - 0.6 * s).max(0.0));
        render::stroke_round_rect_corners(
            &mut canvas,
            bx + 0.6 * s,
            by + 0.6 * s,
            (bw - 1.2 * s).max(0.0),
            (bh - 1.2 * s).max(0.0),
            inner,
            render::with_alpha(pal.border, 0.35 + 0.65 * opacity),
            1.1 * s,
        );

        let text_col = if p.light_text {
            render::rgba(24, 28, 38, 250)
        } else {
            render::rgba(246, 247, 250, 252)
        };
        let base_hover_a = if p.light_text { 24u8 } else { 28u8 };
        for local in 0..p.visible_rows {
            let idx = p.scroll + local;
            let Some(item) = p.items.get(idx) else {
                break;
            };
            let rx = bx + p.pad * s;
            let ry = by + (p.pad + local as f32 * p.row_h) * s;
            let rw = (p.width - 2.0 * p.pad) * s;
            let rh = p.row_h * s;
            if p.hover == Some(idx) || (p.drag_active && p.drag_index == Some(idx)) {
                let dragging_here = p.drag_active && p.drag_index == Some(idx);
                let alpha = if dragging_here {
                    base_hover_a + 20
                } else {
                    base_hover_a
                };
                let hover_col = if p.light_text {
                    render::rgba(0, 0, 0, alpha)
                } else {
                    render::rgba(255, 255, 255, alpha)
                };
                render::fill_round_rect_color(
                    &mut canvas,
                    rx,
                    ry + 1.0 * s,
                    rw,
                    rh - 2.0 * s,
                    8.0 * s,
                    hover_col,
                );
                if dragging_here {
                    render::stroke_round_rect(
                        &mut canvas,
                        rx + 0.5 * s,
                        ry + 1.5 * s,
                        rw - s,
                        rh - 3.0 * s,
                        8.0 * s,
                        if p.light_text {
                            render::rgba(0, 0, 0, 70)
                        } else {
                            render::rgba(255, 255, 255, 85)
                        },
                        1.0 * s,
                    );
                }
            }
            let isz = GROUP_POPUP_ICON * s;
            let iy = ry + (rh - isz) * 0.5;
            let ix = if p.show_labels {
                rx + 6.0 * s
            } else {
                // Icône seule : centrée horizontalement dans la ligne.
                bx + (bw - isz) * 0.5
            };
            render::blit_scaled(&mut canvas, &item.icon, ix, iy, isz, isz, 1.0, 5.0 * s);
            if p.show_labels {
                let tx = rx + 6.0 * s + isz + 10.0 * s;
                let max_w = (bx + bw - p.pad * s - 12.0 * s) - tx;
                let name = fit_text_owned(&self.renderer, true, 14.5 * s, &item.name, max_w);
                self.renderer.draw_text(
                    &mut canvas,
                    true,
                    14.5 * s,
                    text_col,
                    tx,
                    ry + rh * 0.5 + 5.2 * s,
                    render::Align::Left,
                    &name,
                    1.0,
                );
            }
        }
        // Barre de défilement si le groupe contient plus de lignes que visibles.
        if p.items.len() > p.visible_rows {
            let track_x = bx + bw - p.pad * s - 3.0 * s;
            let track_y = by + p.pad * s + 2.0 * s;
            let track_h = (p.height - 2.0 * p.pad) * s - 4.0 * s;
            let (r, g, b) = if p.light_text { (0, 0, 0) } else { (255, 255, 255) };
            render::fill_round_rect_color(
                &mut canvas,
                track_x,
                track_y,
                3.0 * s,
                track_h,
                1.5 * s,
                render::rgba(r, g, b, 44),
            );
            let total = p.items.len();
            let thumb_h = (track_h * p.visible_rows as f32 / total as f32).max(14.0 * s);
            let max_scroll = (total - p.visible_rows).max(1) as f32;
            let ty = track_y + (track_h - thumb_h) * p.scroll as f32 / max_scroll;
            let thumb_col = if p.light_text {
                render::rgba(0, 0, 0, 150)
            } else {
                render::rgba(235, 237, 241, 190)
            };
            render::fill_round_rect_color(&mut canvas, track_x, ty, 3.0 * s, thumb_h, 1.5 * s, thumb_col);
        }
        if let Some(surface) = p.surface.as_mut() {
            surface.update(p.hwnd, &canvas, p.x, p.y);
        }
        p.canvas = Some(canvas);
    }

    /// Messages de la fenêtre du menu de groupe (souris capturée : tout clic extérieur
    /// ferme le menu ; molette pour défiler un groupe plus long que l'écran).
    unsafe fn on_group_popup_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_MOUSEMOVE => {
                let Some(p) = self.group_popup.as_ref() else {
                    return LRESULT(0);
                };
                let (mx, my) = lparam_xy(lp);
                let cx = mx as f32 / p.dpi - p.shadow;
                let cy = my as f32 / p.dpi - p.shadow;
                let new_hover = group_popup_row_at(p, cx, cy);
                if p.hover != new_hover {
                    if let Some(p) = self.group_popup.as_mut() {
                        p.hover = new_hover;
                    }
                    self.render_group_popup();
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                // Clic simulé (PostMessage) : comportement immédiat.
                let Some(p) = self.group_popup.as_ref() else {
                    return LRESULT(0);
                };
                let (mx, my) = lparam_xy(lp);
                let cx = mx as f32 / p.dpi - p.shadow;
                let cy = my as f32 / p.dpi - p.shadow;
                let inside = cx >= 0.0 && cx <= p.width && cy >= 0.0 && cy <= p.height;
                let row = group_popup_row_at(p, cx, cy);
                self.handle_group_popup_click(inside, row);
                LRESULT(0)
            }
            WM_RBUTTONDOWN => {
                self.close_group_popup();
                LRESULT(0)
            }
            WM_APP_POPUP_CLICK => {
                // Appui réel (via crochet souris) : prépare un clic ou un glisser-déposer.
                let btn = wp.0 as u32;
                if btn == WM_RBUTTONDOWN {
                    self.close_group_popup();
                    return LRESULT(0);
                }
                let Some(p) = self.group_popup.as_ref() else {
                    return LRESULT(0);
                };
                let (sx, sy) = lparam_xy(lp);
                let (cx, cy) = group_popup_local(p, sx, sy);
                let inside = cx >= 0.0 && cx <= p.width && cy >= 0.0 && cy <= p.height;
                if !inside {
                    self.close_group_popup();
                    return LRESULT(0);
                }
                let row = group_popup_row_at(p, cx, cy);
                if let Some(idx) = row {
                    if let Some(p) = self.group_popup.as_mut() {
                        p.pressed = Some(idx);
                        p.press_screen = Some((sx, sy));
                        p.drag_active = false;
                        p.drag_index = None;
                        p.hover = Some(idx);
                    }
                    self.render_group_popup();
                }
                LRESULT(0)
            }
            WM_APP_POPUP_UP => {
                // Relâchement : lance l'application cliquée, ou valide le nouvel ordre.
                let Some(p) = self.group_popup.as_ref() else {
                    return LRESULT(0);
                };
                let (sx, sy) = lparam_xy(lp);
                let (cx, cy) = group_popup_local(p, sx, sy);
                let inside = cx >= 0.0 && cx <= p.width && cy >= 0.0 && cy <= p.height;
                let row = group_popup_row_at(p, cx, cy);
                let pressed = p.pressed;
                let drag_active = p.drag_active;
                let drag_index = p.drag_index;
                let reorder: Option<(Vec<(String, String)>, String, usize)> = if drag_active {
                    Some((
                        p.items
                            .iter()
                            .map(|it| (it.path.clone(), it.name.clone()))
                            .collect(),
                        p.dock_device.clone(),
                        p.group_idx,
                    ))
                } else {
                    None
                };
                if let Some(p) = self.group_popup.as_mut() {
                    p.pressed = None;
                    p.press_screen = None;
                    p.drag_active = false;
                    p.drag_index = None;
                }
                if let Some((order, device, gi)) = reorder {
                    self.commit_group_reorder(&order, &device, gi);
                    if let Some(p) = self.group_popup.as_mut() {
                        p.hover = drag_index;
                    }
                    self.render_group_popup();
                } else if let Some(pr) = pressed {
                    if inside && row == Some(pr) {
                        self.handle_group_popup_click(true, Some(pr));
                    } else if !inside {
                        self.close_group_popup();
                    } else {
                        self.render_group_popup();
                    }
                } else if !inside {
                    self.close_group_popup();
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) as u16) as i16 as i32;
                if delta != 0 {
                    let Some(p) = self.group_popup.as_mut() else {
                        return LRESULT(0);
                    };
                    if p.items.len() > p.visible_rows {
                        let max = (p.items.len() - p.visible_rows) as i32;
                        let step = if delta > 0 { -1 } else { 1 };
                        let ns = (p.scroll as i32 + step).clamp(0, max) as usize;
                        if ns != p.scroll {
                            p.scroll = ns;
                            p.hover = None;
                            self.render_group_popup();
                        }
                    }
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                if self.group_popup.is_some() {
                    self.close_group_popup();
                }
                LRESULT(0)
            }
            WM_DESTROY => LRESULT(0),
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    /// Lance une application contenue dans un groupe (clic dans son menu).
    fn launch_group_child(
        &mut self,
        group_idx: usize,
        name: &str,
        res: &ResolvedItem,
        exe: Option<&str>,
    ) {
        trace(format!("group[{group_idx}] launch '{}' args='{}'", res.target, res.args));
        let ok = platform::shell_execute_resolved(res, false, self.dock_hwnd);
        if ok {
            if group_idx < self.dock.bounces.len() {
                self.dock.bounces[group_idx] = BOUNCE_TOTAL;
            }
            if let Some(exe) = exe {
                self.pending_focus = Some((exe.to_string(), Instant::now() + Duration::from_millis(4000)));
            }
            self.request_frame_all();
        } else {
            let text = match self.config.language {
                Language::Fr => format!(
                    "Impossible de lancer « {name} ».\nVérifie que le fichier existe toujours."
                ),
                Language::En => format!(
                    "Could not launch \"{name}\".\nCheck that the file still exists."
                ),
            };
            platform::message_box(self.dock_hwnd, "RustDock", &text, true);
        }
    }

    fn run_as_admin(&mut self, idx: usize) {
        let Some(entry) = self.dock.entries.get(idx) else {
            return;
        };
        if entry.separator || entry.clock || entry.start_menu {
            return;
        }
        let res = entry.resolved.clone();
        let ok = platform::shell_execute_resolved(&res, true, self.dock_hwnd);
        if ok && idx < self.dock.bounces.len() {
            self.dock.bounces[idx] = BOUNCE_TOTAL;
            self.request_frame_all();
        }
    }

    // -----------------------------------------------------------------------
    // Messages
    // -----------------------------------------------------------------------

    unsafe fn on_message(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // Fenêtre du menu d'un groupe personnalisé.
        let popup_hwnd = self.group_popup.as_ref().map(|p| p.hwnd);
        if popup_hwnd == Some(hwnd) && !hwnd.0.is_null() {
            return self.on_group_popup_message(hwnd, msg, wp, lp);
        }
        // Messages diffusés : traités une seule fois, par la fenêtre du dock principal.
        if hwnd == self.dock_hwnd && !self.dock_hwnd.0.is_null() {
            if msg == self.taskbar_created_msg && self.taskbar_created_msg != 0 {
                self.add_tray();
                return LRESULT(0);
            }
            if msg == self.show_msg && self.show_msg != 0 {
                if !self.dock.visible {
                    self.toggle_show();
                } else {
                    self.open_settings();
                }
                return LRESULT(0);
            }
            return self.on_dock_message(msg, wp, lp);
        }
        if let Some(idx) = self.extra_docks.iter().position(|e| e.hwnd == hwnd) {
            // Les docks secondaires reçoivent les mêmes messages que le principal
            // (hors messages diffusés, déjà traités par le principal).
            if (msg == self.taskbar_created_msg && self.taskbar_created_msg != 0)
                || (msg == self.show_msg && self.show_msg != 0)
            {
                return LRESULT(0);
            }
            return self.with_dock(idx + 1, |app| app.on_dock_message(msg, wp, lp));
        }
        if Some(hwnd) == self.settings_hwnd {
            self.on_settings_message(msg, wp, lp)
        } else {
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }

    unsafe fn on_dock_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_TIMER => {
                let id = wp.0;
                if id == TIMER_ANIM {
                    self.on_anim_tick();
                } else if id == TIMER_POLL {
                    self.on_poll();
                } else if id == TIMER_UPDATE {
                    self.start_update_check(false);
                }
                LRESULT(0)
            }
            WM_APP_UPDATE => {
                self.handle_update_messages();
                LRESULT(0)
            }
            WM_APP_HOTKEY => {
                self.toggle_full_hide_docks();
                LRESULT(0)
            }
            WM_APP_HOTKEY_CAPTURED => {
                self.finish_hotkey_capture();
                LRESULT(0)
            }
            WM_TRAY => {
                let ev = (lp.0 as u32) & 0xFFFF;
                if ev == WM_LBUTTONUP {
                    self.toggle_show();
                } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                    self.show_tray_menu();
                } else if ev == NIN_BALLOONUSERCLICK {
                    // Clic sur la notification de mise à jour : ouvrir À propos pour installer.
                    self.open_settings_about();
                }
                LRESULT(0)
            }
            WM_APP_SHOW => {
                if !self.dock.visible {
                    self.toggle_show();
                } else {
                    self.open_settings();
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let s = self.dock.dpi_scale.max(0.5);
                let (x, y) = lparam_xy(lp);
                let (x, y) = (x as f32 / s, y as f32 / s);
                self.track_mouse_leave();
                if !self.dock.inside {
                    self.dock.inside = true;
                    self.dock.hide_at = None;
                }
                // Le dock révélé au clavier a été rejoint par le curseur : le masquage
                // automatique reprendra quand la souris en sortira.
                self.dock.hotkey_revealed = false;
                if let Some(drag) = self.dock.drag {
                    if (wp.0 & 0x0001) != 0 {
                        let dist = ((x - drag.start_x).powi(2) + (y - drag.start_y).powi(2)).sqrt();
                        if !drag.active && dist > 6.0 {
                            if let Some(d) = self.dock.drag.as_mut() {
                                d.active = true;
                            }
                            self.dock.hover_t = 0.0;
                        }
                        let active = self.dock.drag.map(|d| d.active).unwrap_or(false);
                        if active && !self.config.lock_items {
                            let n = self.dock.entries.len();
                            if n > 0 && !self.dock.slots.is_empty() {
                                let mut best = 0usize;
                                let mut bd = f32::MAX;
                                for (i, sl) in self.dock.slots.iter().enumerate() {
                                    let d = (x - sl.center_x).abs();
                                    if d < bd {
                                        bd = d;
                                        best = i;
                                    }
                                }
                                let target = best.min(n - 1);
                                let mut cur = self.dock.drag.map(|d| d.index).unwrap_or(0).min(n - 1);
                                while cur < target {
                                    self.move_item_live(cur, cur + 1);
                                    cur += 1;
                                }
                                while cur > target {
                                    self.move_item_live(cur, cur - 1);
                                    cur -= 1;
                                }
                                if let Some(d) = self.dock.drag.as_mut() {
                                    d.index = cur;
                                }
                                self.dock.hover = Some(cur);
                            }
                        }
                    }
                }
                self.request_frame();
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let now = Instant::now();
                if self.update_cursor_inside(now) {
                    self.request_frame();
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let s = self.dock.dpi_scale.max(0.5);
                let (x, y) = lparam_xy(lp);
                let (x, y) = (x as f32 / s, y as f32 / s);
                self.dock.inside = true;
                self.dock.hide_at = None;
                if self.config.auto_hide && self.dock.reveal < 0.9 {
                    self.request_frame();
                    return LRESULT(0);
                }
                let hit = self.hit_item(x, y);
                trace(format!("LDOWN logical=({x:.1},{y:.1}) hit={hit:?}"));
                if let Some(i) = hit {
                    self.dock.pressed = Some(i);
                    self.dock.drag = Some(DragState {
                        index: i,
                        start_x: x,
                        start_y: y,
                        active: false,
                    });
                    SetCapture(self.dock_hwnd);
                    self.request_frame();
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let drag = self.dock.drag.take();
                self.dock.pressed = None;
                let _ = ReleaseCapture();
                trace(format!("LUP drag={:?}", drag.map(|d| (d.index, d.active))));
                if let Some(d) = drag {
                    if d.active {
                        self.persist();
                        self.apply_layout();
                    } else {
                        self.activate_entry(d.index);
                    }
                }
                self.request_frame();
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                trace("RBUTTONUP");
                let s = self.dock.dpi_scale.max(0.5);
                let (x, y) = lparam_xy(lp);
                let (x, y) = (x as f32 / s, y as f32 / s);
                if self.config.auto_hide && self.dock.reveal < 0.9 {
                    self.dock.inside = true;
                    self.request_frame();
                    return LRESULT(0);
                }
                let hit = self.hit_item(x, y);
                self.show_dock_menu(hit);
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                self.dock.pressed = None;
                if let Some(d) = self.dock.drag {
                    if d.active {
                        self.dock.drag = None;
                        self.persist();
                    } else {
                        self.dock.drag = None;
                    }
                }
                self.request_frame();
                LRESULT(0)
            }
            WM_DROPFILES => {
                self.handle_drop(wp);
                LRESULT(0)
            }
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
                self.on_display_changed();
                LRESULT(0)
            }
            WM_CLOSE => {
                self.quit();
                LRESULT(0)
            }
            WM_DESTROY => LRESULT(0),
            WM_ERASEBKGND => LRESULT(1),
            _ => DefWindowProcW(self.dock_hwnd, msg, wp, lp),
        }
    }

    unsafe fn on_settings_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        let hwnd = self.settings.hwnd;
        if hwnd.0.is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let s = self.settings.dpi.max(0.5);
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                self.settings.present(hdc);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                self.track_mouse_leave_on(hwnd);
                let (x, y) = lparam_xy(lp);
                let (lx, ly) = (x as f32 / s, y as f32 / s);
                if self
                    .settings
                    .color_modal
                    .as_ref()
                    .map(|m| m.drag.is_some())
                    .unwrap_or(false)
                {
                    if GetCapture() == hwnd {
                        self.color_drag_to(lx, ly);
                        return LRESULT(0);
                    }
                    if let Some(m) = self.settings.color_modal.as_mut() {
                        m.drag = None;
                    }
                }
                if self.scroll_drag.is_some() {
                    if GetCapture() == hwnd {
                        self.apply_scroll_drag(ly);
                        return LRESULT(0);
                    }
                    self.scroll_drag = None;
                }
                // Glisser-déposer d'une ligne de l'onglet Applications : la ligne survolée
                // prend la place de la ligne tirée (réordonnancement en direct).
                if let Some(drag) = self.app_drag {
                    if GetCapture() == hwnd {
                        if (ly - drag.start_y).abs() > 2.0 {
                            if let Some(d) = self.app_drag.as_mut() {
                                d.active = true;
                            }
                        }
                        let independent = !self.config.shared_apps;
                        let list_y = settings::app_list_y(independent);
                        let local = ((ly - list_y) / settings::APP_ROW_H)
                            .floor()
                            .clamp(0.0, (settings::APP_VISIBLE - 1) as f32)
                            as usize;
                        let len = self.app_list_scope_total();
                        if len > 0 {
                            let target = (self.settings.app_scroll + local).min(len - 1);
                            let cur = self.app_drag.map(|d| d.index).unwrap_or(0).min(len - 1);
                            if target != cur {
                                let dev = self.edit_apps_device();
                                let mut c = cur;
                                let mut moved = false;
                                while c < target {
                                    if self.swap_apps_in_scope(&dev, c, c + 1) {
                                        moved = true;
                                    }
                                    c += 1;
                                }
                                while c > target {
                                    if self.swap_apps_in_scope(&dev, c, c - 1) {
                                        moved = true;
                                    }
                                    c -= 1;
                                }
                                if moved {
                                    if let Some(d) = self.app_drag.as_mut() {
                                        d.index = c;
                                        d.active = true;
                                    }
                                    self.apply_layout();
                                    self.settings.hover = Hit::None;
                                    self.render_settings();
                                }
                            }
                        }
                        return LRESULT(0);
                    }
                    self.app_drag = None;
                }
                if let Some(i) = self.settings.active_slider {
                    if GetCapture() == hwnd {
                        let ctx = self.settings_ctx();
                        let v = settings::slider_x_to_value_ctx(i, lx, &self.config, &ctx);
                        let device = self.slider_scope_device(i);
                        settings::set_slider_ctx(&mut self.config, i, v, &device, &ctx);
                        self.apply_live();
                        return LRESULT(0);
                    }
                }
                let hit = self.settings_hit(lx, ly);
                if hit != self.settings.hover {
                    self.settings.hover = hit;
                    self.render_settings();
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                if self.settings.active_slider.is_none() && self.settings.hover != Hit::None {
                    self.settings.hover = Hit::None;
                    self.render_settings();
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_xy(lp);
                let (lx, ly) = (x as f32 / s, y as f32 / s);

                // -1) Sélecteur de couleur intégré (au-dessus de tout).
                if self.settings.color_modal.is_some() {
                    let hit = settings::hit_test_color_modal(lx, ly);
                    match hit {
                        Hit::ColorCancel => self.cancel_color_modal(),
                        Hit::ColorOk => self.confirm_color_modal(),
                        Hit::ColorSV | Hit::ColorHue => {
                            if let Some(cm) = self.settings.color_modal.as_mut() {
                                cm.drag = Some(if hit == Hit::ColorSV { 0 } else { 1 });
                            }
                            SetCapture(hwnd);
                            self.color_drag_to(lx, ly);
                        }
                        Hit::ColorPreset(i) => {
                            if let Some(c) = settings::COLOR_PRESETS.get(i).copied() {
                                if let Some(cm) = self.settings.color_modal.as_mut() {
                                    let (h, s, v) = settings::rgb_to_hsv(c);
                                    cm.h = h;
                                    cm.s = s;
                                    cm.v = v;
                                }
                                self.update_color_live();
                            }
                        }
                        _ => {}
                    }
                    return LRESULT(0);
                }

                // 0) Boîte « Ajouter une application » (suggestions + recherche) : modale.
                if self.settings.add_modal.is_some() {
                    let n = self.suggestion_view.len();
                    let hit = {
                        let am = self.settings.add_modal.as_ref().unwrap();
                        if settings::hit_add_scrollbar(am, n, lx, ly) {
                            Hit::AddScrollbar
                        } else {
                            settings::hit_test_add_modal(am, n, lx, ly)
                        }
                    };
                    match hit {
                        Hit::AddScrollbar => {
                            self.settings.hover = Hit::None;
                            self.begin_scroll_drag(0, ly);
                        }
                        Hit::ModalAddRow(i) => self.add_suggestion(i),
                        Hit::ModalAddBrowse => {
                            self.settings.add_modal = None;
                            self.settings.hover = Hit::None;
                            self.add_app_dialog();
                        }
                        Hit::ModalAddClose => {
                            self.settings.add_modal = None;
                            self.settings.hover = Hit::None;
                            self.render_settings();
                        }
                        _ => {}
                    }
                    return LRESULT(0);
                }

                // 1) Boîte de dialogue de choix (sauvegarde / import) : modale.
                if let Some(modal) = self.settings.modal {
                    let hit = settings::hit_test_modal(&modal, lx, ly);
                    let choice = match hit {
                        Hit::ModalStyle => Some(settings::Choice::Style),
                        Hit::ModalApps => Some(settings::Choice::Apps),
                        Hit::ModalAll => Some(settings::Choice::All),
                        Hit::ModalCancel => Some(settings::Choice::Cancel),
                        _ => None,
                    };
                    if let Some(c) = choice {
                        self.handle_modal_choice(c);
                    }
                    return LRESULT(0);
                }

                // 1 bis) Boîte « Modifier l'application / le groupe » : modale.
                if self.settings.edit_modal.is_some() {
                    let hit = settings::hit_test_edit_modal(
                        self.settings.edit_modal.as_ref().unwrap(),
                        lx,
                        ly,
                    );
                    let lang = self.config.language;
                    match hit {
                        Hit::EditField(f) => {
                            if let Some(em) = self.settings.edit_modal.as_mut() {
                                if em.fields().contains(&f) {
                                    em.focus = f;
                                }
                            }
                        }
                        Hit::EditBrowsePath => {
                            self.modal_depth += 1;
                            let picked = platform::pick_app(hwnd, lang);
                            self.modal_depth -= 1;
                            if let Some(p) = picked {
                                if let Some(em) = self.settings.edit_modal.as_mut() {
                                    em.path = p;
                                }
                            }
                        }
                        Hit::EditBrowseIcon => {
                            self.modal_depth += 1;
                            let picked = platform::pick_icon(hwnd, lang);
                            self.modal_depth -= 1;
                            if let Some(p) = picked {
                                if let Some(em) = self.settings.edit_modal.as_mut() {
                                    em.icon = p;
                                }
                            }
                        }
                        Hit::EditAddChild => self.open_add_modal(),
                        Hit::EditBrowseChild => self.add_app_dialog(),
                        Hit::EditChildIcon(gi) => {
                            // Utilise l'icône de cette application du groupe comme icône du groupe.
                            if let Some(em) = self.settings.edit_modal.as_mut() {
                                if let Some(child) = em.children.get(gi) {
                                    let src = child
                                        .icon
                                        .clone()
                                        .filter(|s| !s.trim().is_empty())
                                        .unwrap_or_else(|| child.path.clone());
                                    if !src.trim().is_empty() {
                                        em.icon = src;
                                        em.focus = 2;
                                    }
                                }
                            }
                        }
                        Hit::EditChildRemove(gi) => {
                            if let Some(em) = self.settings.edit_modal.as_mut() {
                                if gi < em.children.len() {
                                    em.children.remove(gi);
                                }
                            }
                            self.refresh_edit_child_icons();
                        }
                        Hit::EditSave => self.save_edit_modal(),
                        Hit::EditCancel => {
                            self.settings.edit_modal = None;
                            self.settings.hover = Hit::None;
                        }
                        _ => {}
                    }
                    if self.settings.edit_modal.is_some() {
                        self.render_settings();
                    }
                    return LRESULT(0);
                }

                // 2) Menu déroulant de langue ouvert : le clic est consommé par le menu.
                if self.settings.lang_open {
                    let hit = settings::hit_test_lang_dropdown(lx, ly);
                    self.settings.lang_open = false;
                    self.settings.hover = Hit::None;
                    if let Hit::LangOption(i) = hit {
                        let new_lang = if i == 0 { Language::Fr } else { Language::En };
                        if self.config.language != new_lang {
                            self.config.language = new_lang;
                            self.settings.clear_status();
                            self.persist();
                            self.set_settings_title();
                            self.apply_live();
                        } else {
                            self.render_settings();
                        }
                    } else {
                        self.render_settings();
                    }
                    return LRESULT(0);
                }

                // Barre de défilement de la liste Applications (cliquable et glissable).
                if self.settings.tab == settings::Tab::Applications && self.app_scrollbar_hit(lx, ly) {
                    self.settings.hover = Hit::None;
                    self.begin_scroll_drag(1, ly);
                    return LRESULT(0);
                }
                let hit = settings::hit_test_screens(
                    self.settings.tab,
                    &self.config,
                    self.settings.app_scroll,
                    self.monitors.len(),
                    !self.config.shared_apps,
                    lx,
                    ly,
                );
                // Un clic ailleurs qu'enregistre le raccourci annule l'enregistrement.
                if self.settings.hotkey_capture && hit != Hit::HotkeyField {
                    self.cancel_hotkey_capture();
                }
                match hit {
                    Hit::Tab(i) => {
                        if let Some(t) = settings::Tab::ALL.get(i) {
                            if self.settings.active_slider.take().is_some() {
                                let _ = ReleaseCapture();
                                self.config.sanitize();
                                self.persist();
                            }
                            self.settings.tab = *t;
                            self.settings.hover = Hit::None;
                            self.render_settings();
                        }
                    }
                    Hit::AppEdit(i) => {
                        let dev = self.edit_apps_device();
                        let is_special = self
                            .config
                            .item_scoped(&dev, i)
                            .map(|it| it.separator || it.clock || it.start_menu)
                            .unwrap_or(false);
                        if !is_special {
                            self.open_app_edit_modal(i);
                        }
                    }
                    Hit::AppRemove(i) => self.confirm_and_remove_app(i),
                    Hit::AppDrag(i) => {
                        if i < self.app_list_scope_total() {
                            self.app_drag = Some(AppDragState {
                                index: i,
                                start_y: ly,
                                active: false,
                            });
                            SetCapture(hwnd);
                        }
                    }
                    Hit::AddAppOpen => self.open_add_modal(),
                    Hit::AddAppBrowse => {
                        self.add_app_dialog();
                    }
                    Hit::AddAppFolder => self.add_folder_dialog(),
                    Hit::AddSeparator => self.add_separator(),
                    Hit::AddStartMenu => self.add_start_menu(),
                    Hit::AddClock => self.add_clock(),
                    Hit::AddGroup => self.open_new_group_modal(),
                    Hit::Theme(i) => {
                        if let Some(t) = Theme::ALL.get(i) {
                            self.config.theme = *t;
                            self.persist();
                            self.apply_live();
                        }
                    }
                    Hit::CustomMode(i) => {
                        self.config.custom_gradient = i == 1;
                        self.config.theme = Theme::Custom;
                        self.persist();
                        self.apply_live();
                    }
                    Hit::CustomColor => {
                        self.open_color_modal(settings::ColorTarget::CustomBg);
                    }
                    Hit::CustomColor2 => {
                        self.open_color_modal(settings::ColorTarget::CustomBg2);
                    }
                    Hit::PlateColor => {
                        self.open_color_modal(settings::ColorTarget::Plate);
                    }
                    Hit::ScreenPick(i) => {
                        // Dans l'onglet Icône, les chips choisissent l'écran réglé pour les
                        // icônes (`icon_screen`), sans toucher à l'écran de Position / Style.
                        if self.settings.tab == settings::Tab::Icon {
                            self.select_icon_screen(i);
                        } else {
                            self.select_edit_screen(i);
                        }
                    }
                    Hit::ScreenCheck(i) => self.toggle_screen_enabled(i),
                    Hit::Slider(i) => {
                        self.settings.active_slider = Some(i);
                        SetCapture(hwnd);
                        let ctx = self.settings_ctx();
                        let v = settings::slider_x_to_value_ctx(i, lx, &self.config, &ctx);
                        let device = self.slider_scope_device(i);
                        settings::set_slider_ctx(&mut self.config, i, v, &device, &ctx);
                        self.apply_live();
                    }
                    Hit::Toggle(i) => {
                        // 0 = Démarrer avec Windows, 1 = Dock uniquement lanceur,
                        // 2 = Nom au survol, 3 = Nom dans les dossiers,
                        // 4 = Verrouiller les icônes, 5 = Masquer automatiquement.
                        match i {
                            0 => {
                                self.config.start_on_login = !self.config.start_on_login;
                                platform::set_autostart(self.config.start_on_login);
                            }
                            1 => self.config.launcher_only = !self.config.launcher_only,
                            2 => self.config.show_labels = !self.config.show_labels,
                            3 => self.config.group_labels = !self.config.group_labels,
                            4 => self.config.lock_items = !self.config.lock_items,
                            _ => self.config.auto_hide = !self.config.auto_hide,
                        }
                        self.persist();
                        self.apply_live();
                    }
                    Hit::IconOpt(i) => {
                        // 0 = fond derrière les icônes, 1 = agrandir le dock au survol
                        if i == 0 {
                            self.config.icon_plates = !self.config.icon_plates;
                        } else {
                            self.config.expand_dock = !self.config.expand_dock;
                        }
                        self.persist();
                        self.apply_live();
                    }
                    Hit::IndicatorStyle(i) => {
                        // 0 = aucun (défaut), 1 = rond, 2 = barre (trait).
                        self.config.indicator_style = match i {
                            1 => IndicatorStyle::Dot,
                            2 => IndicatorStyle::Bar,
                            _ => IndicatorStyle::None,
                        };
                        self.persist();
                        self.apply_live();
                    }
                    Hit::IndicatorSide(i) => {
                        // 0 = vers le bord de l'écran, 1 = vers l'intérieur (défaut).
                        self.config.indicator_side = if i == 0 {
                            IndicatorSide::Edge
                        } else {
                            IndicatorSide::Inner
                        };
                        self.persist();
                        self.apply_live();
                    }
                    Hit::LevelTop => {
                        self.config.dock_level = DockLevel::Top;
                        self.persist();
                        self.apply_live();
                    }
                    Hit::LevelBottom => {
                        self.config.dock_level = DockLevel::Bottom;
                        self.persist();
                        self.apply_live();
                    }
                    Hit::AppsShared => self.enable_shared_apps(),
                    Hit::AppsIndependent => self.enable_independent_apps(),
                    Hit::IconsShared => self.enable_shared_icons(),
                    Hit::IconsIndependent => self.enable_independent_icons(),
                    Hit::AutoHideFull => {
                        self.config.auto_hide_full = !self.config.auto_hide_full;
                        if !self.config.auto_hide_full {
                            self.cancel_hotkey_capture();
                        }
                        self.persist();
                        self.apply_live();
                    }
                    Hit::HotkeyField => self.begin_hotkey_capture(),
                    Hit::PosBottom | Hit::PosTop | Hit::PosLeft | Hit::PosRight => {
                        // La position s'applique uniquement à l'écran en cours de réglage.
                        let edge = match hit {
                            Hit::PosTop => DockPosition::Top,
                            Hit::PosLeft => DockPosition::Left,
                            Hit::PosRight => DockPosition::Right,
                            _ => DockPosition::Bottom,
                        };
                        let device = self.edit_screen_device();
                        self.config.ensure_screen(&device).position = edge;
                        self.persist();
                        self.apply_live();
                    }
                    Hit::LangCombo => {
                        self.settings.lang_open = true;
                        self.settings.hover = Hit::None;
                        self.render_settings();
                    }
                    Hit::SaveConf => {
                        self.pending_import = None;
                        self.settings.hover = Hit::None;
                        self.settings.modal = Some(settings::ChoiceModal {
                            kind: settings::ModalKind::Save,
                            has_style: true,
                            has_items: true,
                        });
                        self.render_settings();
                    }
                    Hit::ImportConf => self.import_config(),
                    Hit::Reset => {
                        self.reset_settings();
                    }
                    Hit::OpenConfigDir => {
                        let dir = self.data_dir.to_string_lossy().to_string();
                        platform::reveal_in_explorer(&dir);
                    }
                    Hit::CheckUpdate => self.start_update_check(true),
                    Hit::InstallUpdate => self.install_available_update(),
                    Hit::OpenGitHub => platform::open_url(update::GITHUB_REPO),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if let Some(d) = self.app_drag.take() {
                    let _ = ReleaseCapture();
                    if d.active {
                        self.config.sanitize();
                        self.persist();
                        self.apply_layout();
                        self.settings.hover = Hit::AppDrag(d.index);
                    }
                    self.render_settings();
                    return LRESULT(0);
                }
                if let Some(m) = self.settings.color_modal.as_mut() {
                    if m.drag.take().is_some() {
                        let _ = ReleaseCapture();
                    }
                }
                if self.scroll_drag.take().is_some() {
                    let _ = ReleaseCapture();
                }
                if self.settings.active_slider.take().is_some() {
                    let _ = ReleaseCapture();
                    self.config.sanitize();
                    self.persist();
                    self.apply_live();
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                if let Some(d) = self.app_drag.take() {
                    if d.active {
                        self.config.sanitize();
                        self.persist();
                    }
                    self.render_settings();
                }
                if let Some(m) = self.settings.color_modal.as_mut() {
                    m.drag = None;
                }
                self.scroll_drag = None;
                if self.settings.active_slider.take().is_some() {
                    self.persist();
                    self.render_settings();
                }
                LRESULT(0)
            }
            WM_KILLFOCUS => {
                if self.settings.hotkey_capture {
                    self.cancel_hotkey_capture();
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) as u16) as i16 as i32;
                if delta != 0 {
                    let step: i32 = if delta > 0 { -1 } else { 1 };
                    if let Some(am) = self.settings.add_modal.as_mut() {
                        let n = self.suggestion_view.len();
                        let max = n.saturating_sub(settings::ADD_MODAL_VISIBLE) as i32;
                        let new_scroll = (am.scroll as i32 + step).clamp(0, max) as usize;
                        if new_scroll != am.scroll {
                            am.scroll = new_scroll;
                            self.settings.hover = Hit::None;
                            self.render_settings();
                        }
                    } else if let Some(em) = self.settings.edit_modal.as_mut() {
                        // Défilement de la liste des applications d'un groupe.
                        if em.is_group() {
                            let n = em.children.len();
                            let max =
                                n.saturating_sub(settings::EDIT_MODAL_VISIBLE_CHILDREN) as i32;
                            let new_scroll = (em.child_scroll as i32 + step).clamp(0, max) as usize;
                            if new_scroll != em.child_scroll {
                                em.child_scroll = new_scroll;
                                self.settings.hover = Hit::None;
                                self.render_settings();
                            }
                        }
                    } else if self.settings.modal.is_none()
                        && !self.settings.lang_open
                        && self.settings.tab == settings::Tab::Applications
                    {
                        let dev = self.edit_apps_device();
                        let total = self.config.items_ref(&dev).len();
                        let max = total.saturating_sub(settings::APP_VISIBLE) as i32;
                        let new_scroll = (self.settings.app_scroll as i32 + step).clamp(0, max) as usize;
                        if new_scroll != self.settings.app_scroll {
                            self.settings.app_scroll = new_scroll;
                            self.settings.hover = Hit::None;
                            self.render_settings();
                        }
                    }
                }
                LRESULT(0)
            }
            WM_CHAR => {
                // Le sélecteur de couleur ne prend pas de saisie texte.
                if self.settings.color_modal.is_some() {
                    return LRESULT(0);
                }
                // Recherche dans la boîte « Ajouter une application » (toujours prioritaire).
                if self.settings.add_modal.is_some() {
                    let code = wp.0 as u32;
                    if let Some(c) = char::from_u32(code) {
                        if !c.is_control() {
                            if let Some(am) = self.settings.add_modal.as_mut() {
                                if am.search.chars().count() < 120 {
                                    am.search.push(c);
                                    am.scroll = 0;
                                }
                            }
                            self.render_settings();
                        }
                    }
                    return LRESULT(0);
                }
                // Saisie clavier dans les champs de la boîte « Modifier ».
                if self.settings.edit_modal.is_some()
                    && self.settings.add_modal.is_none()
                    && self.settings.modal.is_none()
                {
                    let code = wp.0 as u32;
                    if let Some(c) = char::from_u32(code) {
                        if !c.is_control() {
                            if let Some(em) = self.settings.edit_modal.as_mut() {
                                let f = em.focus;
                                let s = em.field_text_mut(f);
                                if s.chars().count() < 512 {
                                    s.push(c);
                                }
                            }
                            self.render_settings();
                        }
                    }
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_KEYDOWN => {
                // Enregistrement du raccourci d'affichage : les touches sont normalement
                // avalées par le crochet clavier global ; Échap annule par sécurité.
                if self.settings.hotkey_capture {
                    if wp.0 as u16 == VK_ESCAPE.0 {
                        self.cancel_hotkey_capture();
                    }
                    return LRESULT(0);
                }
                // Sélecteur de couleur : Échap annule, Entrée valide.
                if self.settings.color_modal.is_some() {
                    let vk = wp.0 as u16;
                    if vk == VK_ESCAPE.0 {
                        self.cancel_color_modal();
                    } else if vk == VK_RETURN.0 {
                        self.confirm_color_modal();
                    }
                    return LRESULT(0);
                }
                // Boîte « Ajouter une application » : Retour arrière, flèches, Ctrl+V.
                // (Échap est traité plus bas : il ferme la modale.)
                if self.settings.add_modal.is_some() {
                    let vk = wp.0 as u16;
                    const VK_BACKSPACE: u16 = 0x08;
                    const VK_KEY_V: u16 = 0x56;
                    if vk == VK_BACKSPACE {
                        if let Some(am) = self.settings.add_modal.as_mut() {
                            am.search.pop();
                            am.scroll = 0;
                        }
                        self.render_settings();
                        return LRESULT(0);
                    }
                    if vk == 0x26 || vk == 0x28 {
                        let step: i32 = if vk == 0x26 { -1 } else { 1 };
                        let n = self.suggestion_view.len();
                        let max = n.saturating_sub(settings::ADD_MODAL_VISIBLE) as i32;
                        if let Some(am) = self.settings.add_modal.as_mut() {
                            let ns = (am.scroll as i32 + step).clamp(0, max) as usize;
                            if ns != am.scroll {
                                am.scroll = ns;
                                self.settings.hover = Hit::None;
                                self.render_settings();
                            }
                        }
                        return LRESULT(0);
                    }
                    if vk == VK_KEY_V {
                        let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                        if ctrl_down {
                            if let Some(txt) = platform::clipboard_text() {
                                let clean: String = txt
                                    .chars()
                                    .filter(|c| !c.is_control())
                                    .collect::<String>()
                                    .chars()
                                    .take(120)
                                    .collect();
                                if let Some(am) = self.settings.add_modal.as_mut() {
                                    for c in clean.chars() {
                                        if am.search.chars().count() >= 120 {
                                            break;
                                        }
                                        am.search.push(c);
                                    }
                                    am.scroll = 0;
                                }
                                self.render_settings();
                            }
                            return LRESULT(0);
                        }
                    }
                }
                // Boîte « Modifier l'application / le groupe » : clavier (Échap, Retour
                // arrière, Tab, Entrée, Ctrl+V).
                if self.settings.edit_modal.is_some()
                    && self.settings.add_modal.is_none()
                    && self.settings.modal.is_none()
                {
                    let vk = wp.0 as u16;
                    const VK_BACKSPACE: u16 = 0x08;
                    const VK_TABKEY: u16 = 0x09;
                    const VK_ENTER: u16 = 0x0D;
                    const VK_KEY_V: u16 = 0x56;
                    if vk == VK_ESCAPE.0 {
                        self.settings.edit_modal = None;
                        self.settings.hover = Hit::None;
                        self.render_settings();
                        return LRESULT(0);
                    }
                    if vk == VK_BACKSPACE {
                        if let Some(em) = self.settings.edit_modal.as_mut() {
                            let f = em.focus;
                            em.field_text_mut(f).pop();
                        }
                        self.render_settings();
                        return LRESULT(0);
                    }
                    if vk == VK_TABKEY {
                        if let Some(em) = self.settings.edit_modal.as_mut() {
                            let fields = em.fields();
                            let pos = fields.iter().position(|f| *f == em.focus).unwrap_or(0);
                            em.focus = fields[(pos + 1) % fields.len()];
                        }
                        self.render_settings();
                        return LRESULT(0);
                    }
                    if vk == VK_ENTER {
                        self.save_edit_modal();
                        return LRESULT(0);
                    }
                    if vk == VK_KEY_V {
                        let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                        if ctrl_down {
                            if let Some(txt) = platform::clipboard_text() {
                                let clean: String =
                                    txt.chars().filter(|c| !c.is_control()).collect();
                                if let Some(em) = self.settings.edit_modal.as_mut() {
                                    let f = em.focus;
                                    let s = em.field_text_mut(f);
                                    for c in clean.chars() {
                                        if s.chars().count() >= 512 {
                                            break;
                                        }
                                        s.push(c);
                                    }
                                }
                                self.render_settings();
                            }
                            return LRESULT(0);
                        }
                    }
                }
                if wp.0 == VK_ESCAPE.0 as usize {
                    if self.settings.add_modal.is_some() {
                        self.settings.add_modal = None;
                        self.settings.hover = Hit::None;
                        self.render_settings();
                    } else if self.settings.modal.is_some() {
                        self.handle_modal_choice(settings::Choice::Cancel);
                    } else if self.settings.lang_open {
                        self.settings.lang_open = false;
                        self.settings.hover = Hit::None;
                        self.render_settings();
                    } else {
                        self.close_settings();
                    }
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_CLOSE => {
                self.close_settings();
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    fn track_mouse_leave(&self) {
        self.track_mouse_leave_on(self.dock_hwnd);
    }

    fn track_mouse_leave_on(&self, hwnd: HWND) {
        if hwnd.0.is_null() {
            return;
        }
        unsafe {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
        }
    }

    fn hit_item(&self, x: f32, y: f32) -> Option<usize> {
        if self.dock.reveal < 0.9 || !self.dock.point_in_dock(x, y) {
            return None;
        }
        let (a, _u) = self.dock.to_au(x, y);
        let max = self.dock.entries.len().max(1);
        dock::slot_at(&self.dock.slots, a, self.dock.geo.spacing).filter(|i| *i < max)
    }

    // -----------------------------------------------------------------------
    // Drag & drop de fichiers
    // -----------------------------------------------------------------------

    unsafe fn handle_drop(&mut self, wp: WPARAM) {
        let hdrop = HDROP(wp.0 as *mut core::ffi::c_void);
        let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
        let mut pt = POINT::default();
        let _ = DragQueryPoint(hdrop, &mut pt);
        let s = self.dock.dpi_scale.max(0.5);
        let dev = self.cur_device();
        let (lx, ly) = (pt.x as f32 / s, pt.y as f32 / s);
        let (a, _u) = self.dock.to_au(lx, ly);
        // index d'insertion : première icône dont le centre dépasse le curseur (le long de l'axe)
        let mut insert = self.config.items_ref(&dev).len();
        for (i, sl) in self.dock.slots.iter().enumerate() {
            if a < sl.center_x {
                insert = i;
                break;
            }
        }
        // Dépôt sur l'icône de la Corbeille : on envoie les éléments à la Corbeille au lieu
        // de les ajouter au dock.
        let on_recycle = if self.dock.point_in_dock(lx, ly) {
            dock::slot_at(&self.dock.slots, a, self.dock.geo.spacing)
                .filter(|i| *i < self.dock.entries.len())
                .and_then(|i| self.config.item_scoped(&dev, i))
                .map(|it| platform::is_recycle_bin_path(&it.path))
                .unwrap_or(false)
        } else {
            false
        };
        let mut paths: Vec<String> = Vec::new();
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; len + 1];
            let got = DragQueryFileW(hdrop, i, Some(&mut buf)) as usize;
            if got > 0 {
                paths.push(from_wide(&buf[..got]));
            }
        }
        DragFinish(hdrop);
        if on_recycle {
            if platform::recycle_paths(self.dock_hwnd, &paths) {
                let has = platform::recycle_bin_has_items();
                if has != self.recycle_full {
                    self.recycle_full = has;
                    self.refresh_recycle_bin_icons();
                }
            }
            return;
        }
        for (k, p) in paths.iter().enumerate() {
            let at = (insert + k).min(self.config.items_ref(&dev).len());
            self.add_item_from_path(&dev, p, Some(at), true);
        }
    }

    // -----------------------------------------------------------------------
    // Menus
    // -----------------------------------------------------------------------

    unsafe fn run_menu(&mut self, menu: HMENU) -> u32 {
        let pt = platform::cursor_pos();
        let _ = SetForegroundWindow(self.dock_hwnd);
        self.modal_depth += 1;
        let res = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            self.dock_hwnd,
            None,
        );
        self.modal_depth -= 1;
        let _ = PostMessageW(self.dock_hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        // Le menu a pu faire passer le dock devant : on réapplique le niveau choisi.
        self.enforce_dock_zorder_now();
        res.0 as u32
    }

    /// Réapplique le niveau du dock courant (arrière plan ou premier plan).
    fn enforce_dock_zorder_now(&self) {
        if self.dock_hwnd.0.is_null() || !self.dock.visible {
            return;
        }
        let after = self.dock_insert_after();
        unsafe {
            let _ = SetWindowPos(
                self.dock_hwnd,
                after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    /// Réapplique le niveau de tous les docks (le dock reste derrière les fenêtres
    /// en mode « À l'arrière plan », même après un clic ou un menu).
    fn enforce_all_docks_zorder(&mut self) {
        let n = self.dock_count();
        for i in 0..n {
            self.with_dock(i, |app| app.enforce_dock_zorder_now());
        }
        // En niveau « Au premier plan », les paramètres restent au-dessus du dock.
        self.raise_settings_above_dock();
    }

    unsafe fn show_dock_menu(&mut self, hit: Option<usize>) {
        let Ok(menu) = CreatePopupMenu() else { return };
        let lang = self.config.language;
        let add_label = pick(lang, "Ajouter une application…", "Add an application…");
        let settings_label = pick(lang, "Paramètres", "Settings");
        let lock_label = pick(lang, "Verrouiller les icônes", "Lock icons");
        let quit_label = pick(lang, "Quitter RustDock", "Quit RustDock");
        let lock_flags = if self.config.lock_items {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        let dev = self.cur_device();
        let Some(item_idx) = hit.filter(|i| *i < self.config.items_ref(&dev).len()) else {
            menu_add(menu, MF_STRING, CMD_ADD, add_label);
            menu_add(menu, MF_STRING, CMD_SETTINGS, settings_label);
            menu_sep(menu);
            menu_add(menu, lock_flags, CMD_TOGGLE_LOCK, lock_label);
            menu_sep(menu);
            menu_add(menu, MF_STRING, CMD_QUIT, quit_label);
            let cmd = self.run_menu(menu);
            self.handle_menu_command(cmd, None);
            return;
        };

        // Menu réduit pour un séparateur : déplacement, retrait, ajout, réglages.
        let special = self.config.item_scoped(&dev, item_idx);
        let is_special = special
            .map(|it| it.separator || it.clock || it.start_menu)
            .unwrap_or(false);
        let is_start = special.map(|it| it.start_menu).unwrap_or(false);
        if is_special {
            if is_start {
                menu_add(
                    menu,
                    MF_STRING,
                    CMD_OPEN,
                    pick(lang, "Ouvrir le menu Démarrer", "Open the Start menu"),
                );
            }
            let move_left = pick(lang, "Déplacer à gauche", "Move left");
            let move_right = pick(lang, "Déplacer à droite", "Move right");
            if item_idx > 0 {
                menu_add(menu, MF_STRING, CMD_MOVE_LEFT, move_left);
            } else {
                menu_add(menu, MF_STRING | MF_GRAYED, CMD_MOVE_LEFT, move_left);
            }
            if item_idx + 1 < self.config.items_ref(&dev).len() {
                menu_add(menu, MF_STRING, CMD_MOVE_RIGHT, move_right);
            } else {
                menu_add(menu, MF_STRING | MF_GRAYED, CMD_MOVE_RIGHT, move_right);
            }
            menu_add(
                menu,
                MF_STRING,
                CMD_REMOVE,
                pick(lang, "Retirer du dock", "Remove from dock"),
            );
            menu_sep(menu);
            menu_add(menu, MF_STRING, CMD_ADD, add_label);
            menu_add(menu, MF_STRING, CMD_SETTINGS, settings_label);
            menu_sep(menu);
            menu_add(menu, lock_flags, CMD_TOGGLE_LOCK, lock_label);
            menu_sep(menu);
            menu_add(menu, MF_STRING, CMD_QUIT, quit_label);
            let cmd = self.run_menu(menu);
            self.handle_menu_command(cmd, Some(item_idx));
            return;
        }

        let entry = &self.dock.entries[item_idx];
        let is_url = entry.resolved.is_url;
        // Un groupe ou une application du Store (cible `shell:AppsFolder\…`) n'a pas de
        // fichier propre : pas d'« exécuter en tant qu'administrateur » ni d'« ouvrir
        // l'emplacement ».
        let is_shell = entry.resolved.target.to_lowercase().starts_with("shell:");
        let has_file = !is_url && !entry.is_group && !is_shell;
        let has_custom_icon = self
            .config
            .item_scoped(&dev, item_idx)
            .and_then(|it| it.icon.as_ref())
            .is_some();
        let move_left = pick(lang, "Déplacer à gauche", "Move left");
        let move_right = pick(lang, "Déplacer à droite", "Move right");
        menu_add(menu, MF_STRING, CMD_OPEN, pick(lang, "Ouvrir", "Open"));
        // En mode barre des tâches (option « lanceur uniquement » décochée), on peut
        // ouvrir une nouvelle instance depuis le menu contextuel.
        if !entry.is_group && !self.config.launcher_only {
            menu_add(
                menu,
                MF_STRING,
                CMD_NEW_INSTANCE,
                pick(lang, "Nouvelle instance", "New instance"),
            );
        }
        if has_file {
            menu_add(
                menu,
                MF_STRING,
                CMD_RUNAS,
                pick(lang, "Exécuter en tant qu'administrateur", "Run as administrator"),
            );
            menu_add(
                menu,
                MF_STRING,
                CMD_REVEAL,
                pick(lang, "Ouvrir l'emplacement", "Open file location"),
            );
        }
        menu_add(
            menu,
            MF_STRING,
            CMD_CHANGE_ICON,
            pick(lang, "Changer l'icône…", "Change icon…"),
        );
        if has_custom_icon {
            menu_add(
                menu,
                MF_STRING,
                CMD_DEFAULT_ICON,
                pick(lang, "Récupérer l'icône d'origine", "Restore original icon"),
            );
        }
        menu_sep(menu);
        if item_idx > 0 {
            menu_add(menu, MF_STRING, CMD_MOVE_LEFT, move_left);
        } else {
            menu_add(menu, MF_STRING | MF_GRAYED, CMD_MOVE_LEFT, move_left);
        }
        if item_idx + 1 < self.config.items_ref(&dev).len() {
            menu_add(menu, MF_STRING, CMD_MOVE_RIGHT, move_right);
        } else {
            menu_add(menu, MF_STRING | MF_GRAYED, CMD_MOVE_RIGHT, move_right);
        }
        menu_add(
            menu,
            MF_STRING,
            CMD_REMOVE,
            pick(lang, "Retirer du dock", "Remove from dock"),
        );
        menu_sep(menu);
        menu_add(menu, MF_STRING, CMD_ADD, add_label);
        menu_add(menu, MF_STRING, CMD_SETTINGS, settings_label);
        menu_sep(menu);
        menu_add(menu, MF_STRING, CMD_QUIT, quit_label);
        let _ = SetMenuDefaultItem(menu, CMD_OPEN as u32, 0);

        let cmd = self.run_menu(menu);
        self.handle_menu_command(cmd, Some(item_idx));
    }

    unsafe fn show_tray_menu(&mut self) {
        let Ok(menu) = CreatePopupMenu() else { return };
        let lang = self.config.language;
        let show_label = if self.dock.visible {
            pick(lang, "Masquer le dock", "Hide dock")
        } else {
            pick(lang, "Afficher le dock", "Show dock")
        };
        menu_add(menu, MF_STRING, CMD_TOGGLE_SHOW, show_label);
        menu_add(menu, MF_STRING, CMD_SETTINGS, pick(lang, "Paramètres", "Settings"));
        menu_add(
            menu,
            MF_STRING,
            CMD_UPDATE,
            pick(lang, "Mises à jour…", "Updates…"),
        );
        menu_add(
            menu,
            MF_STRING,
            CMD_ADD,
            pick(lang, "Ajouter une application…", "Add an application…"),
        );
        menu_sep(menu);
        let lock_flags = if self.config.lock_items {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        menu_add(
            menu,
            lock_flags,
            CMD_TOGGLE_LOCK,
            pick(lang, "Verrouiller les icônes", "Lock icons"),
        );
        menu_sep(menu);
        menu_add(menu, MF_STRING, CMD_QUIT, pick(lang, "Quitter RustDock", "Quit RustDock"));
        let cmd = self.run_menu(menu);
        self.handle_menu_command(cmd, None);
    }

    fn handle_menu_command(&mut self, cmd: u32, item: Option<usize>) {
        match cmd as usize {
            CMD_OPEN => {
                if let Some(i) = item {
                    self.activate_entry(i);
                }
            }
            CMD_NEW_INSTANCE => {
                if let Some(i) = item {
                    self.launch_entry(i);
                }
            }
            CMD_RUNAS => {
                if let Some(i) = item {
                    self.run_as_admin(i);
                }
            }
            CMD_UPDATE => {
                self.open_settings_about();
                self.start_update_check(true);
            }
            CMD_REVEAL => {
                if let Some(i) = item {
                    let dev = self.cur_device();
                    if let Some(it) = self.config.item_scoped(&dev, i) {
                        platform::reveal_in_explorer(&it.path);
                    }
                }
            }
            CMD_REMOVE => {
                if let Some(i) = item {
                    self.remove_item(i);
                }
            }
            CMD_MOVE_LEFT => {
                if let Some(i) = item {
                    if i > 0 {
                        self.move_item(i, i - 1);
                    }
                }
            }
            CMD_MOVE_RIGHT => {
                if let Some(i) = item {
                    let dev = self.cur_device();
                    if i + 1 < self.config.items_ref(&dev).len() {
                        self.move_item(i, i + 1);
                    }
                }
            }
            CMD_CHANGE_ICON => {
                if let Some(i) = item {
                    self.change_icon_dialog(i);
                }
            }
            CMD_DEFAULT_ICON => {
                if let Some(i) = item {
                    let dev = self.cur_device();
                    if let Some(it) = self.config.item_mut_scoped(&dev, i) {
                        it.icon = None;
                    }
                    self.reload_item_icon(i);
                }
            }
            CMD_ADD => self.add_app_dialog(),
            CMD_SETTINGS => self.open_settings(),
            CMD_QUIT => self.quit(),
            CMD_TOGGLE_SHOW => self.toggle_show(),
            CMD_TOGGLE_LOCK => {
                self.config.lock_items = !self.config.lock_items;
                self.persist();
                if self.settings.visible {
                    self.render_settings();
                }
                self.request_frame_all();
            }
            _ => {}
        }
    }

    fn quit(&mut self) {
        self.close_group_popup();
        self.persist();
        self.remove_tray();
        unsafe {
            if let Some(h) = self.settings_hwnd {
                if !h.0.is_null() {
                    let _ = DestroyWindow(h);
                }
            }
            if !self.dock_hwnd.0.is_null() {
                let _ = DestroyWindow(self.dock_hwnd);
            }
            for e in self.extra_docks.drain(..) {
                if !e.hwnd.0.is_null() {
                    let _ = DestroyWindow(e.hwnd);
                }
            }
            for e in self.parked_docks.drain(..) {
                if !e.hwnd.0.is_null() {
                    let _ = DestroyWindow(e.hwnd);
                }
            }
            PostQuitMessage(0);
        }
    }
}

fn trace(msg: impl AsRef<str>) {
    if std::env::var_os("RUSTDOCK_TRACE").is_some() {
        util::log(msg.as_ref());
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    let v = lp.0 as u32;
    let x = (v & 0xFFFF) as u16 as i16 as i32;
    let y = ((v >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

unsafe fn menu_add(menu: HMENU, flags: MENU_ITEM_FLAGS, id: usize, text: &str) {
    let w = wide(text);
    let _ = AppendMenuW(menu, flags, id, PCWSTR(w.as_ptr()));
}

unsafe fn menu_sep(menu: HMENU) {
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
}

/// Normalise un texte pour la recherche : minuscules et accents français retirés
/// (« Paramètres » → « parametres », « Outil Capture d'écran » → « outil capture d'ecran »).
fn fold_search(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        for lc in c.to_lowercase() {
            match lc {
                'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => out.push('a'),
                'ç' => out.push('c'),
                'é' | 'è' | 'ê' | 'ë' => out.push('e'),
                'î' | 'ï' | 'í' | 'ì' => out.push('i'),
                'ô' | 'ö' | 'ó' | 'ò' | 'õ' => out.push('o'),
                'ù' | 'û' | 'ü' | 'ú' => out.push('u'),
                'ÿ' | 'ý' => out.push('y'),
                'ñ' => out.push('n'),
                'œ' => {
                    out.push('o');
                    out.push('e');
                }
                'æ' => {
                    out.push('a');
                    out.push('e');
                }
                // Apostrophes typographiques : « Capture d’écran » se cherche avec '.
                '\u{2019}' | '\u{2018}' => out.push('\''),
                _ => out.push(lc),
            }
        }
    }
    out
}

/// Tronque un texte avec une ellipsis pour tenir dans `max_w` pixels.
fn fit_text_owned(r: &Renderer, bold: bool, size_px: f32, txt: &str, max_w: f32) -> String {
    if r.text_width(bold, size_px, txt) <= max_w {
        return txt.to_string();
    }
    let chars: Vec<char> = txt.chars().collect();
    for end in (0..chars.len()).rev() {
        let mut s: String = chars[..end].iter().collect();
        s.push('…');
        if r.text_width(bold, size_px, &s) <= max_w {
            return s;
        }
    }
    "…".to_string()
}

#[cfg(test)]
mod tests {
    use super::fold_search;

    #[test]
    fn search_folding_ignores_case_accents_and_apostrophes() {
        assert_eq!(fold_search("Paramètres"), "parametres");
        assert_eq!(fold_search("PARAMETRES"), "parametres");
        assert_eq!(fold_search("Outils Capture d’écran"), "outils capture d'ecran");
        assert_eq!(fold_search("Cœur"), "coeur");
        assert!(fold_search("C:\\Program Files\\Google\\Chrome").contains("chrome"));
    }
}





