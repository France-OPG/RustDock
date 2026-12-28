//! Configuration persistante de RustDock.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DockPosition {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

impl DockPosition {
    /// Dock vertical (icônes empilées le long d'un bord gauche / droit).
    pub fn is_vertical(self) -> bool {
        matches!(self, DockPosition::Left | DockPosition::Right)
    }
}

/// Style de l'indicateur d'application en cours sur le dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum IndicatorStyle {
    /// Aucun indicateur (valeur par défaut).
    #[default]
    None,
    /// Petit rond sous (ou de l'autre côté de) l'icône.
    Dot,
    /// Trait / barre arrondie le long de l'icône.
    Bar,
}

/// Côté des icônes où placer l'indicateur d'application en cours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum IndicatorSide {
    /// Vers le bord de l'écran (côté extérieur du dock).
    Edge,
    /// De l'autre côté des icônes, vers l'intérieur du dock : sous les icônes pour un
    /// dock en haut, au-dessus pour un dock en bas, à droite / à gauche pour un dock latéral.
    #[default]
    Inner,
}

/// Niveau d'affichage du dock (comme l'option « Level » de RocketDock).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DockLevel {
    /// Toujours au-dessus des autres fenêtres.
    Top,
    /// Derrière les fenêtres, sur le bureau (valeur par défaut).
    #[default]
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Sombre (#141414). Les anciens thèmes « aero » et « aurora » sont relus comme Sombre.
    #[default]
    #[serde(alias = "aero", alias = "aurora")]
    Dark,
    Light,
    Custom,
}

impl Theme {
    /// Ordre d'affichage : Sombre (défaut) en premier, Clair, Personnalisé.
    pub const ALL: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Theme::Dark => "Sombre",
            Theme::Light => "Clair",
            Theme::Custom => "Personnalisé",
        }
    }

    pub fn label_lang(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Theme::Dark, Language::En) => "Dark",
            (Theme::Light, Language::En) => "Light",
            (Theme::Custom, Language::En) => "Custom",
            _ => self.label(),
        }
    }
}

/// Rayon d'arrondi par défaut des coins du dock (px logiques).
pub const DEFAULT_CORNER_RADIUS: f32 = 17.0;
/// Rayon d'arrondi maximal réglable (px logiques).
pub const MAX_CORNER_RADIUS: f32 = 60.0;

fn default_custom_bg() -> String {
    "#2b2f3a".to_string()
}

fn default_custom_bg2() -> String {
    "#141414".to_string()
}

fn default_plate_color() -> String {
    "#1f2229".to_string()
}

/// Réglages indépendants d'un écran : affichage du dock, position et arrondi des 4 coins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenSetting {
    /// Nom de périphérique Windows, ex. `\\.\DISPLAY1`.
    pub device: String,
    /// Le dock est-il affiché sur cet écran ?
    pub enabled: bool,
    /// Bord de l'écran sur lequel poser le dock.
    pub position: DockPosition,
    /// Arrondi des coins (px logiques), dans l'ordre : haut gauche, haut droit,
    /// bas droit, bas gauche.
    pub radius_top_left: f32,
    pub radius_top_right: f32,
    pub radius_bottom_right: f32,
    pub radius_bottom_left: f32,
}

impl Default for ScreenSetting {
    fn default() -> Self {
        Self {
            device: String::new(),
            enabled: false,
            position: DockPosition::Bottom,
            radius_top_left: DEFAULT_CORNER_RADIUS,
            radius_top_right: DEFAULT_CORNER_RADIUS,
            radius_bottom_right: DEFAULT_CORNER_RADIUS,
            radius_bottom_left: DEFAULT_CORNER_RADIUS,
        }
    }
}

impl ScreenSetting {
    /// Coins dans l'ordre [haut gauche, haut droit, bas droit, bas gauche] (px logiques).
    pub fn radii(&self) -> [f32; 4] {
        [
            self.radius_top_left,
            self.radius_top_right,
            self.radius_bottom_right,
            self.radius_bottom_left,
        ]
    }

    pub fn radius(&self, i: usize) -> f32 {
        match i {
            0 => self.radius_top_left,
            1 => self.radius_top_right,
            2 => self.radius_bottom_right,
            _ => self.radius_bottom_left,
        }
    }

    pub fn set_radius(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, MAX_CORNER_RADIUS);
        match i {
            0 => self.radius_top_left = v,
            1 => self.radius_top_right = v,
            2 => self.radius_bottom_right = v,
            _ => self.radius_bottom_left = v,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Applications propres à un dock (mode « chaque écran a ses propres applications »).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ScreenApps {
    /// Nom de périphérique Windows, ex. `\\.\DISPLAY1`.
    pub device: String,
    /// Applications affichées sur le dock de cet écran, dans l'ordre.
    pub items: Vec<DockItem>,
}

/// Réglages d'icônes (taille, zoom, rayon du zoom, espacement) : communs à tous les
/// écrans ou propres à un écran selon `Config::shared_icons`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconSettings {
    /// Taille des icônes au repos, en pixels logiques.
    pub icon_size: f32,
    /// Facteur de zoom maximal sous le curseur.
    pub zoom: f32,
    /// Rayon d'influence du zoom, en multiples de la taille d'icône.
    pub zoom_radius: f32,
    /// Espace entre les icônes, en pixels logiques.
    pub spacing: f32,
}

impl Default for IconSettings {
    fn default() -> Self {
        Self {
            icon_size: 54.0,
            zoom: 1.85,
            zoom_radius: 2.5,
            spacing: 10.0,
        }
    }
}

impl IconSettings {
    pub fn sanitized(mut self) -> Self {
        self.icon_size = self.icon_size.clamp(28.0, 128.0);
        self.zoom = self.zoom.clamp(1.0, 3.0);
        self.zoom_radius = self.zoom_radius.clamp(1.0, 5.0);
        self.spacing = self.spacing.clamp(0.0, 40.0);
        self
    }

    /// Icône réellement utilisée sur un dock : réduite si le dock (`n_items` éléments)
    /// ne tient pas sur la largeur `work_w_logical`.
    pub fn effective_icon_size(&self, work_w_logical: f32, n_items: usize) -> f32 {
        let n = n_items.max(1) as f32;
        let available = work_w_logical - 2.0 * 12.0 - 2.0 * 14.0 - 2.0 * 28.0 - (n - 1.0) * self.spacing;
        (available / n).min(self.icon_size).max(20.0)
    }
}

/// Réglages d'icônes propres à un écran (mode « icônes différentes selon l'écran »).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenIcons {
    /// Nom de périphérique Windows, ex. `\\.\DISPLAY1`.
    pub device: String,
    pub icon_size: f32,
    pub zoom: f32,
    pub zoom_radius: f32,
    pub spacing: f32,
}

impl Default for ScreenIcons {
    fn default() -> Self {
        let d = IconSettings::default();
        Self {
            device: String::new(),
            icon_size: d.icon_size,
            zoom: d.zoom,
            zoom_radius: d.zoom_radius,
            spacing: d.spacing,
        }
    }
}

impl ScreenIcons {
    pub fn from_settings(device: &str, s: IconSettings) -> Self {
        Self {
            device: device.to_string(),
            icon_size: s.icon_size,
            zoom: s.zoom,
            zoom_radius: s.zoom_radius,
            spacing: s.spacing,
        }
    }

    pub fn settings(&self) -> IconSettings {
        IconSettings {
            icon_size: self.icon_size,
            zoom: self.zoom,
            zoom_radius: self.zoom_radius,
            spacing: self.spacing,
        }
    }

    fn sanitize(&mut self) {
        let s = self.settings().sanitized();
        self.icon_size = s.icon_size;
        self.zoom = s.zoom;
        self.zoom_radius = s.zoom_radius;
        self.spacing = s.spacing;
    }
}

// ---------------------------------------------------------------------------
// Raccourci clavier global (afficher / masquer le dock caché complètement)
// ---------------------------------------------------------------------------

pub const DEFAULT_SHOW_HOTKEY: &str = "win+alt";

pub const HK_CTRL: u8 = 1;
pub const HK_ALT: u8 = 2;
pub const HK_SHIFT: u8 = 4;
pub const HK_WIN: u8 = 8;

fn default_show_hotkey() -> String {
    DEFAULT_SHOW_HOTKEY.to_string()
}

/// Code virtuel Windows d'une touche parmi celles acceptées pour un raccourci.
pub fn hotkey_key_from_token(t: &str) -> Option<u16> {
    let t = t.trim().to_ascii_lowercase();
    let mut chars = t.chars();
    let first = chars.next()?;
    if chars.next().is_none() {
        if first.is_ascii_alphabetic() {
            return Some(first.to_ascii_uppercase() as u16); // VK_A..VK_Z (0x41..=0x5A)
        }
        if first.is_ascii_digit() {
            return Some(first as u16); // VK_0..VK_9 (0x30..=0x39)
        }
    }
    if let Some(rest) = t.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u16>() {
            if (1..=24).contains(&n) {
                return Some(0x70 + n - 1); // VK_F1..VK_F24
            }
        }
    }
    match t.as_str() {
        "space" | "espace" => Some(0x20),
        "tab" => Some(0x09),
        "left" | "gauche" => Some(0x25),
        "up" | "haut" => Some(0x26),
        "right" | "droite" => Some(0x27),
        "down" | "bas" => Some(0x28),
        "home" | "origine" | "orig" | "debut" => Some(0x24),
        "end" | "fin" => Some(0x23),
        "pageup" | "pgup" | "page_up" => Some(0x21),
        "pagedown" | "pgdn" | "page_down" => Some(0x22),
        "insert" | "inser" | "ins" | "inser." => Some(0x2D),
        "delete" | "del" | "suppr" | "suppr." => Some(0x2E),
        _ => None,
    }
}

/// Jeton canonique (pour `config.json`) d'une touche non modificatrice.
pub fn hotkey_key_token(vk: u16) -> Option<String> {
    match vk {
        0x41..=0x5A => Some(((vk as u8) as char).to_ascii_lowercase().to_string()),
        0x30..=0x39 => Some(((vk as u8) as char).to_string()),
        0x70..=0x87 => Some(format!("f{}", vk - 0x70 + 1)),
        0x20 => Some("space".to_string()),
        0x09 => Some("tab".to_string()),
        0x25 => Some("left".to_string()),
        0x26 => Some("up".to_string()),
        0x27 => Some("right".to_string()),
        0x28 => Some("down".to_string()),
        0x24 => Some("home".to_string()),
        0x23 => Some("end".to_string()),
        0x21 => Some("pageup".to_string()),
        0x22 => Some("pagedown".to_string()),
        0x2D => Some("insert".to_string()),
        0x2E => Some("delete".to_string()),
        _ => None,
    }
}

/// Libellé lisible d'une touche non modificatrice (« D », « F9 », « Espace »…).
pub fn hotkey_key_label(vk: u16, lang: Language) -> Option<String> {
    let pick = crate::util::pick;
    match vk {
        0x41..=0x5A => Some(((vk as u8) as char).to_string()),
        0x30..=0x39 => Some(((vk as u8) as char).to_string()),
        0x70..=0x87 => Some(format!("F{}", vk - 0x70 + 1)),
        0x20 => Some(pick(lang, "Espace", "Space").to_string()),
        0x09 => Some("Tab".to_string()),
        0x25 => Some("←".to_string()),
        0x26 => Some("↑".to_string()),
        0x27 => Some("→".to_string()),
        0x28 => Some("↓".to_string()),
        0x24 => Some(pick(lang, "Origine", "Home").to_string()),
        0x23 => Some(pick(lang, "Fin", "End").to_string()),
        0x21 => Some(pick(lang, "Page préc.", "Page Up").to_string()),
        0x22 => Some(pick(lang, "Page suiv.", "Page Down").to_string()),
        0x2D => Some(pick(lang, "Inser", "Insert").to_string()),
        0x2E => Some(pick(lang, "Suppr", "Delete").to_string()),
        _ => None,
    }
}

/// Raccourci clavier global : modificateurs (Ctrl, Alt, Maj, Win) et éventuellement
/// une touche non modificatrice. Sans touche, il faut au moins deux modificateurs
/// (par défaut `Win + Alt`) ; avec une touche, au moins un modificateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Code virtuel Windows (touche non modificatrice), ou `None` (modificateurs seuls).
    pub key: Option<u16>,
}

impl Hotkey {
    pub fn modifier_bits(&self) -> u8 {
        (if self.ctrl { HK_CTRL } else { 0 })
            | (if self.alt { HK_ALT } else { 0 })
            | (if self.shift { HK_SHIFT } else { 0 })
            | (if self.win { HK_WIN } else { 0 })
    }

    pub fn modifiers_count(&self) -> u32 {
        self.ctrl as u32 + self.alt as u32 + self.shift as u32 + self.win as u32
    }

    pub fn valid(&self) -> bool {
        match self.key {
            Some(vk) => self.modifiers_count() >= 1 && hotkey_key_token(vk).is_some(),
            None => self.modifiers_count() >= 2,
        }
    }

    /// Vrai si `bits` contient tous les modificateurs requis.
    pub fn matches_modifiers(&self, bits: u8) -> bool {
        (bits & self.modifier_bits()) == self.modifier_bits()
    }

    pub fn parse(input: &str) -> Option<Self> {
        let s = input.trim();
        if s.is_empty() {
            return None;
        }
        let (mut ctrl, mut alt, mut shift, mut win) = (false, false, false, false);
        let mut key: Option<u16> = None;
        for raw in s.split('+') {
            let t = raw.trim().to_ascii_lowercase();
            if t.is_empty() {
                continue;
            }
            match t.as_str() {
                "win" | "windows" | "super" | "meta" => win = true,
                "ctrl" | "control" | "ctl" => ctrl = true,
                "alt" => alt = true,
                "shift" | "maj" => shift = true,
                _ => {
                    let vk = hotkey_key_from_token(&t)?;
                    if let Some(prev) = key {
                        if prev != vk {
                            return None;
                        }
                    }
                    key = Some(vk);
                }
            }
        }
        let hk = Hotkey {
            ctrl,
            alt,
            shift,
            win,
            key,
        };
        if hk.valid() {
            Some(hk)
        } else {
            None
        }
    }

    /// Forme canonique enregistrée dans `config.json` (ex. `win+alt`, `ctrl+alt+d`).
    pub fn canonical(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.win {
            parts.push("win".to_string());
        }
        if self.ctrl {
            parts.push("ctrl".to_string());
        }
        if self.alt {
            parts.push("alt".to_string());
        }
        if self.shift {
            parts.push("shift".to_string());
        }
        if let Some(vk) = self.key {
            if let Some(t) = hotkey_key_token(vk) {
                parts.push(t);
            }
        }
        parts.join("+")
    }

    /// Libellé affiché dans les paramètres (ex. « Win + Alt », « Ctrl + Alt + D »).
    pub fn display(&self, lang: Language) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.win {
            parts.push("Win".to_string());
        }
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push(crate::util::pick(lang, "Maj", "Shift").to_string());
        }
        if let Some(vk) = self.key {
            if let Some(l) = hotkey_key_label(vk, lang) {
                parts.push(l);
            }
        }
        parts.join(" + ")
    }
}

/// Parse une couleur `#rrggbb` (ou `rrggbb`) en [r, g, b].
pub fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some([r, g, b])
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn norm_item_path(s: &str) -> String {
    s.trim().replace('/', "\\").to_lowercase()
}

/// Deux éléments désignent-ils le même élément de configuration ?
/// - les applications : même chemin (casse ignorée) ;
/// - les groupes (chemin vide) : même nom et mêmes enfants ;
/// - les séparateurs : jamais « le même » (marqueurs anonymes, on peut en avoir plusieurs
///   et les bascules de mode doivent tous les conserver).
fn same_item(a: &DockItem, b: &DockItem) -> bool {
    if a.separator || b.separator {
        return false;
    }
    if a.clock || b.clock {
        return a.clock && b.clock;
    }
    if a.start_menu || b.start_menu {
        return a.start_menu && b.start_menu;
    }
    if a.children.is_some() || b.children.is_some() {
        let (Some(ac), Some(bc)) = (&a.children, &b.children) else {
            return false;
        };
        if a.display_name().to_lowercase() != b.display_name().to_lowercase() || ac.len() != bc.len() {
            return false;
        }
        return ac
            .iter()
            .zip(bc.iter())
            .all(|(x, y)| norm_item_path(&x.path) == norm_item_path(&y.path));
    }
    norm_item_path(&a.path) == norm_item_path(&b.path)
}

/// Normalise une couleur en `#rrggbb` minuscule, ou `None` si invalide.
pub fn normalize_hex_color(s: &str) -> Option<String> {
    parse_hex_color(s).map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
}

/// Langue de l'interface (français par défaut, anglais).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Fr,
    En,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DockItem {
    /// Chemin du raccourci / exe / dossier / .url, ou URL directe.
    pub path: String,
    /// Nom affiché (sinon déduit du fichier).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Arguments de lancement personnalisés.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    /// Icône personnalisée (png / ico / exe / dll).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Applications contenues dans un groupe personnalisé (icône de dossier sur le dock).
    /// `Some(...)` = élément de type groupe (même vide) ; `None` = application normale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<DockItem>>,
    /// Séparateur visuel entre deux groupes d'icônes (trait vertical/horizontal sur le dock).
    #[serde(default, skip_serializing_if = "is_false")]
    pub separator: bool,
    /// Widget horloge : affiche l'heure et la date du jour sur le dock.
    #[serde(default, skip_serializing_if = "is_false")]
    pub clock: bool,
    /// Bouton « Démarrer » : ouvre le menu Démarrer de Windows.
    #[serde(default, skip_serializing_if = "is_false")]
    pub start_menu: bool,
}

impl DockItem {
    pub fn new(path: impl Into<String>, name: Option<String>) -> Self {
        Self {
            path: path.into(),
            name,
            args: None,
            icon: None,
            children: None,
            separator: false,
            clock: false,
            start_menu: false,
        }
    }

    /// Crée un séparateur visuel (chemin vide, sans lancement possible).
    pub fn separator() -> Self {
        Self {
            separator: true,
            ..Self::new(String::new(), None)
        }
    }

    /// Crée le widget horloge (heure + date du jour sur le dock).
    pub fn clock() -> Self {
        Self {
            clock: true,
            ..Self::new(String::new(), None)
        }
    }

    /// Crée le bouton d'ouverture du menu Démarrer de Windows.
    pub fn start_menu() -> Self {
        Self {
            start_menu: true,
            ..Self::new(String::new(), None)
        }
    }

    pub fn display_name(&self) -> String {
        if self.separator {
            return "Séparateur".to_string();
        }
        if self.clock {
            return "Horloge".to_string();
        }
        if self.start_menu {
            return "Démarrer".to_string();
        }
        if let Some(n) = &self.name {
            if !n.trim().is_empty() {
                return n.trim().to_string();
            }
        }
        let p = &self.path;
        if p.starts_with("http://") || p.starts_with("https://") {
            let host = p
                .split("://")
                .nth(1)
                .unwrap_or(p)
                .split('/')
                .next()
                .unwrap_or(p);
            return host.trim_start_matches("www.").to_string();
        }
        let path = Path::new(p);
        // Dossier réel : on garde son nom complet (les points éventuels ne sont pas une extension).
        if path.is_dir() {
            if let Some(fname) = path.file_name() {
                let s = fname.to_string_lossy();
                if !s.is_empty() {
                    return s.to_string();
                }
            }
        }
        path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| p.clone())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Applications affichées dans le dock (dans l'ordre).
    pub items: Vec<DockItem>,
    /// Applications retirées du dock via l'interrupteur de l'onglet Applications
    /// (conservées pour pouvoir être réactivées d'un clic).
    pub disabled_items: Vec<DockItem>,
    /// `true` : les mêmes applications sur tous les écrans (défaut).
    /// `false` : chaque écran a sa propre liste (`screen_apps`).
    #[serde(default = "default_true")]
    pub shared_apps: bool,
    /// Listes d'applications indépendantes par écran (utilisées si `shared_apps` = false).
    #[serde(default)]
    pub screen_apps: Vec<ScreenApps>,
    /// `true` : les mêmes réglages d'icônes sur tous les écrans (défaut).
    /// `false` : chaque écran a ses propres réglages (`screen_icons`).
    #[serde(default = "default_true")]
    pub shared_icons: bool,
    /// Réglages d'icônes indépendants par écran (utilisés si `shared_icons` = false).
    #[serde(default)]
    pub screen_icons: Vec<ScreenIcons>,

    /// Taille des icônes au repos, en pixels logiques (mode « mêmes icônes partout »).
    pub icon_size: f32,
    /// Facteur de zoom maximal sous le curseur (mode « mêmes icônes partout »).
    pub zoom: f32,
    /// Rayon d'influence du zoom, en multiples de la taille d'icône (mode partagé).
    pub zoom_radius: f32,
    /// Espace entre les icônes, en pixels logiques (mode partagé).
    pub spacing: f32,
    /// Marge entre le dock et le bord de la zone de travail.
    pub edge_margin: f32,
    /// Ancienne position globale (fichiers de config antérieurs aux réglages par écran).
    #[serde(default, skip_serializing)]
    pub position: DockPosition,
    /// Réglages par écran : affichage, position et arrondi des 4 coins du dock.
    #[serde(default)]
    pub screens: Vec<ScreenSetting>,
    /// Couleur de fond du thème « Personnalisé » (`#rrggbb`).
    #[serde(default = "default_custom_bg")]
    pub custom_bg: String,
    /// Seconde couleur du thème « Personnalisé » quand le dégradé est activé (`#rrggbb`).
    #[serde(default = "default_custom_bg2")]
    pub custom_bg2: String,
    /// Thème « Personnalisé » : fond en dégradé entre `custom_bg` et `custom_bg2`.
    #[serde(default)]
    pub custom_gradient: bool,
    /// Niveau du dock : derrière les fenêtres (défaut) ou toujours au premier plan.
    #[serde(default)]
    pub dock_level: DockLevel,
    /// Indicateur d'application en cours : aucun (défaut), rond ou barre.
    #[serde(default)]
    pub indicator_style: IndicatorStyle,
    /// Côté de l'indicateur : intérieur (défaut, « bas des icônes » selon le bord) ou bord.
    #[serde(default)]
    pub indicator_side: IndicatorSide,

    pub auto_hide: bool,
    pub auto_hide_delay_ms: u32,
    /// Masquage automatique complet : le dock et la poignée de révélation disparaissent,
    /// seul le raccourci clavier global `show_hotkey` le fait réapparaître.
    #[serde(default)]
    pub auto_hide_full: bool,
    /// Raccourci clavier global d'affichage du dock caché (ex. `win+alt`, `ctrl+alt+d`).
    #[serde(default = "default_show_hotkey")]
    pub show_hotkey: String,
    /// Nom de l'application dans une bulle au survol des icônes du dock.
    pub show_labels: bool,
    /// Afficher aussi le nom des applications dans le menu d'un groupe (sinon icônes seules).
    #[serde(default)]
    pub group_labels: bool,
    pub lock_items: bool,
    /// Dock utilisé uniquement comme lanceur : chaque clic ouvre une nouvelle instance
    /// (décoché : le dock ramène / réduit les fenêtres déjà ouvertes, comme une barre des tâches).
    #[serde(default = "default_true")]
    pub launcher_only: bool,

    pub theme: Theme,
    /// Opacité du fond du dock (0.25 ..= 1.0).
    pub background_opacity: f32,

    pub start_on_login: bool,

    /// Langue de l'interface.
    pub language: Language,

    /// Ancienne liste d'écrans (fichiers antérieurs aux réglages par écran).
    #[serde(default, skip_serializing)]
    pub displays: Vec<String>,

    /// Plaque arrondie derrière chaque icône (désactivé par défaut).
    #[serde(default)]
    pub icon_plates: bool,
    /// Couleur de la plaque derrière les icônes (`#rrggbb`), réglable dans Style.
    #[serde(default = "default_plate_color")]
    pub plate_color: String,

    /// Le fond du dock grandit avec l'icône survolée (désactivé par défaut : l'icône
    /// surgit hors du dock à la RocketDock).
    #[serde(default)]
    pub expand_dock: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            disabled_items: Vec::new(),
            shared_apps: true,
            screen_apps: Vec::new(),
            shared_icons: true,
            screen_icons: Vec::new(),
            icon_size: 54.0,
            zoom: 1.85,
            zoom_radius: 2.5,
            spacing: 10.0,
            edge_margin: 0.0,
            position: DockPosition::Bottom,
            screens: Vec::new(),
            custom_bg: default_custom_bg(),
            custom_bg2: default_custom_bg2(),
            custom_gradient: false,
            dock_level: DockLevel::Bottom,
            indicator_style: IndicatorStyle::None,
            indicator_side: IndicatorSide::Inner,
            auto_hide: false,
            auto_hide_delay_ms: 650,
            auto_hide_full: false,
            show_hotkey: default_show_hotkey(),
            show_labels: true,
            group_labels: false,
            lock_items: false,
            launcher_only: true,
            theme: Theme::Dark,
            background_opacity: 0.9,
            start_on_login: false,
            language: Language::Fr,
            displays: Vec::new(),
            icon_plates: false,
            plate_color: default_plate_color(),
            expand_dock: false,
        }
    }
}

impl Config {
    pub fn sanitize(&mut self) {
        self.icon_size = self.icon_size.clamp(28.0, 128.0);
        self.zoom = self.zoom.clamp(1.0, 3.0);
        self.zoom_radius = self.zoom_radius.clamp(1.0, 5.0);
        self.spacing = self.spacing.clamp(0.0, 40.0);
        self.edge_margin = self.edge_margin.clamp(0.0, 200.0);
        self.background_opacity = self.background_opacity.clamp(0.2, 1.0);
        self.auto_hide_delay_ms = self.auto_hide_delay_ms.clamp(100, 5000);
        for si in &mut self.screen_icons {
            si.sanitize();
        }
        self.show_hotkey = Hotkey::parse(&self.show_hotkey)
            .map(|h| h.canonical())
            .unwrap_or_else(default_show_hotkey);
        for s in &mut self.screens {
            for i in 0..4 {
                let v = s.radius(i).clamp(0.0, MAX_CORNER_RADIUS);
                s.set_radius(i, v);
            }
        }
        self.custom_bg =
            normalize_hex_color(&self.custom_bg).unwrap_or_else(default_custom_bg);
        self.custom_bg2 =
            normalize_hex_color(&self.custom_bg2).unwrap_or_else(default_custom_bg2);
        self.plate_color =
            normalize_hex_color(&self.plate_color).unwrap_or_else(default_plate_color);
    }

    /// Index du réglage de l'écran `device` (comparaison insensible à la casse).
    pub fn screen_index(&self, device: &str) -> Option<usize> {
        self.screens
            .iter()
            .position(|s| s.device.eq_ignore_ascii_case(device))
    }

    /// Réglage d'un écran, ou réglage par défaut (affiché, bas, coins 17 px).
    pub fn screen_or_default(&self, device: &str) -> ScreenSetting {
        if let Some(s) = self.screens.iter().find(|s| s.device.eq_ignore_ascii_case(device)) {
            return s.clone();
        }
        ScreenSetting {
            device: device.to_string(),
            enabled: true,
            position: self.position,
            ..Default::default()
        }
    }

    /// Réglage modifiable d'un écran (créé au besoin).
    pub fn ensure_screen(&mut self, device: &str) -> &mut ScreenSetting {
        if self.screen_index(device).is_none() {
            self.screens.push(ScreenSetting {
                device: device.to_string(),
                enabled: true,
                position: self.position,
                ..Default::default()
            });
        }
        let i = self.screen_index(device).unwrap_or(0);
        &mut self.screens[i]
    }

    /// Complète les réglages par écran d'après les écrans détectés `(périphérique, principal)`.
    /// Migration : si `screens` est vide (ancienne configuration), on le construit à partir
    /// de l'ancienne position globale et de l'ancienne liste `displays`.
    pub fn ensure_screens(&mut self, monitors: &[(String, bool)]) {
        if self.screens.is_empty() {
            let legacy_displays = self.displays.clone();
            let legacy_pos = self.position;
            for (dev, is_primary) in monitors {
                let enabled = if legacy_displays.is_empty() {
                    *is_primary
                } else {
                    legacy_displays
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case(dev))
                };
                self.screens.push(ScreenSetting {
                    device: dev.clone(),
                    enabled,
                    position: legacy_pos,
                    ..Default::default()
                });
            }
            if !self.screens.is_empty() && !self.screens.iter().any(|s| s.enabled) {
                self.screens[0].enabled = true;
            }
        } else {
            for (dev, _) in monitors {
                if self.screen_index(dev).is_none() {
                    self.screens.push(ScreenSetting {
                        device: dev.clone(),
                        enabled: false,
                        position: DockPosition::Bottom,
                        ..Default::default()
                    });
                }
            }
        }
    }

    /// Périphériques des écrans actuellement cochés.
    pub fn enabled_devices(&self) -> Vec<String> {
        self.screens
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.device.clone())
            .collect()
    }

    // -----------------------------------------------------------------------
    // Applications : liste commune ou liste indépendante par écran
    // -----------------------------------------------------------------------

    pub fn screen_apps_index(&self, device: &str) -> Option<usize> {
        self.screen_apps
            .iter()
            .position(|a| a.device.eq_ignore_ascii_case(device))
    }

    /// Crée les listes indépendantes manquantes pour les écrans détectés (sans écraser
    /// celles qui existent déjà) ; sans effet en mode « mêmes applications partout ».
    pub fn ensure_screen_apps(&mut self, devices: &[String]) {
        if self.shared_apps {
            return;
        }
        for d in devices {
            if self.screen_apps_index(d).is_none() {
                self.screen_apps.push(ScreenApps {
                    device: d.clone(),
                    items: self.items.clone(),
                });
            }
        }
    }

    /// Passe en mode « une liste par écran ». Chaque nouvel écran démarre avec une copie
    /// de la liste commune actuelle ; les listes déjà personnalisées sont conservées.
    pub fn enable_independent_apps(&mut self, devices: &[String]) {
        let base = self.items.clone();
        for d in devices {
            // Chaque écran repart de la liste commune actuelle (mode « mêmes applications
            // partout ») : les anciennes listes indépendantes devenues obsolètes ne
            // réapparaissent pas, ce qui donnait l'impression d'une config perdue.
            match self.screen_apps_index(d) {
                Some(i) => self.screen_apps[i].items = base.clone(),
                None => self.screen_apps.push(ScreenApps {
                    device: d.clone(),
                    items: base.clone(),
                }),
            }
        }
        self.shared_apps = false;
    }

    /// Revient au mode « mêmes applications sur tous les écrans » : la liste de l'écran
    /// `from_device` devient la liste commune, le reste du catalogue passe en masqué.
    pub fn enable_shared_apps(&mut self, from_device: &str) {
        if !self.shared_apps {
            let chosen = self
                .screen_apps
                .iter()
                .find(|a| a.device.eq_ignore_ascii_case(from_device))
                .map(|a| a.items.clone())
                .unwrap_or_else(|| self.items.clone());
            let union = self.catalog_union();
            let mut enabled: Vec<DockItem> = Vec::new();
            for it in chosen {
                if !enabled.iter().any(|x| same_item(x, &it)) {
                    enabled.push(it);
                }
            }
            let mut disabled: Vec<DockItem> = Vec::new();
            for it in union {
                if it.separator || it.clock || it.start_menu {
                    continue;
                }
                if !enabled.iter().any(|x| same_item(x, &it))
                    && !disabled.iter().any(|x| same_item(x, &it))
                {
                    disabled.push(it);
                }
            }
            self.items = enabled;
            self.disabled_items = disabled;
        }
        self.shared_apps = true;
    }

    /// Union (sans doublons, par chemin) de toutes les applications connues.
    /// Les séparateurs n'en font pas partie (ce ne sont pas des applications).
    fn catalog_union(&self) -> Vec<DockItem> {
        fn push_unique(out: &mut Vec<DockItem>, it: &DockItem) {
            if it.separator || it.clock || it.start_menu {
                return;
            }
            if !out.iter().any(|x| same_item(x, it)) {
                out.push(it.clone());
            }
        }
        let mut out = Vec::new();
        for it in self.items.iter().chain(self.disabled_items.iter()) {
            push_unique(&mut out, it);
        }
        for sa in &self.screen_apps {
            for it in &sa.items {
                push_unique(&mut out, it);
            }
        }
        out
    }

    /// Applications affichées sur le dock de la portée `scope_device` (liste commune si
    /// mode partagé, sinon liste de l'écran).
    pub fn items_ref(&self, device: &str) -> &[DockItem] {
        if self.shared_apps {
            return &self.items;
        }
        match self.screen_apps_index(device) {
            Some(i) => &self.screen_apps[i].items,
            None => &self.items,
        }
    }

    /// Catalogue ordonné pour l'onglet Applications : d'abord les applications affichées
    /// sur la portée `scope_device`, puis les autres applications connues (décochées).
    pub fn apps_catalog(&self, scope_device: &str) -> Vec<DockItem> {
        fn push_unique(out: &mut Vec<DockItem>, it: &DockItem) {
            if it.separator || it.clock || it.start_menu {
                return;
            }
            if !out.iter().any(|x| same_item(x, it)) {
                out.push(it.clone());
            }
        }
        if self.shared_apps {
            let mut out = Vec::new();
            for it in self.items.iter().chain(self.disabled_items.iter()) {
                push_unique(&mut out, it);
            }
            return out;
        }
        let mut out = Vec::new();
        if let Some(sa) = self
            .screen_apps
            .iter()
            .find(|a| a.device.eq_ignore_ascii_case(scope_device))
        {
            for it in &sa.items {
                push_unique(&mut out, it);
            }
        }
        for it in self.catalog_union() {
            push_unique(&mut out, &it);
        }
        out
    }

    /// Applications connues mais non affichées sur la portée `scope_device`.
    #[allow(dead_code)]
    pub fn off_catalog(&self, scope_device: &str) -> Vec<DockItem> {
        let cat = self.apps_catalog(scope_device);
        let en = self.items_ref(scope_device).len().min(cat.len());
        cat.into_iter().skip(en).collect()
    }

    /// Ajoute une application au catalogue commun (liste des applications connues).
    pub fn catalog_add(&mut self, item: &DockItem) {
        self.disabled_items.retain(|x| !same_item(x, item));
        if !self.items.iter().any(|x| same_item(x, item)) {
            self.items.push(item.clone());
        }
    }

    /// Ajoute une application au dock de la portée `device` (ignoré en mode partagé).
    /// Retourne l'index d'insertion dans la liste de cette portée.
    pub fn add_item_scoped(
        &mut self,
        device: &str,
        item: DockItem,
        insert_at: Option<usize>,
    ) -> usize {
        if self.shared_apps {
            let idx = insert_at.unwrap_or(self.items.len()).min(self.items.len());
            self.items.insert(idx, item);
            return idx;
        }
        self.ensure_screen_apps(&[device.to_string()]);
        if !item.separator && !item.clock && !item.start_menu {
            self.catalog_add(&item);
        }
        let ci = self.screen_apps_index(device).unwrap_or(0);
        let len = self.screen_apps[ci].items.len();
        let idx = insert_at.unwrap_or(len).min(len);
        self.screen_apps[ci].items.insert(idx, item);
        idx
    }

    /// Retire l'élément d'index `idx` du dock de la portée `device`.
    pub fn remove_item_scoped(&mut self, device: &str, idx: usize) -> bool {
        if self.shared_apps {
            if idx < self.items.len() {
                self.items.remove(idx);
                return true;
            }
            return false;
        }
        match self.screen_apps_index(device) {
            Some(i) if idx < self.screen_apps[i].items.len() => {
                self.screen_apps[i].items.remove(idx);
                true
            }
            _ => false,
        }
    }

    /// Ajoute un élément (ex. nouveau groupe) à la fin du dock de la portée `device`.
    pub fn push_item_scoped(&mut self, device: &str, item: DockItem) -> usize {
        if self.shared_apps {
            self.items.push(item);
            self.items.len() - 1
        } else {
            self.ensure_screen_apps(&[device.to_string()]);
            let ci = self.screen_apps_index(device).unwrap_or(0);
            self.screen_apps[ci].items.push(item);
            self.screen_apps[ci].items.len() - 1
        }
    }



    /// Échange deux éléments dans le dock de la portée `device`.
    pub fn swap_items_scoped(&mut self, device: &str, a: usize, b: usize) -> bool {
        if a == b {
            return false;
        }
        if self.shared_apps {
            if a < self.items.len() && b < self.items.len() {
                self.items.swap(a, b);
                return true;
            }
            return false;
        }
        match self.screen_apps_index(device) {
            Some(i) if a < self.screen_apps[i].items.len() && b < self.screen_apps[i].items.len() => {
                self.screen_apps[i].items.swap(a, b);
                true
            }
            _ => false,
        }
    }

    pub fn item_scoped(&self, device: &str, idx: usize) -> Option<&DockItem> {
        self.items_ref(device).get(idx)
    }

    pub fn item_mut_scoped(&mut self, device: &str, idx: usize) -> Option<&mut DockItem> {
        if self.shared_apps {
            return self.items.get_mut(idx);
        }
        let i = self.screen_apps_index(device)?;
        self.screen_apps[i].items.get_mut(idx)
    }

    /// Active / masque l'application de la ligne `row_idx` du catalogue de la portée
    /// `scope_device`. Retourne `Some(true)` si elle vient d'être affichée (rebond).
    ///
    /// - Mode partagé : comme avant (déplacement entre `items` et `disabled_items`).
    /// - Mode indépendant : activer une application sur un écran la **déplace** sur ce dock
    ///   (elle est retirée des autres docks) ; la désactiver la laisse décochée dans le
    ///   catalogue, disponible pour les autres écrans.
    #[allow(dead_code)]
    pub fn toggle_app_in_scope(&mut self, scope_device: &str, row_idx: usize) -> Option<bool> {
        let catalog = self.apps_catalog(scope_device);
        let enabled_len = self.items_ref(scope_device).len();
        if row_idx < enabled_len {
            if self.shared_apps {
                let item = self.items.remove(row_idx);
                self.disabled_items.push(item);
            } else {
                let i = self.screen_apps_index(scope_device)?;
                let item = self.screen_apps[i].items.remove(row_idx);
                let still_known = self.items.iter().any(|x| same_item(x, &item))
                    || self.disabled_items.iter().any(|x| same_item(x, &item))
                    || self
                        .screen_apps
                        .iter()
                        .any(|sa| sa.items.iter().any(|x| same_item(x, &item)));
                if !still_known {
                    self.disabled_items.push(item);
                }
            }
            Some(false)
        } else {
            // `row_idx` est l'index dans le catalogue complet (affichées puis décochées).
            let item = catalog.get(row_idx)?.clone();
            if self.shared_apps {
                let di = self.disabled_items.iter().position(|x| same_item(x, &item))?;
                self.disabled_items.remove(di);
                self.items.retain(|x| !same_item(x, &item));
                self.items.push(item);
            } else {
                // Déplace l'application : elle quitte tous les autres docks.
                for sa in &mut self.screen_apps {
                    if !sa.device.eq_ignore_ascii_case(scope_device) {
                        sa.items.retain(|x| !same_item(x, &item));
                    }
                }
                self.catalog_add(&item);
                self.ensure_screen_apps(&[scope_device.to_string()]);
                let i = self.screen_apps_index(scope_device)?;
                if !self.screen_apps[i].items.iter().any(|x| same_item(x, &item)) {
                    self.screen_apps[i].items.push(item);
                }
            }
            Some(true)
        }
    }

    // -----------------------------------------------------------------------
    // Réglages d'icônes : mêmes partout ou différents par écran
    // -----------------------------------------------------------------------

    pub fn icons_global(&self) -> IconSettings {
        IconSettings {
            icon_size: self.icon_size,
            zoom: self.zoom,
            zoom_radius: self.zoom_radius,
            spacing: self.spacing,
        }
    }

    pub fn set_icons_global(&mut self, icons: IconSettings) {
        let s = icons.sanitized();
        self.icon_size = s.icon_size;
        self.zoom = s.zoom;
        self.zoom_radius = s.zoom_radius;
        self.spacing = s.spacing;
    }

    pub fn screen_icons_index(&self, device: &str) -> Option<usize> {
        self.screen_icons
            .iter()
            .position(|a| a.device.eq_ignore_ascii_case(device))
    }

    /// Crée les réglages d'icônes manquants pour les écrans détectés (copie des réglages
    /// communs) ; sans effet en mode « mêmes icônes partout ».
    pub fn ensure_screen_icons(&mut self, devices: &[String]) {
        if self.shared_icons {
            return;
        }
        let base = self.icons_global();
        for d in devices {
            if self.screen_icons_index(d).is_none() {
                self.screen_icons
                    .push(ScreenIcons::from_settings(d, base));
            }
        }
    }

    /// Passe en mode « icônes différentes selon l'écran » : chaque écran reçoit une copie
    /// des réglages communs actuels (comme pour les listes d'applications).
    pub fn enable_independent_icons(&mut self, devices: &[String]) {
        let base = self.icons_global();
        for d in devices {
            match self.screen_icons_index(d) {
                Some(i) => self.screen_icons[i] = ScreenIcons::from_settings(d, base),
                None => self
                    .screen_icons
                    .push(ScreenIcons::from_settings(d, base)),
            }
        }
        self.shared_icons = false;
    }

    /// Revient au mode « mêmes icônes partout » : les réglages de l'écran `from_device`
    /// deviennent les réglages communs.
    pub fn enable_shared_icons(&mut self, from_device: &str) {
        if !self.shared_icons {
            let chosen = self.icons_scoped(from_device);
            self.set_icons_global(chosen);
        }
        self.shared_icons = true;
    }

    /// Réglages d'icônes effectifs pour l'écran `device`.
    pub fn icons_scoped(&self, device: &str) -> IconSettings {
        if self.shared_icons {
            return self.icons_global();
        }
        match self.screen_icons_index(device) {
            Some(i) => self.screen_icons[i].settings(),
            None => self.icons_global(),
        }
    }

    /// Applique des réglages d'icônes à la portée `device` (commun ou écran selon le mode).
    pub fn set_icons_scoped(&mut self, device: &str, icons: IconSettings) {
        let s = icons.sanitized();
        if self.shared_icons {
            self.set_icons_global(s);
            return;
        }
        self.ensure_screen_icons(&[device.to_string()]);
        if let Some(i) = self.screen_icons_index(device) {
            self.screen_icons[i] = ScreenIcons::from_settings(device, s);
        }
    }

    /// Modifie un seul champ d'icônes (0 = taille, 1 = zoom, 2 = rayon, 3 = espacement)
    /// pour la portée `device`.
    pub fn set_icon_field_scoped(&mut self, device: &str, field: usize, value: f32) {
        let mut icons = self.icons_scoped(device);
        match field {
            0 => icons.icon_size = value,
            1 => icons.zoom = value,
            2 => icons.zoom_radius = value,
            _ => icons.spacing = value,
        }
        self.set_icons_scoped(device, icons);
    }

    /// Icône réellement utilisée (réglages communs) : réduite si le dock ne tient pas
    /// sur l'écran.
    #[allow(dead_code)]
    pub fn effective_icon_size(&self, work_w_logical: f32) -> f32 {
        self.icons_global()
            .effective_icon_size(work_w_logical, self.items.len())
    }
}

/// Taille d'icône maximale (px logiques) pour que `n_items` icônes espacées de `spacing`
/// tiennent sur une largeur de zone de travail `work_across` sans réduire les icônes
/// (même réserve que `effective_icon_size`).
pub fn max_icon_size_for_screen(work_across: f32, n_items: usize, spacing: f32) -> f32 {
    let n = n_items.max(1) as f32;
    let available = work_across - 108.0 - (n - 1.0) * spacing.max(0.0);
    (available / n).floor().clamp(28.0, 100.0)
}

/// Espacement maximal (px logiques) pour que `n_items` icônes de taille `icon_size`
/// tiennent sur une largeur de zone de travail `work_across`.
pub fn max_spacing_for_screen(work_across: f32, n_items: usize, icon_size: f32) -> f32 {
    let n = n_items.max(1) as f32;
    if n_items <= 1 {
        return 24.0;
    }
    let available = work_across - 108.0 - n * icon_size.clamp(28.0, 100.0);
    (available / (n - 1.0)).floor().clamp(0.0, 24.0)
}

pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("RUSTDOCK_DATA_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    // Mode portable : un fichier « portable.txt » à côté de l'exécutable
    // range la configuration dans <dossier de l'exe>\data.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("portable.txt").exists() {
                return dir.join("data");
            }
        }
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("RustDock")
}

pub fn config_path(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

fn env_path(rel: &str) -> Option<String> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let p = PathBuf::from(base).join(rel);
    if p.exists() {
        Some(p.to_string_lossy().to_string())
    } else {
        None
    }
}

/// Sélection de démarrage proposée au tout premier lancement.
pub fn starter_items() -> Vec<DockItem> {
    let mut items: Vec<DockItem> = Vec::new();

    let mut push = |path: String, name: &str| {
        if !items.iter().any(|i| i.path.eq_ignore_ascii_case(&path)) {
            items.push(DockItem::new(path, Some(name.to_string())));
        }
    };

    if exists(r"C:\Windows\explorer.exe") {
        push(r"C:\Windows\explorer.exe".into(), "Explorateur");
    }
    if let Some(p) = env_path(r"Microsoft\WindowsApps\wt.exe") {
        push(p, "Terminal");
    }
    for edge in [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ] {
        if exists(edge) {
            push(edge.into(), "Microsoft Edge");
            break;
        }
    }
    for chrome in [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ] {
        if exists(chrome) {
            push(chrome.into(), "Google Chrome");
            break;
        }
    }
    if exists(r"C:\Windows\System32\notepad.exe") {
        push(r"C:\Windows\System32\notepad.exe".into(), "Bloc-notes");
    }
    if let Some(p) = env_path(r"Microsoft\WindowsApps\wt.exe") {
        let _ = p;
    }
    if exists(r"C:\Windows\System32\cmd.exe") {
        push(r"C:\Windows\System32\cmd.exe".into(), "Invite de commandes");
    }

    items.truncate(7);
    items
}

// ---------------------------------------------------------------------------
// Fichier de configuration .rudo (export / import partiel ou complet)
// ---------------------------------------------------------------------------

pub const RUDO_FORMAT: &str = "rustdock-rudo";

/// Partie « style graphique et préférences » d'une configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RudoStyle {
    pub icon_size: f32,
    pub zoom: f32,
    pub zoom_radius: f32,
    pub spacing: f32,
    pub edge_margin: f32,
    pub position: DockPosition,
    pub auto_hide: bool,
    pub auto_hide_delay_ms: u32,
    /// Masquage complet (poignée comprise) + raccourci clavier global d'affichage.
    #[serde(default)]
    pub auto_hide_full: bool,
    #[serde(default = "default_show_hotkey")]
    pub show_hotkey: String,
    /// Icônes communes à tous les écrans ou propres à chaque écran.
    #[serde(default = "default_true")]
    pub shared_icons: bool,
    #[serde(default)]
    pub screen_icons: Vec<ScreenIcons>,
    pub show_labels: bool,
    pub lock_items: bool,
    pub theme: Theme,
    #[serde(default = "default_custom_bg")]
    pub custom_bg: String,
    #[serde(default = "default_custom_bg2")]
    pub custom_bg2: String,
    #[serde(default)]
    pub custom_gradient: bool,
    /// Niveau du dock : derrière les fenêtres (défaut) ou toujours au premier plan.
    #[serde(default)]
    pub dock_level: DockLevel,
    /// Indicateur d'application en cours (`none` par défaut, `dot`, `bar`).
    #[serde(default)]
    pub indicator_style: IndicatorStyle,
    /// Côté de l'indicateur (`inner` par défaut, `edge`).
    #[serde(default)]
    pub indicator_side: IndicatorSide,
    /// Réglages par écran (position, coins, affichage).
    #[serde(default)]
    pub screens: Vec<ScreenSetting>,
    pub background_opacity: f32,
    pub start_on_login: bool,
    #[serde(default)]
    pub language: Language,
    /// Anciens champs (compatibilité avec les `.rudo` antérieurs).
    #[serde(default)]
    pub displays: Vec<String>,
    #[serde(default)]
    pub icon_plates: bool,
    #[serde(default = "default_plate_color")]
    pub plate_color: String,
    #[serde(default)]
    pub expand_dock: bool,
    #[serde(default)]
    pub group_labels: bool,
    #[serde(default = "default_true")]
    pub launcher_only: bool,
}

/// Contenu d'un fichier `conf.rudo` : format, portée et sections présentes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RudoFile {
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<RudoStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<DockItem>>,
}

impl Config {
    pub fn style_snapshot(&self) -> RudoStyle {
        let position = self
            .screens
            .iter()
            .find(|s| s.enabled)
            .map(|s| s.position)
            .unwrap_or(self.position);
        RudoStyle {
            icon_size: self.icon_size,
            zoom: self.zoom,
            zoom_radius: self.zoom_radius,
            spacing: self.spacing,
            edge_margin: self.edge_margin,
            position,
            auto_hide: self.auto_hide,
            auto_hide_delay_ms: self.auto_hide_delay_ms,
            auto_hide_full: self.auto_hide_full,
            show_hotkey: self.show_hotkey.clone(),
            shared_icons: self.shared_icons,
            screen_icons: self.screen_icons.clone(),
            show_labels: self.show_labels,
            lock_items: self.lock_items,
            theme: self.theme,
            custom_bg: self.custom_bg.clone(),
            custom_bg2: self.custom_bg2.clone(),
            custom_gradient: self.custom_gradient,
            dock_level: self.dock_level,
            indicator_style: self.indicator_style,
            indicator_side: self.indicator_side,
            screens: self.screens.clone(),
            background_opacity: self.background_opacity,
            start_on_login: self.start_on_login,
            language: self.language,
            displays: self.enabled_devices(),
            icon_plates: self.icon_plates,
            plate_color: self.plate_color.clone(),
            expand_dock: self.expand_dock,
            group_labels: self.group_labels,
            launcher_only: self.launcher_only,
        }
    }

    pub fn apply_style(&mut self, s: &RudoStyle) {
        self.icon_size = s.icon_size;
        self.zoom = s.zoom;
        self.zoom_radius = s.zoom_radius;
        self.spacing = s.spacing;
        self.edge_margin = s.edge_margin;
        self.position = s.position;
        self.auto_hide = s.auto_hide;
        self.auto_hide_delay_ms = s.auto_hide_delay_ms;
        self.auto_hide_full = s.auto_hide_full;
        self.show_hotkey = s.show_hotkey.clone();
        self.shared_icons = s.shared_icons;
        self.screen_icons = s.screen_icons.clone();
        self.show_labels = s.show_labels;
        self.lock_items = s.lock_items;
        self.theme = s.theme;
        self.custom_bg = s.custom_bg.clone();
        self.custom_bg2 = s.custom_bg2.clone();
        self.custom_gradient = s.custom_gradient;
        self.dock_level = s.dock_level;
        self.indicator_style = s.indicator_style;
        self.indicator_side = s.indicator_side;
        self.background_opacity = s.background_opacity;
        self.start_on_login = s.start_on_login;
        self.language = s.language;
        self.displays = s.displays.clone();
        if s.screens.is_empty() {
            // Ancien `.rudo` (style sans réglages par écran) : on repart de l'ancienne
            // position / liste d'écrans, migrée par `ensure_screens`.
            self.screens.clear();
        } else {
            self.screens = s.screens.clone();
        }
        self.icon_plates = s.icon_plates;
        self.plate_color = s.plate_color.clone();
        self.expand_dock = s.expand_dock;
        self.group_labels = s.group_labels;
        self.launcher_only = s.launcher_only;
    }
}

/// Construit un document `.rudo` avec la ou les sections demandées.
pub fn make_rudo(cfg: &Config, with_style: bool, with_items: bool) -> RudoFile {
    let scope = match (with_style, with_items) {
        (true, true) => "all",
        (true, false) => "style",
        _ => "apps",
    };
    RudoFile {
        format: RUDO_FORMAT.to_string(),
        scope: scope.to_string(),
        style: if with_style {
            Some(cfg.style_snapshot())
        } else {
            None
        },
        items: if with_items {
            Some(cfg.items.clone())
        } else {
            None
        },
    }
}

/// Applique un document `.rudo` à la configuration.
/// Retourne `(style_appliqué, applications_appliquées)` ; `(false, false)` si invalide.
pub fn apply_rudo(cfg: &mut Config, doc: &RudoFile) -> (bool, bool) {
    if doc.format != RUDO_FORMAT {
        return (false, false);
    }
    let mut did_style = false;
    let mut did_items = false;
    if let Some(style) = &doc.style {
        cfg.apply_style(style);
        did_style = true;
    }
    if let Some(items) = &doc.items {
        cfg.items = items.clone();
        did_items = true;
    }
    if did_style || did_items {
        cfg.sanitize();
    }
    (did_style, did_items)
}

/// Configuration par défaut embarquée dans l'exécutable (`assets/conf-default.rudo`).
/// Elle sert au tout premier lancement (quand `config.json` n'existe pas) et au bouton
/// « Réinitialiser » de l'onglet À propos.
pub const DEFAULT_RUDO: &str = include_str!("../assets/conf-default.rudo");

/// Remplace un éventuel préfixe `C:\Users\<utilisateur>\AppData\Roaming` (présent dans
/// la configuration par défaut fournie) par le `%APPDATA%` de la session courante, pour
/// que les raccourcis du menu Démarrer restent valides sur un autre compte Windows.
fn adapt_user_paths(items: &mut [DockItem]) {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return;
    };
    if appdata.trim().is_empty() {
        return;
    }
    let appdata = appdata.trim_end_matches('\\');
    let needle = "\\appdata\\roaming\\";
    let rewrite = |p: &mut String| {
        let lower = p.to_ascii_lowercase();
        if !lower.starts_with("c:\\users\\") {
            return;
        }
        if let Some(pos) = lower.find(needle) {
            let rest = &p[pos + needle.len()..];
            *p = format!("{}\\{}", appdata, rest);
        }
    };
    for it in items.iter_mut() {
        rewrite(&mut it.path);
        if let Some(kids) = it.children.as_mut() {
            adapt_user_paths(kids);
        }
    }
}

/// Construit la configuration par défaut complète à partir de `DEFAULT_RUDO`
/// (style + applications), avec repli sur les valeurs internes en cas de document invalide.
pub fn default_config() -> Config {
    if let Ok(doc) = serde_json::from_str::<RudoFile>(DEFAULT_RUDO) {
        let mut cfg = Config::default();
        let (did_style, did_items) = apply_rudo(&mut cfg, &doc);
        if did_style || did_items {
            adapt_user_paths(&mut cfg.items);
            return cfg;
        }
    }
    let mut cfg = Config::default();
    cfg.items = starter_items();
    cfg
}

pub fn load_or_default(dir: &Path) -> Config {
    let path = config_path(dir);
    if let Ok(text) = std::fs::read_to_string(&path) {
        match serde_json::from_str::<Config>(&text) {
            Ok(mut cfg) => {
                cfg.sanitize();
                return cfg;
            }
            Err(e) => {
                crate::util::log(&format!("config illisible ({e}), sauvegarde de secours"));
                let _ = std::fs::copy(&path, dir.join("config.backup.json"));
            }
        }
    }
    default_config()
}

pub fn save(dir: &Path, cfg: &Config) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = config_path(dir);
    let tmp = dir.join("config.json.tmp");
    let text = serde_json::to_string_pretty(cfg).unwrap_or_else(|_| "{}".into());
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path).or_else(|_| {
        let _ = std::fs::remove_file(&path);
        std::fs::rename(&tmp, &path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_uses_custom_then_file_stem() {
        let mut item = DockItem::new(r"C:\Windows\System32\notepad.exe", None);
        assert_eq!(item.display_name(), "notepad");
        item.name = Some("  Bloc-notes  ".into());
        assert_eq!(item.display_name(), "Bloc-notes");
        let url = DockItem::new("https://www.example.com/page", None);
        assert_eq!(url.display_name(), "example.com");
    }

    #[test]
    fn sanitize_clamps_values() {
        let mut c = Config::default();
        c.icon_size = 500.0;
        c.zoom = 0.2;
        c.spacing = -4.0;
        c.background_opacity = 9.0;
        c.auto_hide_delay_ms = 10;
        c.sanitize();
        assert_eq!(c.icon_size, 128.0);
        assert_eq!(c.zoom, 1.0);
        assert_eq!(c.spacing, 0.0);
        assert_eq!(c.background_opacity, 1.0);
        assert_eq!(c.auto_hide_delay_ms, 100);
    }

    #[test]
    fn effective_icon_size_shrinks_when_dock_would_overflow() {
        let mut c = Config::default();
        c.items = (0..30).map(|i| DockItem::new(format!("app{i}.exe"), None)).collect();
        let eff = c.effective_icon_size(1200.0);
        assert!(eff < c.icon_size);
        assert!(eff >= 20.0);
    }

    #[test]
    fn new_defaults_theme_aliases_and_rudo_roundtrip() {
        let c = Config::default();
        assert!(c.launcher_only, "dock lanceur uniquement coché par défaut");
        assert!(!c.group_labels, "noms masqués dans les dossiers par défaut");
        assert!(!c.custom_gradient);
        assert_eq!(c.custom_bg2, "#141414");
        assert_eq!(c.plate_color, "#1f2229");
        assert_eq!(Theme::ALL.len(), 3);
        assert_eq!(Theme::ALL, [Theme::Dark, Theme::Light, Theme::Custom]);
        // Anciens thèmes Aero / Aurora relus comme Sombre (plus proposés dans l'interface).
        let old: Config = serde_json::from_str(r#"{"theme":"aero"}"#).unwrap();
        assert_eq!(old.theme, Theme::Dark);
        let old2: Config = serde_json::from_str(r#"{"theme":"aurora"}"#).unwrap();
        assert_eq!(old2.theme, Theme::Dark);
        // Les nouveaux champs voyagent dans les fichiers .rudo.
        let mut src = Config::default();
        src.theme = Theme::Custom;
        src.custom_bg = "#112233".into();
        src.custom_bg2 = "#445566".into();
        src.custom_gradient = true;
        src.plate_color = "#ABCDEF".into();
        src.group_labels = true;
        src.launcher_only = false;
        let doc = make_rudo(&src, true, true);
        let text = serde_json::to_string(&doc).unwrap();
        let parsed: RudoFile = serde_json::from_str(&text).unwrap();
        let mut target = Config::default();
        let (style, items) = apply_rudo(&mut target, &parsed);
        assert!(style && items);
        assert_eq!(target.custom_bg, "#112233");
        assert_eq!(target.custom_bg2, "#445566");
        assert!(target.custom_gradient);
        assert_eq!(target.plate_color, "#abcdef");
        assert!(target.group_labels);
        assert!(!target.launcher_only);
        // Un vieux .rudo sans ces champs reprend les valeurs par défaut.
        let mut old_target = Config::default();
        old_target.launcher_only = false;
        old_target.group_labels = true;
        old_target.plate_color = "#000000".into();
        let json = r#"{"format":"rustdock-rudo","scope":"style","style":{"icon_size":54.0,"zoom":1.85,"zoom_radius":2.5,"spacing":10.0,"edge_margin":0.0,"position":"bottom","auto_hide":false,"auto_hide_delay_ms":650,"show_labels":true,"lock_items":false,"theme":"dark","background_opacity":0.9,"start_on_login":false}}"#;
        let old_doc: RudoFile = serde_json::from_str(json).unwrap();
        let (did_style, _) = apply_rudo(&mut old_target, &old_doc);
        assert!(did_style);
        assert!(old_target.launcher_only);
        assert!(!old_target.group_labels);
        assert_eq!(old_target.plate_color, "#1f2229");
        assert_eq!(old_target.custom_bg2, "#141414");
    }

    #[test]
    fn fit_limits_keep_icon_size_and_spacing_on_screen() {
        // 34 icônes sur 1920 px : taille max 43 px (avec espacement 10), sinon le dock déborde.
        assert_eq!(max_icon_size_for_screen(1920.0, 34, 10.0), 43.0);
        assert_eq!(max_icon_size_for_screen(3840.0, 4, 10.0), 100.0);
        assert_eq!(max_icon_size_for_screen(600.0, 20, 10.0), 28.0);
        // Espacement max pour 4 icônes de 100 px sur 1024 px : (1024-108-400)/3 = 172 -> 24.
        assert_eq!(max_spacing_for_screen(1024.0, 4, 100.0), 24.0);
        // 34 icônes de 54 px sur 1920 px : pas de place pour l'espacement.
        assert_eq!(max_spacing_for_screen(1920.0, 34, 54.0), 0.0);
        // Une seule icône : espacement maximal statique.
        assert_eq!(max_spacing_for_screen(800.0, 1, 100.0), 24.0);
    }

    #[test]
    fn json_roundtrip_fills_missing_fields() {
        let c: Config = serde_json::from_str(r#"{ "theme": "dark", "zoom": 1.5 }"#).unwrap();
        assert_eq!(c.theme, Theme::Dark);
        assert_eq!(c.zoom, 1.5);
        assert_eq!(c.icon_size, Config::default().icon_size);
        assert_eq!(c.position, DockPosition::Bottom);
        assert_eq!(c.language, Language::Fr);
    }

    fn sample_cfg() -> Config {
        let mut c = Config::default();
        c.items = vec![
            DockItem::new(r"C:\Windows\notepad.exe", Some("Bloc-notes".into())),
            DockItem::new(r"C:\Windows\System32\cmd.exe", None),
        ];
        c.theme = Theme::Custom;
        c.icon_size = 72.0;
        c.position = DockPosition::Top;
        c.auto_hide = true;
        c.language = Language::En;
        c
    }

    #[test]
    fn rudo_style_export_contains_no_items() {
        let cfg = sample_cfg();
        let doc = make_rudo(&cfg, true, false);
        assert_eq!(doc.format, RUDO_FORMAT);
        assert_eq!(doc.scope, "style");
        assert!(doc.style.is_some());
        assert!(doc.items.is_none());
        let text = serde_json::to_string(&doc).unwrap();
        assert!(!text.contains("notepad"));
        // réimport dans une config vierge : les apps ne changent pas, le style oui
        let mut target = Config::default();
        target.items = vec![DockItem::new("x.exe", None)];
        let parsed: RudoFile = serde_json::from_str(&text).unwrap();
        let (style, items) = apply_rudo(&mut target, &parsed);
        assert!(style && !items);
        assert_eq!(target.theme, Theme::Custom);
        assert_eq!(target.icon_size, 72.0);
        assert_eq!(target.position, DockPosition::Top);
        assert!(target.auto_hide);
        assert_eq!(target.language, Language::En);
        assert_eq!(target.items.len(), 1);
        assert_eq!(target.items[0].path, "x.exe");
    }

    #[test]
    fn rudo_apps_export_keeps_style_untouched() {
        let cfg = sample_cfg();
        let doc = make_rudo(&cfg, false, true);
        assert_eq!(doc.scope, "apps");
        assert!(doc.style.is_none());
        assert_eq!(doc.items.as_ref().unwrap().len(), 2);
        let text = serde_json::to_string(&doc).unwrap();
        let mut target = Config::default();
        let parsed: RudoFile = serde_json::from_str(&text).unwrap();
        let (style, items) = apply_rudo(&mut target, &parsed);
        assert!(!style && items);
        assert_eq!(target.items.len(), 2);
        assert_eq!(target.items[0].display_name(), "Bloc-notes");
        assert_eq!(target.theme, Theme::Dark);
        assert_eq!(target.icon_size, Config::default().icon_size);
    }

    #[test]
    fn default_theme_is_dark_first_and_custom_colours_sanitize() {
        assert_eq!(Theme::default(), Theme::Dark);
        assert_eq!(Config::default().theme, Theme::Dark);
        assert_eq!(Theme::ALL[0], Theme::Dark);
        assert_eq!(Theme::ALL[1], Theme::Light);
        assert_eq!(Theme::ALL[2], Theme::Custom);
        assert_eq!(Theme::Custom.label_lang(Language::Fr), "Personnalisé");
        assert_eq!(Theme::Custom.label_lang(Language::En), "Custom");
        let mut c = Config::default();
        c.custom_bg = "#AbCdEf".into();
        c.sanitize();
        assert_eq!(c.custom_bg, "#abcdef");
        c.custom_bg = "pas une couleur".into();
        c.sanitize();
        assert_eq!(c.custom_bg, "#2b2f3a");
        assert_eq!(parse_hex_color("#102030"), Some([0x10, 0x20, 0x30]));
        assert_eq!(parse_hex_color("#12345"), None);
    }

    #[test]
    fn ensure_screens_migrates_legacy_position_and_displays() {
        // Ancienne config : haut + deux écrans cochés (DISPLAY1 et DISPLAY3).
        let mut c: Config = serde_json::from_str(
            r#"{"position":"top","displays":["\\\\.\\DISPLAY1","\\\\.\\DISPLAY3"],"theme":"aero"}"#,
        )
        .unwrap();
        assert!(c.screens.is_empty());
        let mons = vec![
            (r"\\.\DISPLAY1".to_string(), false),
            (r"\\.\DISPLAY3".to_string(), true),
            (r"\\.\DISPLAY2".to_string(), false),
        ];
        c.ensure_screens(&mons);
        assert_eq!(c.screens.len(), 3);
        for s in &c.screens {
            assert_eq!(s.position, DockPosition::Top);
            assert_eq!(s.radii(), [DEFAULT_CORNER_RADIUS; 4]);
        }
        assert!(c.screen_or_default(r"\\.\DISPLAY1").enabled);
        assert!(!c.screen_or_default(r"\\.\DISPLAY2").enabled);
        assert!(c.screen_or_default(r"\\.\DISPLAY3").enabled);
        // Nouvelle config : un écran inconnu est ajouté décoché, les réglages existants restent.
        c.ensure_screen(r"\\.\DISPLAY1").position = DockPosition::Left;
        c.ensure_screens(&[(r"\.\DISPLAY9".to_string(), false)]);
        assert_eq!(c.screen_or_default(r"\\.\DISPLAY1").position, DockPosition::Left);
        assert!(!c.screen_or_default(r"\.\DISPLAY9").enabled);
        // Ancienne config sans displays : l'écran principal est coché.
        let mut d: Config = serde_json::from_str(r#"{"position":"left"}"#).unwrap();
        d.ensure_screens(&[
            (r"\\.\DISPLAY1".to_string(), false),
            (r"\\.\DISPLAY2".to_string(), true),
        ]);
        assert!(!d.screen_or_default(r"\\.\DISPLAY1").enabled);
        assert!(d.screen_or_default(r"\\.\DISPLAY2").enabled);
        assert_eq!(d.screen_or_default(r"\\.\DISPLAY2").position, DockPosition::Left);
    }

    #[test]
    fn per_screen_settings_roundtrip_in_config_and_rudo() {
        let mut c = Config::default();
        c.theme = Theme::Custom;
        c.custom_bg = "#123456".into();
        c.screens.push(ScreenSetting {
            device: r"\\.\DISPLAY1".into(),
            enabled: true,
            position: DockPosition::Top,
            radius_top_left: 0.0,
            radius_top_right: 6.0,
            radius_bottom_right: 18.0,
            radius_bottom_left: 30.0,
        });
        c.screens.push(ScreenSetting {
            device: r"\\.\DISPLAY2".into(),
            enabled: true,
            position: DockPosition::Right,
            radius_top_left: 40.0,
            ..Default::default()
        });
        let text = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back.screens.len(), 2);
        assert_eq!(back.screens[0].position, DockPosition::Top);
        assert_eq!(back.screens[0].radii(), [0.0, 6.0, 18.0, 30.0]);
        assert_eq!(back.screens[1].position, DockPosition::Right);
        assert_eq!(back.screens[1].radii(), [40.0, 17.0, 17.0, 17.0]);
        assert_eq!(back.custom_bg, "#123456");
        assert_eq!(back.theme, Theme::Custom);

        // .rudo : les réglages par écran et la couleur personnalisée voyagent ensemble.
        let doc = make_rudo(&c, true, false);
        let json = serde_json::to_string(&doc).unwrap();
        let parsed: RudoFile = serde_json::from_str(&json).unwrap();
        let mut target = Config::default();
        let (style, items) = apply_rudo(&mut target, &parsed);
        assert!(style && !items);
        assert_eq!(target.theme, Theme::Custom);
        assert_eq!(target.custom_bg, "#123456");
        assert_eq!(target.screens, c.screens);
        // Ancien .rudo sans `screens` : les écrans sont reconstruits depuis position/displays.
        let old: RudoFile = serde_json::from_str(
            r#"{"format":"rustdock-rudo","scope":"style","style":{"icon_size":54.0,"zoom":1.85,"zoom_radius":2.5,"spacing":10.0,"edge_margin":0.0,"position":"left","auto_hide":false,"auto_hide_delay_ms":650,"show_labels":true,"lock_items":false,"theme":"dark","background_opacity":0.9,"start_on_login":false,"displays":[]}}"#,
        )
        .unwrap();
        let mut t2 = Config::default();
        let (style, _) = apply_rudo(&mut t2, &old);
        assert!(style);
        assert!(t2.screens.is_empty());
        t2.ensure_screens(&[(r"\\.\DISPLAY1".to_string(), true)]);
        assert_eq!(t2.screen_or_default(r"\\.\DISPLAY1").position, DockPosition::Left);
        assert!(t2.screen_or_default(r"\\.\DISPLAY1").enabled);
    }

    #[test]
    fn rudo_full_export_roundtrips_everything() {
        let cfg = sample_cfg();
        let doc = make_rudo(&cfg, true, true);
        assert_eq!(doc.scope, "all");
        let text = serde_json::to_string(&doc).unwrap();
        let parsed: RudoFile = serde_json::from_str(&text).unwrap();
        let mut target = Config::default();
        let (style, items) = apply_rudo(&mut target, &parsed);
        assert!(style && items);
        assert_eq!(target.items.len(), 2);
        assert_eq!(target.items[1].path, r"C:\Windows\System32\cmd.exe");
        assert_eq!(target.theme, Theme::Custom);
        assert_eq!(target.zoom, cfg.zoom);
        assert!(target.auto_hide);
    }

    #[test]
    fn rudo_rejects_foreign_or_empty_documents() {
        let mut target = Config::default();
        let mut doc = make_rudo(&target, true, true);
        doc.format = "autre-format".into();
        assert_eq!(apply_rudo(&mut target, &doc), (false, false));
        let empty = RudoFile {
            format: RUDO_FORMAT.into(),
            scope: String::new(),
            style: None,
            items: None,
        };
        assert_eq!(apply_rudo(&mut target, &empty), (false, false));
        // un fichier JSON quelconque ne se désérialise pas en RudoFile valide
        assert!(serde_json::from_str::<RudoFile>(r#"{"hello": 1}"#)
            .map(|d| apply_rudo(&mut target, &d))
            .unwrap_or((false, false))
            == (false, false));
    }

    fn item(path: &str) -> DockItem {
        DockItem::new(path, None)
    }

    #[test]
    fn indicator_defaults_to_none_and_inner_and_roundtrips() {
        let c = Config::default();
        assert_eq!(c.indicator_style, IndicatorStyle::None);
        assert_eq!(c.indicator_side, IndicatorSide::Inner);
        let parsed: Config = serde_json::from_str(r#"{"items":[]}"#).unwrap();
        assert_eq!(parsed.indicator_style, IndicatorStyle::None);
        assert_eq!(parsed.indicator_side, IndicatorSide::Inner);
        let mut c2 = Config::default();
        c2.indicator_style = IndicatorStyle::Bar;
        c2.indicator_side = IndicatorSide::Edge;
        let doc = make_rudo(&c2, true, false);
        let text = serde_json::to_string(&doc).unwrap();
        let parsed: RudoFile = serde_json::from_str(&text).unwrap();
        let mut target = Config::default();
        apply_rudo(&mut target, &parsed);
        assert_eq!(target.indicator_style, IndicatorStyle::Bar);
        assert_eq!(target.indicator_side, IndicatorSide::Edge);
        // Ancien .rudo sans ces champs : valeurs par défaut (aucun / intérieur).
        let old: RudoFile = serde_json::from_str(
            r#"{"format":"rustdock-rudo","scope":"style","style":{"icon_size":54.0,"zoom":1.85,"zoom_radius":2.5,"spacing":10.0,"edge_margin":0.0,"position":"bottom","auto_hide":false,"auto_hide_delay_ms":650,"show_labels":true,"lock_items":false,"theme":"dark","background_opacity":0.9,"start_on_login":false}}"#,
        )
        .unwrap();
        let mut t2 = Config::default();
        t2.indicator_style = IndicatorStyle::Dot;
        apply_rudo(&mut t2, &old);
        assert_eq!(t2.indicator_style, IndicatorStyle::None);
        assert_eq!(t2.indicator_side, IndicatorSide::Inner);
    }

    #[test]
    fn dock_level_defaults_to_background_and_roundtrips() {
        let c = Config::default();
        assert_eq!(c.dock_level, DockLevel::Bottom);
        let json = r#"{"items":[],"icon_size":54.0}"#;
        let parsed: Config = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.dock_level, DockLevel::Bottom);
        let json = r#"{"dock_level":"top"}"#;
        let parsed: Config = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.dock_level, DockLevel::Top);
        let mut c2 = Config::default();
        c2.dock_level = DockLevel::Top;
        let doc = make_rudo(&c2, true, false);
        let text = serde_json::to_string(&doc).unwrap();
        let parsed: RudoFile = serde_json::from_str(&text).unwrap();
        let mut target = Config::default();
        apply_rudo(&mut target, &parsed);
        assert_eq!(target.dock_level, DockLevel::Top);
    }

    #[test]
    fn shared_apps_is_default_and_independent_lists_move_apps() {
        let a = r"\\.\DISPLAY1";
        let b = r"\\.\DISPLAY2";
        let mut c = Config::default();
        c.items = vec![item("a.exe"), item("b.exe"), item("c.exe")];
        c.disabled_items = vec![item("d.exe")];
        assert!(c.shared_apps);
        let devices = vec![a.to_string(), b.to_string()];
        c.enable_independent_apps(&devices);
        assert!(!c.shared_apps);
        // Chaque écran démarre avec une copie de la liste commune affichée.
        assert_eq!(c.items_ref(a).len(), 3);
        assert_eq!(c.items_ref(b).len(), 3);
        // Catalogue de l'écran A : 3 affichées + d.exe décochée.
        let cat = c.apps_catalog(a);
        assert_eq!(cat.len(), 4);
        assert_eq!(c.off_catalog(a).len(), 1);
        // Désactiver b.exe sur A ne touche pas B.
        assert_eq!(c.toggle_app_in_scope(a, 1), Some(false));
        assert_eq!(
            c.items_ref(a).iter().map(|i| i.path.as_str()).collect::<Vec<_>>(),
            vec!["a.exe", "c.exe"]
        );
        assert_eq!(c.items_ref(b).len(), 3);
        // Activer b.exe sur B... elle y est déjà ; on la désactive puis on la déplace vers A.
        assert_eq!(c.toggle_app_in_scope(b, 1), Some(false));
        let cat_a = c.apps_catalog(a);
        let pos_b = cat_a.iter().position(|i| i.path == "b.exe").unwrap();
        assert_eq!(c.toggle_app_in_scope(a, pos_b), Some(true));
        // b.exe est maintenant sur A (déplacée), plus sur B.
        assert!(c.items_ref(a).iter().any(|i| i.path == "b.exe"));
        assert!(!c.items_ref(b).iter().any(|i| i.path == "b.exe"));
        // a.exe reste sur B (les autres applications ne bougent pas).
        assert!(c.items_ref(b).iter().any(|i| i.path == "a.exe"));
        // Ajout sur A : catalogue + liste de A uniquement.
        let idx = c.add_item_scoped(a, item("e.exe"), None);
        assert_eq!(idx, c.items_ref(a).len() - 1);
        assert!(c.items_ref(a).iter().any(|i| i.path == "e.exe"));
        assert!(!c.items_ref(b).iter().any(|i| i.path == "e.exe"));
        assert!(c.apps_catalog(b).iter().any(|i| i.path == "e.exe"));
        // Retour au mode partagé depuis A : la liste de A devient la liste commune,
        // le reste du catalogue passe en masqué.
        c.enable_shared_apps(a);
        assert!(c.shared_apps);
        let enabled: Vec<&str> = c.items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(enabled, vec!["a.exe", "c.exe", "b.exe", "e.exe"]);
        let disabled: Vec<&str> = c.disabled_items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(disabled, vec!["d.exe"]);
        // Perturbation du toggle en mode partagé (comme avant).
        let cat = c.apps_catalog("");
        assert_eq!(cat.len(), 5);
        let pos_d = cat.iter().position(|i| i.path == "d.exe").unwrap();
        assert_eq!(c.toggle_app_in_scope("", pos_d), Some(true));
        assert_eq!(c.items.last().unwrap().path, "d.exe");
        assert!(c.disabled_items.is_empty());
        // Repasser en indépendant repart de la liste commune courante : les anciennes
        // listes par écran devenues obsolètes ne réapparaissent pas (pas de config perdue).
        c.enable_independent_apps(&devices);
        assert_eq!(c.items_ref(a).len(), 5); // copie de la liste commune [a, c, b, e, d]
        assert_eq!(c.items_ref(b).len(), 5);
        c.screen_apps.retain(|sa| !sa.device.eq_ignore_ascii_case(b));
        c.ensure_screen_apps(&devices);
        assert_eq!(c.items_ref(b).len(), c.items.len()); // copie de la liste commune (5)
        assert_eq!(c.items_ref(a).len(), 5);
        // Une personnalisation par écran reste indépendante tant qu'on ne repasse pas
        // par le mode partagé.
        let idx = c.add_item_scoped(b, item("f.exe"), None);
        assert_eq!(idx, c.items_ref(b).len() - 1);
        assert!(!c.items_ref(a).iter().any(|i| i.path == "f.exe"));
    }

    #[test]
    fn mode_switch_preserves_groups_and_separators() {
        let mut c = Config::default();
        let mut g1 = item("");
        g1.name = Some("Groupe A".into());
        g1.children = Some(vec![item("a.exe")]);
        let mut g2 = item("");
        g2.name = Some("Groupe B".into());
        g2.children = Some(vec![item("b.exe")]);
        c.items = vec![
            item("x.exe"),
            g1,
            DockItem::separator(),
            g2,
            DockItem::separator(),
            item("y.exe"),
        ];
        let devices = vec![r"\\.\DISPLAY1".to_string()];
        c.enable_independent_apps(&devices);
        let dev = devices[0].as_str();
        assert_eq!(c.items_ref(dev).len(), 6);
        assert_eq!(c.items_ref(dev).iter().filter(|i| i.separator).count(), 2);
        // Retour en mode partagé : les 2 groupes et les 2 séparateurs doivent survivre.
        c.enable_shared_apps(dev);
        assert!(c.shared_apps);
        let desc: Vec<&str> = c
            .items
            .iter()
            .map(|i| {
                if i.separator {
                    "SEP"
                } else if i.children.is_some() {
                    i.name.as_deref().unwrap_or("?")
                } else {
                    i.path.as_str()
                }
            })
            .collect();
        assert_eq!(
            desc,
            vec!["x.exe", "Groupe A", "SEP", "Groupe B", "SEP", "y.exe"]
        );
        assert!(c.disabled_items.is_empty());
        // Le catalogue d'applications n'inclut jamais les séparateurs.
        assert!(c.apps_catalog("").iter().all(|i| !i.separator));
        // Un séparateur ajouté sur un dock indépendant ne pollue pas le catalogue commun.
        c.enable_independent_apps(&devices);
        let before = c.items.len();
        let idx = c.add_item_scoped(dev, DockItem::separator(), None);
        assert_eq!(idx, c.items_ref(dev).len() - 1);
        assert_eq!(c.items.len(), before);
        assert_eq!(c.items_ref(dev).iter().filter(|i| i.separator).count(), 3);
        // Et il survit lui aussi au retour en mode partagé.
        c.enable_shared_apps(dev);
        assert_eq!(c.items.iter().filter(|i| i.separator).count(), 3);
        assert_eq!(c.items.len(), 7);
    }

    #[test]
    fn embedded_default_config_is_valid_and_used_at_first_launch() {
        let c = default_config();
        assert_eq!(c.icon_size, 50.0);
        assert_eq!(c.zoom, 1.8);
        assert_eq!(c.zoom_radius, 3.0);
        assert_eq!(c.position, DockPosition::Top);
        assert!(!c.show_labels);
        assert!(!c.auto_hide);
        assert_eq!(c.indicator_side, IndicatorSide::Edge);
        assert_eq!(c.indicator_style, IndicatorStyle::None);
        assert_eq!(c.background_opacity, 0.5);
        assert!(c.start_on_login);
        assert_eq!(c.language, Language::Fr);
        assert_eq!(c.dock_level, DockLevel::Bottom);
        assert!(c.screens.iter().any(|s| s.enabled));
        let dis = c.screens.iter().find(|s| s.enabled).unwrap();
        assert_eq!(dis.radius_top_left, 20.0);
        assert_eq!(dis.radius_bottom_right, 20.0);
        assert_eq!(c.items.len(), 18);
        assert!(c.items[0].start_menu);
        assert!(c.items[1].separator);
        assert!(c.items.last().unwrap().clock);
        let group = c.items.iter().find(|i| i.children.is_some()).unwrap();
        assert_eq!(group.name.as_deref(), Some("Windows App"));
        assert_eq!(group.children.as_ref().unwrap().len(), 12);
        assert!(c.items.iter().any(|i| i.path.eq_ignore_ascii_case("shell:RecycleBinFolder")));
        // Les chemins du menu Démarrer sont adaptés au compte courant (%APPDATA%).
        let mut all: Vec<&DockItem> = c.items.iter().collect();
        if let Some(k) = group.children.as_ref() {
            all.extend(k.iter());
        }
        let appdata = std::env::var("APPDATA").unwrap_or_default();
        let mut adapted = 0;
        for it in all {
            if it.path.to_ascii_lowercase().contains("\\appdata\\roaming\\") {
                assert!(it.path.to_ascii_lowercase().starts_with(&appdata.to_ascii_lowercase()));
                adapted += 1;
            }
        }
        assert!(adapted >= 3, "chemins %APPDATA% attendus dans le groupe et la liste");
        // Premier lancement dans un dossier vide : la config par défaut est utilisée telle quelle.
        let dir = std::env::temp_dir().join(format!(
            "rustdock-test-default-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let loaded = load_or_default(&dir);
        assert_eq!(loaded.items.len(), 18);
        assert!(loaded.items[0].start_menu);
        assert_eq!(loaded.icon_size, 50.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clock_and_start_menu_survive_mode_switch_and_are_not_apps() {
        let mut c = Config::default();
        c.items = vec![
            DockItem::start_menu(),
            item("a.exe"),
            DockItem::clock(),
            DockItem::separator(),
            item("b.exe"),
        ];
        let devices = vec![r"\\.\DISPLAY1".to_string()];
        let dev = devices[0].as_str();
        c.enable_independent_apps(&devices);
        assert_eq!(c.items_ref(dev).len(), 5);
        assert_eq!(c.items_ref(dev).iter().filter(|i| i.clock).count(), 1);
        assert_eq!(c.items_ref(dev).iter().filter(|i| i.start_menu).count(), 1);
        c.enable_shared_apps(dev);
        assert_eq!(c.items.len(), 5);
        assert_eq!(c.items.iter().filter(|i| i.clock).count(), 1);
        assert_eq!(c.items.iter().filter(|i| i.start_menu).count(), 1);
        assert!(c.disabled_items.is_empty());
        let cat = c.apps_catalog("");
        assert!(cat.iter().all(|i| !i.clock && !i.start_menu && !i.separator));
        // Ajout d'une horloge sur un dock indépendant : pas dans le catalogue commun.
        c.enable_independent_apps(&devices);
        let before = c.items.len();
        c.add_item_scoped(dev, DockItem::clock(), None);
        assert_eq!(c.items.len(), before);
        assert_eq!(c.items_ref(dev).iter().filter(|i| i.clock).count(), 2);
        assert_eq!(DockItem::clock().display_name(), "Horloge");
        assert_eq!(DockItem::start_menu().display_name(), "Démarrer");
    }

    #[test]
    fn group_item_children_roundtrip_and_edit_children() {
        let mut g = item("");
        g.name = Some("Bureautique".into());
        g.icon = Some(r"C:\icons\bureau.png".into());
        g.children = Some(vec![
            DockItem::new(r"C:\Office\writer.exe", Some("Writer".into())),
            DockItem::new(r"C:\Office\calc.exe", Some("Calc".into())),
        ]);
        assert!(g.children.is_some());
        assert_eq!(g.display_name(), "Bureautique");
        let text = serde_json::to_string(&g).unwrap();
        let back: DockItem = serde_json::from_str(&text).unwrap();
        assert!(back.children.is_some());
        assert_eq!(back.children.as_ref().unwrap().len(), 2);
        assert_eq!(back.children.as_ref().unwrap()[1].display_name(), "Calc");
        assert_eq!(back.icon.as_deref(), Some(r"C:\icons\bureau.png"));
        // Un groupe vide reste un groupe (children: Some(vec![])).
        let empty: DockItem = serde_json::from_str(r#"{"path":"","name":"Vide","children":[]}"#).unwrap();
        assert!(empty.children.is_some());
        assert!(empty.children.as_ref().unwrap().is_empty());
        // Une application normale n'a pas de champ children sérialisé.
        let app = item("a.exe");
        assert!(app.children.is_none());
        assert!(!serde_json::to_string(&app).unwrap().contains("children"));
    }

    #[test]
    fn icons_shared_by_default_and_scoped_per_screen() {
        let mut c = Config::default();
        assert!(c.shared_icons, "mêmes icônes partout par défaut");
        assert!(c.screen_icons.is_empty());
        assert_eq!(c.icons_scoped(r"\\.\DISPLAY1"), c.icons_global());

        // Passage en mode indépendant : chaque écran reçoit une copie des réglages communs.
        let d1 = r"\\.\DISPLAY1".to_string();
        let d2 = r"\\.\DISPLAY2".to_string();
        c.spacing = 14.0;
        c.enable_independent_icons(&[d1.clone(), d2.clone()]);
        assert!(!c.shared_icons);
        assert_eq!(c.screen_icons.len(), 2);
        assert_eq!(c.icons_scoped(&d1).spacing, 14.0);
        assert_eq!(c.icons_scoped(&d2).zoom, c.zoom);

        // Modification d'un seul champ sur l'écran 2 uniquement.
        c.set_icon_field_scoped(&d2, 1, 2.4);
        c.set_icon_field_scoped(&d1, 3, 4.0);
        assert!((c.icons_scoped(&d2).zoom - 2.4).abs() < 1e-6);
        assert!((c.icons_scoped(&d1).zoom - c.zoom).abs() < 1e-6);
        assert!((c.icons_scoped(&d1).spacing - 4.0).abs() < 1e-6);
        assert!((c.icons_scoped(&d2).spacing - 14.0).abs() < 1e-6);
        // Les réglages communs (mode partagé) n'ont pas bougé.
        assert!((c.zoom - Config::default().zoom).abs() < 1e-6);

        // Un écran inconnu retombe sur les réglages communs (sans être créé par la lecture).
        assert_eq!(c.icons_scoped(r"\\.\DISPLAY9"), c.icons_global());

        // Sérialisation JSON : les réglages par écran sont conservés.
        let text = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert!(!back.shared_icons);
        assert_eq!(back.screen_icons.len(), 2);
        assert!((back.icons_scoped(&d2).zoom - 2.4).abs() < 1e-6);

        // Retour au mode partagé : les réglages de l'écran choisi deviennent communs.
        c.enable_shared_icons(&d2);
        assert!(c.shared_icons);
        assert!((c.zoom - 2.4).abs() < 1e-6);
        assert!((c.spacing - 14.0).abs() < 1e-6);
        assert_eq!(c.icons_scoped(&d1), c.icons_global());

        // ensure_screen_icons n'ajoute rien en mode partagé, complète en mode indépendant.
        c.ensure_screen_icons(&[r"\\.\DISPLAY3".to_string()]);
        assert_eq!(c.screen_icons.len(), 2);
        c.enable_independent_icons(&[d1.clone()]);
        c.ensure_screen_icons(&[r"\\.\DISPLAY3".to_string()]);
        assert_eq!(c.screen_icons.len(), 3);
        assert_eq!(c.icons_scoped(r"\\.\DISPLAY3").zoom, c.zoom);
    }

    #[test]
    fn old_json_without_icon_and_hotkey_fields_gets_defaults() {
        let c: Config = serde_json::from_str(r#"{ "icon_size": 60.0, "theme": "dark" }"#).unwrap();
        assert!(c.shared_icons);
        assert!(c.screen_icons.is_empty());
        assert!(!c.auto_hide_full);
        assert_eq!(c.show_hotkey, DEFAULT_SHOW_HOTKEY);
        // Un ancien .rudo sans ces champs se charge aussi avec les valeurs par défaut.
        let old: RudoStyle = serde_json::from_str(
            r#"{"icon_size":54.0,"zoom":1.85,"zoom_radius":2.5,"spacing":10.0,"edge_margin":0.0,"position":"bottom","auto_hide":false,"auto_hide_delay_ms":650,"show_labels":true,"lock_items":false,"theme":"dark","background_opacity":0.9,"start_on_login":false,"displays":[]}"#,
        )
        .unwrap();
        assert!(old.shared_icons);
        assert!(!old.auto_hide_full);
        assert_eq!(old.show_hotkey, DEFAULT_SHOW_HOTKEY);
    }

    #[test]
    fn icon_and_hotkey_style_roundtrip_in_rudo() {
        let mut c = sample_cfg();
        c.enable_independent_icons(&[r"\\.\DISPLAY1".to_string(), r"\\.\DISPLAY2".to_string()]);
        c.set_icon_field_scoped(r"\\.\DISPLAY2", 0, 80.0);
        c.auto_hide_full = true;
        c.show_hotkey = "ctrl+shift+f9".into();
        let doc = make_rudo(&c, true, false);
        let json = serde_json::to_string(&doc).unwrap();
        let parsed: RudoFile = serde_json::from_str(&json).unwrap();
        let mut target = Config::default();
        let (style, items) = apply_rudo(&mut target, &parsed);
        assert!(style && !items);
        assert!(!target.shared_icons);
        assert_eq!(target.screen_icons.len(), 2);
        assert!((target.icons_scoped(r"\\.\DISPLAY2").icon_size - 80.0).abs() < 1e-6);
        assert!(target.auto_hide_full);
        assert_eq!(target.show_hotkey, "ctrl+shift+f9");
    }

    #[test]
    fn hotkey_parse_canonical_display_and_sanitize() {
        // Défaut : Win + Alt (deux modificateurs, sans touche).
        let hk = Hotkey::parse("win+alt").unwrap();
        assert!(hk.valid());
        assert!(hk.win && hk.alt && !hk.ctrl && !hk.shift && hk.key.is_none());
        assert_eq!(hk.canonical(), "win+alt");
        assert_eq!(hk.display(Language::Fr), "Win + Alt");
        assert_eq!(hk.display(Language::En), "Win + Alt");

        // Touche + modificateur.
        let hk = Hotkey::parse(" Alt + Ctrl + D ").unwrap();
        assert_eq!(hk.canonical(), "ctrl+alt+d");
        assert_eq!(hk.display(Language::Fr), "Ctrl + Alt + D");
        let hk = Hotkey::parse("maj+win+f9").unwrap();
        assert_eq!(hk.canonical(), "win+shift+f9");
        assert_eq!(hk.display(Language::Fr), "Win + Maj + F9");
        assert_eq!(hk.display(Language::En), "Win + Shift + F9");
        let hk = Hotkey::parse("ctrl+space").unwrap();
        assert_eq!(hk.canonical(), "ctrl+space");
        assert_eq!(hk.display(Language::Fr), "Ctrl + Espace");

        // Combinaisons invalides ou incomplètes.
        assert!(Hotkey::parse("alt").is_none(), "un seul modificateur sans touche");
        assert!(Hotkey::parse("d").is_none(), "aucun modificateur");
        assert!(Hotkey::parse("win+alt+é").is_none());
        assert!(Hotkey::parse("").is_none());
        // Deux touches ne sont pas acceptées.
        assert!(Hotkey::parse("ctrl+a+b").is_none());
        // Trois modificateurs seuls : valide.
        assert_eq!(Hotkey::parse("ctrl+alt+shift").unwrap().canonical(), "ctrl+alt+shift");
        // Touches spéciales.
        for (txt, canon) in [
            ("ctrl+pgdn", "ctrl+pagedown"),
            ("ctrl+page_up", "ctrl+pageup"),
            ("ctrl+suppr", "ctrl+delete"),
            ("ctrl+inser", "ctrl+insert"),
            ("ctrl+orig", "ctrl+home"),
            ("ctrl+fin", "ctrl+end"),
            ("ctrl+gauche", "ctrl+left"),
            ("ctrl+haut", "ctrl+up"),
            ("ctrl+droite", "ctrl+right"),
            ("ctrl+bas", "ctrl+down"),
        ] {
            assert_eq!(Hotkey::parse(txt).unwrap().canonical(), canon, "{txt}");
        }

        // sanitize : une valeur invalide revient au raccourci par défaut.
        let mut c = Config::default();
        c.show_hotkey = "n'importe quoi".into();
        c.sanitize();
        assert_eq!(c.show_hotkey, DEFAULT_SHOW_HOTKEY);
        c.show_hotkey = "Shift+CTRL+F1".into();
        c.sanitize();
        assert_eq!(c.show_hotkey, "ctrl+shift+f1");
    }
}
