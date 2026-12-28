//! Fenêtre de paramètres : vraie fenêtre Windows (cadre classique), fond uni #141414,
//! 6 onglets (Général, Icône, Position, Style, Applications, À propos), palette neutre
//! blanc/gris, interface français / anglais, sauvegarde / import `.rudo`, gestion des
//! applications (interrupteurs, suggestions du menu Démarrer, recherche système).

use std::ffi::c_void;
use std::mem::size_of;

use tiny_skia::{Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::*;

use crate::config::{
    Config, DockItem, DockLevel, DockPosition, IndicatorSide, IndicatorStyle, Language,
    ScreenSetting, Theme, MAX_CORNER_RADIUS,
};
use crate::render::{self, Align, Renderer};
use crate::update::{UpdateStatus, CURRENT_VERSION};
use crate::util::pick;

// ---------------------------------------------------------------------------
// Dimensions (pixels logiques, multipliés par l'échelle DPI)
// ---------------------------------------------------------------------------

pub const WIN_W: f32 = 680.0;
pub const WIN_H: f32 = 740.0;

const M: f32 = 28.0;
const RIGHT: f32 = 652.0;

const BG: [u8; 4] = [20, 20, 20, 255]; // #141414
const TXT: [u8; 4] = [242, 243, 245, 255];
const DIM: [u8; 4] = [160, 164, 172, 255];
const FAINT: [u8; 4] = [116, 120, 128, 255];
// Palette neutre : blanc -> gris clair.
const ACCENT: [u8; 4] = [244, 245, 247, 255];
const ACCENT2: [u8; 4] = [178, 182, 190, 255];

// Onglets (6) : largeurs ajustées aux libellés, réparties sur toute la largeur.
const TAB_X0: f32 = 42.0;
const TAB_Y: f32 = 8.0;
const TAB_H: f32 = 42.0;
const TAB_GAP: f32 = 6.0;
const TAB_WIDTHS: [f32; 6] = [96.0, 80.0, 96.0, 80.0, 128.0, 100.0];
const TABS_SEP_Y: f32 = 62.0;
const TAB_UNDERLINE_Y: f32 = 54.0;

// Sliders
const SLIDER_X0: f32 = M;
const SLIDER_X1: f32 = RIGHT;
const SLIDER_W: f32 = SLIDER_X1 - SLIDER_X0;

// Interrupteurs (onglet Général) - « Démarrer avec Windows » en premier.
// Lignes compactes (46 px) pour laisser la place au délai, au masquage complet et au
// raccourci clavier global lorsque « Masquer automatiquement » est activé.
const TOGGLE_ROW: f32 = 52.0;
const GEN_TOGGLE_ROW: f32 = 44.0;
const GEN_TOGGLE_Y0: f32 = 260.0;
const TOGGLE_W: f32 = 54.0;
const TOGGLE_H: f32 = 30.0;

/// Ordonnée (logique) du haut d'une ligne d'interrupteur de l'onglet Général.
pub fn general_toggle_row_y(i: usize) -> f32 {
    GEN_TOGGLE_Y0 + i as f32 * GEN_TOGGLE_ROW
}

/// Disposition dynamique du bas de l'onglet Général (visible si « Masquer
/// automatiquement » est coché) : curseur de délai, interrupteur de masquage complet
/// (poignée comprise) et champ du raccourci clavier global.
#[derive(Debug, Clone, Copy)]
pub struct GeneralLayout {
    pub delay_row_y: f32,
    pub delay_note_y: f32,
    pub full_toggle_y: f32,
    pub hotkey_row_y: f32,
    pub hotkey_rect: (f32, f32, f32, f32),
    pub hotkey_hint_y: f32,
}

pub fn general_layout() -> GeneralLayout {
    let toggles_end = general_toggle_row_y(5) + GEN_TOGGLE_ROW;
    let delay_row_y = toggles_end + 6.0;
    let delay_note_y = delay_row_y + 80.0;
    let full_toggle_y = delay_row_y + 88.0;
    let hotkey_row_y = full_toggle_y + GEN_TOGGLE_ROW + 2.0;
    GeneralLayout {
        delay_row_y,
        delay_note_y,
        full_toggle_y,
        hotkey_row_y,
        hotkey_rect: (RIGHT - 320.0, hotkey_row_y, 320.0, 38.0),
        hotkey_hint_y: hotkey_row_y + 56.0,
    }
}

// Langue (onglet Général, en haut) : menu déroulant
const LANG_COMBO_RECT: (f32, f32, f32, f32) = (M, 96.0, 300.0, 36.0);
const LANG_LIST_RECT: (f32, f32, f32, f32) = (M, 138.0, 300.0, 84.0);

fn lang_item_rect(i: usize) -> (f32, f32, f32, f32) {
    (M + 4.0, 141.0 + i as f32 * 39.0, 292.0, 36.0)
}

// Configuration .rudo (onglet Général) : 2 boutons seulement
const SAVE_RECT: (f32, f32, f32, f32) = (M, 168.0, 300.0, 38.0);
const IMPORT_RECT: (f32, f32, f32, f32) = (M + 324.0, 168.0, 300.0, 38.0);

// Boîte de dialogue de choix (sauvegarde / import)
const MODAL_W: f32 = 460.0;
const MODAL_BTN_H: f32 = 46.0;
const MODAL_BTN_GAP: f32 = 10.0;
const MODAL_HEADER_H: f32 = 112.0;

// Onglet Applications : mode (mêmes applications partout / une liste par écran)
pub const APP_LIST_Y: f32 = 162.0;
pub const APP_LIST_Y_INDEPENDENT: f32 = 202.0;
pub const APP_ROW_H: f32 = 50.0;
pub const APP_VISIBLE: usize = 7;
const APP_MODE_Y: f32 = 108.0;
const APP_MODE_H: f32 = 40.0;
const APP_MODE_GAP: f32 = 12.0;
const APP_MODE_W: f32 = (RIGHT - M - APP_MODE_GAP) / 2.0;
const APP_CHIP_Y: f32 = 158.0;
const APP_BTN_GAP: f32 = 8.0;
const APP_BTN_W3: f32 = (RIGHT - M - 2.0 * APP_BTN_GAP) / 3.0;
const APP_BTN_H: f32 = 34.0;
const APP_ROW1_Y: f32 = 588.0;
const APP_ROW2_Y: f32 = 628.0;
const APP_ROW3_Y: f32 = 668.0;
const APP_COL2_X: f32 = M + APP_BTN_W3 + APP_BTN_GAP;
const APP_COL3_X: f32 = M + 2.0 * (APP_BTN_W3 + APP_BTN_GAP);
const APP_ADD_OPEN_RECT: (f32, f32, f32, f32) = (M, APP_ROW1_Y, APP_BTN_W3, APP_BTN_H);
const APP_ADD_FOLDER_RECT: (f32, f32, f32, f32) = (APP_COL2_X, APP_ROW1_Y, APP_BTN_W3, APP_BTN_H);
const APP_CREATE_GROUP_RECT: (f32, f32, f32, f32) = (APP_COL3_X, APP_ROW1_Y, APP_BTN_W3, APP_BTN_H);
const APP_ADD_BROWSE_RECT: (f32, f32, f32, f32) = (M, APP_ROW2_Y, APP_BTN_W3, APP_BTN_H);
const APP_ADD_START_RECT: (f32, f32, f32, f32) = (APP_COL2_X, APP_ROW2_Y, APP_BTN_W3, APP_BTN_H);
const APP_ADD_CLOCK_RECT: (f32, f32, f32, f32) = (APP_COL3_X, APP_ROW2_Y, APP_BTN_W3, APP_BTN_H);
const APP_ADD_SEPARATOR_RECT: (f32, f32, f32, f32) = (M, APP_ROW3_Y, RIGHT - M, APP_BTN_H);

/// Boutons d'action d'une ligne d'application : (engrenage « modifier », croix « retirer »).
pub fn app_row_action_rects(local: usize, list_y: f32) -> ((f32, f32, f32, f32), (f32, f32, f32, f32)) {
    let cy = list_y + local as f32 * APP_ROW_H + (APP_ROW_H - 30.0) * 0.5;
    let x = (RIGHT - 34.0, cy, 32.0, 30.0);
    let gear = (RIGHT - 34.0 - 38.0, cy, 32.0, 30.0);
    (gear, x)
}

/// Zone de la poignée « glisser pour réordonner » à gauche d'une ligne de l'onglet
/// Applications (carré de 24 px, centré verticalement sur la ligne).
pub fn app_row_drag_rect(local: usize, list_y: f32) -> (f32, f32, f32, f32) {
    let ry = list_y + local as f32 * APP_ROW_H;
    (M - 4.0, ry + 8.0, 24.0, APP_ROW_H - 16.0)
}

/// Colonne où sont dessinées les icônes et les textes dans une ligne d'application
/// (décalées à droite pour laisser la place à la poignée de réordonnancement).
pub const APP_ROW_ICON_X: f32 = M + 26.0;
pub const APP_ROW_TEXT_X: f32 = M + 74.0;

// Boîte « Modifier l'application / le groupe » (champs éditables + applications d'un groupe)
const EDIT_W: f32 = 560.0;
const EDIT_CHILD_H: f32 = 44.0;
pub const EDIT_MODAL_VISIBLE_CHILDREN: usize = 4;
const EDIT_SAVE_LABEL_FR: &str = "Enregistrer";
const EDIT_SAVE_LABEL_EN: &str = "Save";

/// Rectangles des 2 boutons de mode de l'onglet Applications :
/// 0 = mêmes applications partout, 1 = une liste indépendante par écran.
pub fn app_mode_rects() -> [(f32, f32, f32, f32); 2] {
    let mut out = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 2];
    for (i, r) in out.iter_mut().enumerate() {
        *r = (M + i as f32 * (APP_MODE_W + APP_MODE_GAP), APP_MODE_Y, APP_MODE_W, APP_MODE_H);
    }
    out
}

/// Ordonnée du haut de la liste des applications selon le mode.
pub fn app_list_y(independent: bool) -> f32 {
    if independent {
        APP_LIST_Y_INDEPENDENT
    } else {
        APP_LIST_Y
    }
}

// Boîte de dialogue « Ajouter une application » (suggestions + recherche)
const ADD_MODAL_W: f32 = 540.0;
pub const ADD_MODAL_VISIBLE: usize = 7;
const ADD_ROW_H: f32 = 48.0;
/// En-tête de la boîte : titre + barre de recherche + ligne d'information.
const ADD_HEADER_H: f32 = 118.0;
const ADD_SEARCH_H: f32 = 36.0;

fn add_modal_search_rect(card: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    (card.0 + 28.0, card.1 + 46.0, card.2 - 56.0, ADD_SEARCH_H)
}

// Thèmes (onglet Style) : Sombre, Clair, Personnalisé
const THEME_COUNT: usize = 3;
const THEME_Y: f32 = 100.0;
const THEME_H: f32 = 76.0;
const THEME_GAP: f32 = 10.0;
const THEME_W: f32 = (RIGHT - M - (THEME_COUNT as f32 - 1.0) * THEME_GAP) / THEME_COUNT as f32;
// Thème « Personnalisé » : mode une couleur / dégradé, puis couleur(s)
const CUSTOM_MODE_Y: f32 = 184.0;
const CUSTOM_MODE_H: f32 = 34.0;
const CUSTOM_GAP: f32 = 8.0;
const CUSTOM_COLOR_Y: f32 = 224.0;
const CUSTOM_COLOR_H: f32 = 38.0;
const STYLE_CORNER_STEP: f32 = 48.0;
const STYLE_PLATE_H: f32 = 38.0;

// Écrans (onglet Position) : une ligne à cocher par écran détecté
const SCREEN_LIST_Y: f32 = 108.0;
const SCREEN_ROW_H: f32 = 32.0;
const SCREEN_ROW_GAP: f32 = 4.0;
/// Zone gauche d'une ligne d'écran = case à cocher (afficher / masquer le dock).
const SCREEN_CHECK_ZONE: f32 = 42.0;

pub fn screen_row_rect(i: usize) -> (f32, f32, f32, f32) {
    (
        M,
        SCREEN_LIST_Y + i as f32 * (SCREEN_ROW_H + SCREEN_ROW_GAP),
        RIGHT - M,
        SCREEN_ROW_H,
    )
}

pub fn screen_list_end(n: usize) -> f32 {
    if n == 0 {
        SCREEN_LIST_Y
    } else {
        SCREEN_LIST_Y + n as f32 * (SCREEN_ROW_H + SCREEN_ROW_GAP) - SCREEN_ROW_GAP
    }
}

// Boutons de position (onglet Position) : Bas, Haut, Gauche, Droite
const POS_H: f32 = 56.0;
const POS_GAP: f32 = 12.0;
const POS_W: f32 = (RIGHT - M - 3.0 * POS_GAP) / 4.0;

/// Ordonnée (baseline) du titre « POSITION À L'ÉCRAN », sous la liste des écrans.
pub fn pos_section_y(n_screens: usize) -> f32 {
    screen_list_end(n_screens.max(1)) + 64.0
}

pub fn pos_buttons_y(n_screens: usize) -> f32 {
    pos_section_y(n_screens) + 16.0
}

pub fn margin_section_y(n_screens: usize) -> f32 {
    pos_buttons_y(n_screens) + POS_H + 30.0
}

pub fn margin_row_y(n_screens: usize) -> f32 {
    margin_section_y(n_screens) + 16.0
}

// Niveau (comme « Level » de RocketDock) : au premier plan ou à l'arrière plan.
const LEVEL_H: f32 = 46.0;
const LEVEL_GAP: f32 = 12.0;

pub fn niveau_section_y(n_screens: usize) -> f32 {
    margin_row_y(n_screens) + 98.0 + 28.0
}

pub fn niveau_buttons_y(n_screens: usize) -> f32 {
    niveau_section_y(n_screens) + 16.0
}

/// Rectangles des 2 boutons de niveau : 0 = Au premier plan, 1 = À l'arrière plan.
pub fn level_button_rects(n_screens: usize) -> [(f32, f32, f32, f32); 2] {
    let w = (RIGHT - M - LEVEL_GAP) / 2.0;
    let y = niveau_buttons_y(n_screens);
    [
        (M, y, w, LEVEL_H),
        (M + w + LEVEL_GAP, y, w, LEVEL_H),
    ]
}

/// Rectangles des 4 boutons de position pour `n_screens` écrans détectés.
pub fn pos_button_rects_for(n_screens: usize) -> [(f32, f32, f32, f32); 4] {
    let y = pos_buttons_y(n_screens);
    let mut out = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 4];
    for (i, r) in out.iter_mut().enumerate() {
        *r = (M + i as f32 * (POS_W + POS_GAP), y, POS_W, POS_H);
    }
    out
}

// Chips de sélection de l'écran à régler (onglet Style, section coins)
const SCREEN_CHIP_H: f32 = 32.0;
const SCREEN_CHIP_GAP: f32 = 8.0;
const SCREEN_CHIP_W: f32 = (RIGHT - M - 4.0 * SCREEN_CHIP_GAP) / 5.0;

pub fn screen_chip_rect_at(i: usize, y: f32) -> (f32, f32, f32, f32) {
    (
        M + i as f32 * (SCREEN_CHIP_W + SCREEN_CHIP_GAP),
        y,
        SCREEN_CHIP_W,
        SCREEN_CHIP_H,
    )
}

/// Disposition dynamique de l'onglet Style : le bloc « Personnalisé » n'apparaît que si
/// le thème Personnalisé est sélectionné, et la couleur de plaque que si l'option
/// « Fond derrière les icônes » est cochée.
#[derive(Debug, Clone)]
pub struct StyleLayout {
    /// Boutons de mode du thème Personnalisé : [une couleur, dégradé].
    pub custom_mode: [(f32, f32, f32, f32); 2],
    /// Lignes de couleur (1 en mode uni, 2 en mode dégradé) ; vide sinon.
    pub custom_colors: Vec<(f32, f32, f32, f32)>,
    pub corners_section_y: f32,
    pub chips_y: f32,
    pub corner_y0: f32,
    pub corner_step: f32,
    pub fond_section_y: f32,
    pub opacity_y: f32,
    pub note_y: f32,
    pub plate_section_y: f32,
    pub plate_color: Option<(f32, f32, f32, f32)>,
}

pub fn style_layout(cfg: &Config) -> StyleLayout {
    let custom = cfg.theme == Theme::Custom;
    let w_half = (RIGHT - M - CUSTOM_GAP) / 2.0;
    let custom_mode = [
        (M, CUSTOM_MODE_Y, w_half, CUSTOM_MODE_H),
        (M + w_half + CUSTOM_GAP, CUSTOM_MODE_Y, w_half, CUSTOM_MODE_H),
    ];
    let mut custom_colors = Vec::new();
    if custom {
        if cfg.custom_gradient {
            custom_colors.push((M, CUSTOM_COLOR_Y, w_half, CUSTOM_COLOR_H));
            custom_colors.push((M + w_half + CUSTOM_GAP, CUSTOM_COLOR_Y, w_half, CUSTOM_COLOR_H));
        } else {
            custom_colors.push((M, CUSTOM_COLOR_Y, RIGHT - M, CUSTOM_COLOR_H));
        }
    }
    let after_theme = if custom {
        CUSTOM_COLOR_Y + CUSTOM_COLOR_H
    } else {
        THEME_Y + THEME_H
    };
    let corners_section_y = after_theme + 22.0;
    let chips_y = corners_section_y + 10.0;
    let corner_y0 = chips_y + SCREEN_CHIP_H + 12.0;
    let corner_step = STYLE_CORNER_STEP;
    let fond_section_y = corner_y0 + 3.0 * corner_step + 55.0 + 22.0;
    let opacity_y = fond_section_y + 12.0;
    let note_y = opacity_y + 80.0;
    let plate_section_y = note_y + 22.0;
    let plate_color = if cfg.icon_plates {
        Some((M, plate_section_y + 10.0, RIGHT - M, STYLE_PLATE_H))
    } else {
        None
    };
    StyleLayout {
        custom_mode,
        custom_colors,
        corners_section_y,
        chips_y,
        corner_y0,
        corner_step,
        fond_section_y,
        opacity_y,
        note_y,
        plate_section_y,
        plate_color,
    }
}

#[allow(dead_code)]
pub fn screen_chip_rect(i: usize) -> (f32, f32, f32, f32) {
    let l = style_layout(&Config::default());
    screen_chip_rect_at(i, l.chips_y)
}

// Onglet Icône : mode « mêmes icônes partout » / « icônes différentes selon l'écran »,
// chips d'écran (mode indépendant), 4 curseurs, options, notes et indicateur.
const ICON_MODE_Y: f32 = 100.0;
const ICON_MODE_H: f32 = 38.0;
const ICON_MODE_GAP: f32 = 12.0;
const ICON_CHIP_Y: f32 = 144.0;
const ICON_SLIDER_STEP: f32 = 56.0;
const ICON_OPT_COUNT: usize = 2;
const IND_BTN_H: f32 = 38.0;
const IND_GAP: f32 = 10.0;
const IND_SIDE_H: f32 = 36.0;

/// Disposition verticale de l'onglet Icône selon le mode d'icônes : en mode
/// « icônes différentes selon l'écran », la rangée de chips d'écran décale le reste.
#[derive(Debug, Clone, Copy)]
pub struct IconLayout {
    pub chips_y: Option<f32>,
    pub sliders_y0: f32,
    pub opt_section_y: f32,
    pub opt_y0: f32,
    pub note_y: f32,
    pub limit_y: f32,
    pub ind_section_y: f32,
    pub ind_btn_y: f32,
    pub ind_side_y: f32,
    pub ind_note_y: f32,
}

pub fn icon_layout(shared_icons: bool) -> IconLayout {
    if shared_icons {
        IconLayout {
            chips_y: None,
            sliders_y0: 144.0,
            opt_section_y: 382.0,
            opt_y0: 392.0,
            note_y: 514.0,
            limit_y: 538.0,
            ind_section_y: 568.0,
            ind_btn_y: 580.0,
            ind_side_y: 626.0,
            ind_note_y: 688.0,
        }
    } else {
        IconLayout {
            chips_y: Some(ICON_CHIP_Y),
            sliders_y0: 186.0,
            opt_section_y: 422.0,
            opt_y0: 432.0,
            note_y: 552.0,
            limit_y: 574.0,
            ind_section_y: 600.0,
            ind_btn_y: 612.0,
            ind_side_y: 656.0,
            ind_note_y: 716.0,
        }
    }
}

/// Rectangles des 2 boutons de mode de l'onglet Icône :
/// 0 = mêmes icônes partout, 1 = icônes différentes selon l'écran.
pub fn icon_mode_rects() -> [(f32, f32, f32, f32); 2] {
    let w = (RIGHT - M - ICON_MODE_GAP) / 2.0;
    [
        (M, ICON_MODE_Y, w, ICON_MODE_H),
        (M + w + ICON_MODE_GAP, ICON_MODE_Y, w, ICON_MODE_H),
    ]
}

/// Ordonnée d'une ligne d'option de l'onglet Icône (0 = fond derrière les icônes,
/// 1 = agrandir le dock au survol) selon le mode d'icônes.
pub fn icon_opt_row_y_for(shared_icons: bool, i: usize) -> f32 {
    icon_layout(shared_icons).opt_y0 + i as f32 * TOGGLE_ROW
}

#[allow(dead_code)]
pub fn icon_opt_row_y(i: usize) -> f32 {
    icon_opt_row_y_for(true, i)
}

/// Ordonnée d'un curseur de l'onglet Icône selon le mode d'icônes.
pub fn icon_slider_row_y(shared_icons: bool, local: usize) -> f32 {
    icon_layout(shared_icons).sliders_y0 + local as f32 * ICON_SLIDER_STEP
}

/// Rectangles des 3 styles d'indicateur : 0 = Aucun, 1 = Rond, 2 = Barre.
pub fn indicator_style_rects_for(shared_icons: bool) -> [(f32, f32, f32, f32); 3] {
    let w = (RIGHT - M - 2.0 * IND_GAP) / 3.0;
    let y = icon_layout(shared_icons).ind_btn_y;
    let mut out = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 3];
    for (i, r) in out.iter_mut().enumerate() {
        *r = (M + i as f32 * (w + IND_GAP), y, w, IND_BTN_H);
    }
    out
}

#[allow(dead_code)]
pub fn indicator_style_rects() -> [(f32, f32, f32, f32); 3] {
    indicator_style_rects_for(true)
}

/// Rectangles des 2 positions d'indicateur : 0 = vers le bord, 1 = vers l'intérieur.
pub fn indicator_side_rects_for(shared_icons: bool) -> [(f32, f32, f32, f32); 2] {
    let w = (RIGHT - M - IND_GAP) / 2.0;
    let y = icon_layout(shared_icons).ind_side_y;
    [
        (M, y, w, IND_SIDE_H),
        (M + w + IND_GAP, y, w, IND_SIDE_H),
    ]
}

#[allow(dead_code)]
pub fn indicator_side_rects() -> [(f32, f32, f32, f32); 2] {
    indicator_side_rects_for(true)
}

// Onglet À propos
const OPEN_CFG_RECT: (f32, f32, f32, f32) = (M, 562.0, 400.0, 40.0);
const RESET_RECT: (f32, f32, f32, f32) = (M + 416.0, 562.0, 208.0, 40.0);
const ABOUT_UPDATE_Y: f32 = 296.0;
const ABOUT_BTN_H: f32 = 40.0;
const ABOUT_BTN_GAP: f32 = 8.0;
const ABOUT_CHECK_RECT: (f32, f32, f32, f32) = (M, ABOUT_UPDATE_Y, 236.0, ABOUT_BTN_H);
const ABOUT_INSTALL_RECT: (f32, f32, f32, f32) = (
    M + 236.0 + ABOUT_BTN_GAP,
    ABOUT_UPDATE_Y,
    232.0,
    ABOUT_BTN_H,
);
const ABOUT_GITHUB_RECT: (f32, f32, f32, f32) = (RIGHT - 140.0, ABOUT_UPDATE_Y, 140.0, ABOUT_BTN_H);

// ---------------------------------------------------------------------------
// Onglets & zones cliquables
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    General = 0,
    Icon = 1,
    Position = 2,
    Style = 3,
    Applications = 4,
    About = 5,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Tab::General,
        Tab::Icon,
        Tab::Position,
        Tab::Style,
        Tab::Applications,
        Tab::About,
    ];

    pub fn label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Tab::General, Language::Fr) => "Général",
            (Tab::General, Language::En) => "General",
            (Tab::Icon, Language::Fr) => "Icône",
            (Tab::Icon, Language::En) => "Icons",
            (Tab::Position, _) => "Position",
            (Tab::Style, _) => "Style",
            (Tab::Applications, _) => "Applications",
            (Tab::About, Language::Fr) => "À propos",
            (Tab::About, Language::En) => "About",
        }
    }
}

/// Index globaux des sliders (tous onglets confondus).
#[allow(dead_code)]
pub const SLIDER_COUNT: usize = 11;
pub const TOGGLE_COUNT: usize = 6;

pub const SL_ICON_SIZE: usize = 0;
pub const SL_ZOOM: usize = 1;
pub const SL_ZOOM_RADIUS: usize = 2;
pub const SL_SPACING: usize = 3;
pub const SL_DELAY: usize = 4;
pub const SL_MARGIN: usize = 5;
pub const SL_OPACITY: usize = 6;
/// Arrondi des coins (par écran, réglables séparément) : haut gauche, haut droit,
/// bas droit, bas gauche.
pub const SL_RADIUS_TL: usize = 7;
pub const SL_RADIUS_TR: usize = 8;
pub const SL_RADIUS_BR: usize = 9;
pub const SL_RADIUS_BL: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    None,
    Tab(usize),
    Theme(usize),
    CustomColor,
    Slider(usize),
    Toggle(usize),
    IconOpt(usize),
    /// Indicateur d'application en cours : 0 = aucun, 1 = rond, 2 = barre.
    IndicatorStyle(usize),
    /// Côté de l'indicateur : 0 = vers le bord, 1 = vers l'intérieur.
    IndicatorSide(usize),
    PosBottom,
    PosTop,
    PosLeft,
    PosRight,
    /// Niveau du dock : toujours au premier plan / derrière les fenêtres.
    LevelTop,
    LevelBottom,
    /// Mode des applications : mêmes applications partout / une liste par écran.
    AppsShared,
    AppsIndependent,
    /// Clic sur la case à cocher d'un écran (afficher / masquer le dock).
    ScreenCheck(usize),
    /// Clic sur le nom d'un écran (choisir l'écran en cours de réglage).
    ScreenPick(usize),
    /// Thème Personnalisé : 0 = une couleur, 1 = dégradé.
    CustomMode(usize),
    /// Couleur secondaire du dégradé personnalisé (couleur du bas).
    CustomColor2,
    /// Couleur de la plaque derrière les icônes (onglet Style).
    PlateColor,
    /// Sélecteur de couleur intégré : carré saturation/valeur, teinte, préréglages, boutons.
    ColorSV,
    ColorHue,
    ColorPreset(usize),
    ColorOk,
    ColorCancel,
    /// Barre de défilement de la boîte « Ajouter une application ».
    AddScrollbar,
    /// Barre de défilement de la liste de l'onglet Applications.
    AppScrollbar,
    LangCombo,
    LangOption(usize),
    SaveConf,
    ImportConf,
    /// Engrenage : modifier les propriétés de l'application (nom, chemin, icône).
    AppEdit(usize),
    /// Croix : retirer l'application du dock (avec confirmation).
    AppRemove(usize),
    /// Poignée de glisser-déposer d'une ligne de l'onglet Applications (réordonnancement).
    AppDrag(usize),
    /// Onglet Icône : mêmes réglages d'icônes sur tous les écrans.
    IconsShared,
    /// Onglet Icône : réglages d'icônes différents selon l'écran.
    IconsIndependent,
    /// Onglet Général : cacher complètement le dock (poignée comprise).
    AutoHideFull,
    /// Onglet Général : champ du raccourci clavier global d'affichage du dock.
    HotkeyField,
    AddAppOpen,
    AddAppBrowse,
    /// Ajouter un dossier du système (Documents, Téléchargements…) au dock.
    AddAppFolder,
    /// Ajouter un séparateur visuel entre deux groupes d'icônes.
    AddSeparator,
    /// Ajouter le bouton d'ouverture du menu Démarrer de Windows.
    AddStartMenu,
    /// Ajouter le widget horloge (heure + date).
    AddClock,
    /// Créer un groupe personnalisé (dossier de raccourcis).
    AddGroup,
    /// Boîte « Modifier l'application / le groupe ».
    EditField(usize),
    EditBrowsePath,
    EditBrowseIcon,
    EditSave,
    EditCancel,
    EditAddChild,
    EditBrowseChild,
    EditChildRemove(usize),
    /// Clic sur l'icône d'une application du groupe : l'utiliser comme icône du groupe.
    EditChildIcon(usize),
    ModalStyle,
    ModalApps,
    ModalAll,
    ModalCancel,
    ModalAddRow(usize),
    ModalAddBrowse,
    ModalAddClose,
    Reset,
    OpenConfigDir,
    /// Onglet À propos : vérifier les mises à jour sur GitHub.
    CheckUpdate,
    /// Onglet À propos : télécharger et installer la mise à jour disponible.
    InstallUpdate,
    /// Onglet À propos : ouvrir la page GitHub du projet.
    OpenGitHub,
}

/// Ligne d'application pour l'onglet Applications.
pub struct AppRow<'a> {
    pub icon: &'a Pixmap,
    pub name: String,
    /// Chemin, ou description du groupe (ex. « Groupe · 3 application(s) »).
    pub detail: String,
    /// Faux pour les éléments spéciaux (séparateur, horloge, menu Démarrer) : pas d'engrenage.
    pub editable: bool,
}

/// Type de contenu de la boîte « Modifier ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    /// Application normale : nom, chemin, icône.
    App,
    /// Création d'un groupe personnalisé.
    GroupNew,
    /// Modification d'un groupe existant (nom, icône, applications du groupe).
    GroupEdit,
}

/// État de la boîte « Modifier l'application / le groupe ».
pub struct EditAppModal {
    pub kind: EditKind,
    /// Index de l'élément dans la liste de la portée éditée (ignoré pour `GroupNew`).
    pub idx: usize,
    pub name: String,
    pub path: String,
    pub icon: String,
    /// Champ actif : 0 = nom, 1 = chemin, 2 = icône.
    pub focus: usize,
    /// Applications contenues dans le groupe (modifiables avant d'enregistrer).
    pub children: Vec<DockItem>,
    /// Icônes des applications du groupe (parallèles à `children`).
    pub child_icons: Vec<Pixmap>,
    pub child_scroll: usize,
}

impl EditAppModal {
    pub fn is_group(&self) -> bool {
        matches!(self.kind, EditKind::GroupNew | EditKind::GroupEdit)
    }

    /// Champs éditables dans l'ordre (0 = nom, 1 = chemin, 2 = icône).
    pub fn fields(&self) -> Vec<usize> {
        if self.is_group() {
            vec![0, 2]
        } else {
            vec![0, 1, 2]
        }
    }

    /// Current text of a field.
    pub fn field_text(&self, field: usize) -> &str {
        match field {
            0 => &self.name,
            1 => &self.path,
            _ => &self.icon,
        }
    }

    pub fn field_text_mut(&mut self, field: usize) -> &mut String {
        match field {
            0 => &mut self.name,
            1 => &mut self.path,
            _ => &mut self.icon,
        }
    }
}

/// Ligne de suggestion pour la boîte « Ajouter une application ».
pub struct SuggestedRow<'a> {
    /// Icône chargée à la demande (seulement pour les lignes visibles).
    pub icon: Option<&'a Pixmap>,
    pub name: String,
    pub detail: String,
}

/// Ligne d'écran détecté (onglet Position).
pub struct ScreenRow {
    /// Libellé complet, ex. « Écran 1 (principal) ».
    pub label: String,
    /// Libellé court, ex. « Écran 1 ».
    pub short: String,
    /// Détail, ex. « 1920 × 1080 px ».
    pub detail: String,
    /// Le dock est-il affiché sur cet écran ?
    pub enabled: bool,
}

/// Écrans détectés et écran en cours de réglage, construit par l'application.
pub struct ScreenChoices {
    pub rows: Vec<ScreenRow>,
    /// Index de l'écran en cours de réglage (position, coins, applications).
    pub edit: usize,
    /// Index de l'écran réglé dans l'onglet Icône (chips du mode « icônes
    /// différentes selon l'écran »), indépendant de `edit`.
    pub icon: usize,
    /// Réglage de l'écran en cours de réglage (position + 4 coins).
    pub edit_setting: ScreenSetting,
    /// Libellé de l'écran en cours de réglage.
    pub edit_label: String,
}

/// Type de boîte de dialogue de choix de configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    Save,
    Import,
}

/// État de la boîte de dialogue « Sauvegarder / Importer ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceModal {
    pub kind: ModalKind,
    pub has_style: bool,
    pub has_items: bool,
}

/// Choix effectué dans la boîte de dialogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Style,
    Apps,
    All,
    Cancel,
}

/// État de la boîte de dialogue « Ajouter une application » (suggestions + recherche).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddAppsModal {
    pub scroll: usize,
    /// Texte de la barre de recherche (nom ou chemin).
    pub search: String,
}

// ---------------------------------------------------------------------------
// Sélecteur de couleur intégré (thémé, remplace la boîte Windows « Couleurs »)
// ---------------------------------------------------------------------------

/// Couleur modifiée par le sélecteur intégré.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorTarget {
    /// Couleur principale du thème Personnalisé (`custom_bg`).
    CustomBg,
    /// Couleur secondaire du dégradé (`custom_bg2`).
    CustomBg2,
    /// Couleur de la plaque derrière les icônes (`plate_color`).
    Plate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColorPickerModal {
    pub target: ColorTarget,
    /// Couleur d'origine, restaurée si l'utilisateur annule.
    pub initial: String,
    /// Teinte 0..360, saturation 0..1, valeur 0..1.
    pub h: f32,
    pub s: f32,
    pub v: f32,
    /// Glissement en cours : 0 = carré saturation/valeur, 1 = bande de teinte.
    pub drag: Option<u8>,
}

/// Préréglages de couleurs du sélecteur (2 rangées de 12).
pub const COLOR_PRESETS: [[u8; 3]; 24] = [
    [20, 20, 20],
    [43, 47, 58],
    [59, 66, 82],
    [30, 58, 95],
    [29, 78, 216],
    [37, 99, 235],
    [14, 165, 233],
    [6, 182, 212],
    [13, 148, 136],
    [22, 163, 74],
    [101, 163, 13],
    [202, 138, 4],
    [245, 158, 11],
    [234, 88, 12],
    [220, 38, 38],
    [225, 29, 72],
    [219, 39, 119],
    [168, 85, 247],
    [124, 58, 237],
    [79, 70, 229],
    [100, 116, 139],
    [148, 163, 184],
    [226, 232, 240],
    [255, 255, 255],
];

pub fn rgb_to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// Convertit RGB (0..255) en HSV (teinte 0..360, saturation 0..1, valeur 0..1).
pub fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if (max - r).abs() < 1e-6 {
        60.0 * (((g - b) / d) % 6.0)
    } else if (max - g).abs() < 1e-6 {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max <= 0.0 { 0.0 } else { d / max };
    (h.min(360.0), s.clamp(0.0, 1.0), max.clamp(0.0, 1.0))
}

/// Convertit HSV (teinte 0..360, saturation 0..1, valeur 0..1) en RGB.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match ((h / 60.0).floor() as i32).rem_euclid(6) {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let f = |u: f32| ((u + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [f(r), f(g), f(b)]
}

pub fn color_modal_hex(m: &ColorPickerModal) -> String {
    rgb_to_hex(hsv_to_rgb(m.h, m.s, m.v))
}

#[derive(Debug, Clone)]
pub struct ColorLayout {
    pub card: (f32, f32, f32, f32),
    pub sv: (f32, f32, f32, f32),
    pub hue: (f32, f32, f32, f32),
    pub preview: (f32, f32, f32, f32),
    pub original: (f32, f32, f32, f32),
    pub presets: Vec<(usize, (f32, f32, f32, f32))>,
    pub ok: (f32, f32, f32, f32),
    pub cancel: (f32, f32, f32, f32),
}

pub fn color_layout() -> ColorLayout {
    let (x, y, w, h) = (84.0f32, 155.0f32, 512.0f32, 418.0f32);
    let sx = x + 26.0;
    let sy = y + 62.0;
    let sv = (sx, sy, 290.0, 200.0);
    let hue = (sx + 290.0 + 14.0, sy, 22.0, 200.0);
    let px = hue.0 + 22.0 + 16.0;
    let preview = (px, sy, 118.0, 88.0);
    let original = (px, sy + 146.0, 118.0, 40.0);
    let presets_y = sy + 200.0 + 16.0;
    let gap = 6.0;
    let sw = (w - 52.0 - 11.0 * gap) / 12.0;
    let sh = 24.0;
    let mut presets = Vec::with_capacity(COLOR_PRESETS.len());
    for i in 0..COLOR_PRESETS.len() {
        let col = i % 12;
        let row = i / 12;
        presets.push((
            i,
            (
                sx + col as f32 * (sw + gap),
                presets_y + row as f32 * (sh + 6.0),
                sw,
                sh,
            ),
        ));
    }
    let btn_w = 130.0;
    let btn_h = 42.0;
    let by = y + h - 22.0 - btn_h;
    let ok = (x + w - 26.0 - btn_w, by, btn_w, btn_h);
    let cancel = (ok.0 - 10.0 - btn_w, by, btn_w, btn_h);
    ColorLayout {
        card: (x, y, w, h),
        sv,
        hue,
        preview,
        original,
        presets,
        ok,
        cancel,
    }
}

pub fn hit_test_color_modal(x: f32, y: f32) -> Hit {
    let l = color_layout();
    if in_rect(l.sv, x, y) {
        return Hit::ColorSV;
    }
    if in_rect(l.hue, x, y) {
        return Hit::ColorHue;
    }
    for (i, r) in &l.presets {
        if in_rect(*r, x, y) {
            return Hit::ColorPreset(*i);
        }
    }
    if in_rect(l.ok, x, y) {
        return Hit::ColorOk;
    }
    if in_rect(l.cancel, x, y) {
        return Hit::ColorCancel;
    }
    Hit::None
}

fn modal_entries(modal: &ChoiceModal) -> Vec<Choice> {
    let mut v = Vec::new();
    if modal.has_style {
        v.push(Choice::Style);
    }
    if modal.has_items {
        v.push(Choice::Apps);
    }
    if modal.has_style && modal.has_items {
        v.push(Choice::All);
    }
    v
}

/// Disposition de la boîte de dialogue : carte + boutons de choix.
fn modal_layout(modal: &ChoiceModal) -> ((f32, f32, f32, f32), Vec<(Choice, (f32, f32, f32, f32))>) {
    let entries = modal_entries(modal);
    let n = entries.len().max(1) as f32;
    let choices_h = n * MODAL_BTN_H + (n - 1.0) * MODAL_BTN_GAP;
    let h = MODAL_HEADER_H + choices_h + 14.0 + MODAL_BTN_H + 24.0;
    let x = (WIN_W - MODAL_W) * 0.5;
    let y = ((WIN_H - h) * 0.5 - 16.0).max(16.0);
    let card = (x, y, MODAL_W, h);
    let bw = MODAL_W - 56.0;
    let mut out = Vec::new();
    let mut cy = y + MODAL_HEADER_H;
    for c in entries {
        out.push((c, (x + 28.0, cy, bw, MODAL_BTN_H)));
        cy += MODAL_BTN_H + MODAL_BTN_GAP;
    }
    cy -= MODAL_BTN_GAP;
    cy += 14.0;
    out.push((Choice::Cancel, (x + 28.0, cy, bw, MODAL_BTN_H)));
    (card, out)
}

/// Rectangles des boutons de la boîte de dialogue (utilisé par les tests).
#[allow(dead_code)]
pub fn modal_choices(modal: &ChoiceModal) -> Vec<(Choice, (f32, f32, f32, f32))> {
    modal_layout(modal).1
}

/// Disposition de la boîte « Ajouter une application » :
/// carte, lignes visibles (index global, rect), bouton parcourir, bouton fermer.
fn add_modal_layout(
    modal: &AddAppsModal,
    n: usize,
) -> (
    (f32, f32, f32, f32),
    Vec<(usize, (f32, f32, f32, f32))>,
    (f32, f32, f32, f32),
    (f32, f32, f32, f32),
) {
    let scroll = modal.scroll.min(n.saturating_sub(ADD_MODAL_VISIBLE));
    let visible = n.min(ADD_MODAL_VISIBLE);
    let list_h = if n == 0 {
        46.0
    } else {
        visible as f32 * ADD_ROW_H
    };
    let h = ADD_HEADER_H + list_h + 14.0 + 42.0 + 24.0;
    let x = (WIN_W - ADD_MODAL_W) * 0.5;
    let y = ((WIN_H - h) * 0.5 - 10.0).max(14.0);
    let card = (x, y, ADD_MODAL_W, h);
    let mut rows = Vec::new();
    let rows_x = x + 20.0;
    let rows_w = ADD_MODAL_W - 40.0;
    for i in 0..visible {
        rows.push((
            scroll + i,
            (
                rows_x,
                y + ADD_HEADER_H + i as f32 * ADD_ROW_H,
                rows_w,
                ADD_ROW_H - 2.0,
            ),
        ));
    }
    let by = y + ADD_HEADER_H + list_h + 14.0;
    let browse = (x + 28.0, by, 300.0, 42.0);
    let close = (x + 28.0 + 312.0, by, ADD_MODAL_W - 56.0 - 312.0, 42.0);
    (card, rows, browse, close)
}

/// Rectangles du menu déroulant de langue (liste ouverte), utilisé par les tests.
#[allow(dead_code)]
pub fn lang_option_rect(i: usize) -> (f32, f32, f32, f32) {
    lang_item_rect(i)
}

// ---------------------------------------------------------------------------
// Géométrie (fonctions pures, aussi utilisées par les tests)
// ---------------------------------------------------------------------------

fn in_rect(r: (f32, f32, f32, f32), x: f32, y: f32) -> bool {
    x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3
}

pub fn tab_rect(i: usize) -> (f32, f32, f32, f32) {
    let mut x = TAB_X0;
    for (k, w) in TAB_WIDTHS.iter().enumerate() {
        if k == i {
            return (x, TAB_Y, *w, TAB_H);
        }
        x += *w + TAB_GAP;
    }
    (x, TAB_Y, 0.0, TAB_H)
}

pub fn theme_rect(i: usize) -> (f32, f32, f32, f32) {
    (
        M + i as f32 * (THEME_W + THEME_GAP),
        THEME_Y,
        THEME_W,
        THEME_H,
    )
}

#[allow(dead_code)]
pub fn toggle_rect(i: usize) -> (f32, f32, f32, f32) {
    (
        RIGHT - TOGGLE_W,
        general_toggle_row_y(i) + (GEN_TOGGLE_ROW - TOGGLE_H) * 0.5,
        TOGGLE_W,
        TOGGLE_H,
    )
}

/// Géométrie d'une barre de défilement verticale (piste + pouce), en unités logiques.
#[derive(Debug, Clone, Copy)]
pub struct ScrollGeom {
    pub track: (f32, f32, f32, f32),
    pub thumb: (f32, f32, f32, f32),
}

/// Calcule la piste et le pouce d'une barre de défilement.
pub fn scroll_geom(
    track_x: f32,
    track_y: f32,
    track_w: f32,
    track_h: f32,
    total: usize,
    visible: usize,
    scroll: usize,
) -> Option<ScrollGeom> {
    if visible == 0 || total <= visible || track_h <= 0.0 {
        return None;
    }
    let thumb_h = (track_h * visible as f32 / total as f32)
        .max(18.0)
        .min(track_h);
    let max_scroll = total - visible;
    let ty = track_y
        + (track_h - thumb_h) * (scroll.min(max_scroll) as f32 / max_scroll.max(1) as f32);
    Some(ScrollGeom {
        track: (track_x, track_y, track_w, track_h),
        thumb: (track_x, ty, track_w, thumb_h),
    })
}

/// Index de défilement correspondant à une position verticale du pouce.
pub fn scroll_from_thumb_center(
    track_y: f32,
    track_h: f32,
    thumb_h: f32,
    total: usize,
    visible: usize,
    thumb_center_y: f32,
) -> usize {
    let max_scroll = total.saturating_sub(visible);
    let usable = track_h - thumb_h;
    if max_scroll == 0 || usable <= 0.0 {
        return 0;
    }
    let frac = ((thumb_center_y - thumb_h * 0.5 - track_y) / usable).clamp(0.0, 1.0);
    (frac * max_scroll as f32).round() as usize
}

/// Barre de défilement de la boîte « Ajouter une application ».
pub fn add_modal_scrollbar(modal: &AddAppsModal, n: usize) -> Option<ScrollGeom> {
    if n <= ADD_MODAL_VISIBLE {
        return None;
    }
    let (card, _, _, _) = add_modal_layout(modal, n);
    let (x, y, w, _h) = card;
    let list_top = y + ADD_HEADER_H + 4.0;
    let list_h = ADD_MODAL_VISIBLE as f32 * ADD_ROW_H - 8.0;
    scroll_geom(
        x + w - 14.0,
        list_top,
        6.0,
        list_h,
        n,
        ADD_MODAL_VISIBLE,
        modal.scroll,
    )
}

/// Zone cliquable de la barre de défilement de la boîte « Ajouter ».
pub fn hit_add_scrollbar(modal: &AddAppsModal, n: usize, x: f32, y: f32) -> bool {
    let Some(g) = add_modal_scrollbar(modal, n) else {
        return false;
    };
    let (tx, ty, tw, th) = g.track;
    x >= tx - 8.0 && x <= tx + tw + 8.0 && y >= ty - 2.0 && y <= ty + th + 2.0
}

/// Barre de défilement de la liste de l'onglet Applications.
pub fn app_list_scrollbar(
    independent: bool,
    total: usize,
    scroll: usize,
) -> Option<ScrollGeom> {
    if total <= APP_VISIBLE {
        return None;
    }
    let list_y = app_list_y(independent);
    let track_x = RIGHT + 2.0;
    let track_y = list_y + 2.0;
    let track_h = APP_VISIBLE as f32 * APP_ROW_H - 4.0;
    scroll_geom(track_x, track_y, 7.0, track_h, total, APP_VISIBLE, scroll)
}

#[allow(dead_code)]
fn app_row_y(local: usize) -> f32 {
    APP_LIST_Y + local as f32 * APP_ROW_H
}

/// Rectangles des 4 boutons de position pour la disposition de référence (3 écrans).
#[allow(dead_code)]
pub fn pos_button_rects() -> [(f32, f32, f32, f32); 4] {
    pos_button_rects_for(3)
}

/// Sliders affichés dans un onglet, dans l'ordre.
pub fn tab_sliders(tab: Tab) -> &'static [usize] {
    match tab {
        Tab::General => &[SL_DELAY],
        Tab::Icon => &[SL_ICON_SIZE, SL_ZOOM, SL_ZOOM_RADIUS, SL_SPACING],
        Tab::Position => &[SL_MARGIN],
        Tab::Style => &[
            SL_RADIUS_TL,
            SL_RADIUS_TR,
            SL_RADIUS_BR,
            SL_RADIUS_BL,
            SL_OPACITY,
        ],
        Tab::Applications | Tab::About => &[],
    }
}

/// Ordonnée (logique) du haut de la ligne d'un slider dans son onglet.
/// (Position : disposition de référence à 3 écrans ; Style : coins puis opacité.)
#[allow(dead_code)]
pub fn slider_row_y(tab: Tab, local: usize) -> f32 {
    match tab {
        Tab::General => general_layout().delay_row_y,
        Tab::Icon => icon_slider_row_y(true, local),
        Tab::Position => margin_row_y(3),
        Tab::Style => {
            let l = style_layout(&Config::default());
            if local < 4 {
                l.corner_y0 + local as f32 * l.corner_step
            } else {
                l.opacity_y
            }
        }
        Tab::Applications | Tab::About => 0.0,
    }
}

fn radius_slider_local(i: usize) -> Option<usize> {
    match i {
        SL_RADIUS_TL => Some(0),
        SL_RADIUS_TR => Some(1),
        SL_RADIUS_BR => Some(2),
        SL_RADIUS_BL => Some(3),
        _ => None,
    }
}

pub fn slider_bounds(i: usize) -> (f32, f32, f32) {
    match i {
        SL_ICON_SIZE => (28.0, 100.0, 1.0),
        SL_ZOOM => (1.0, 2.6, 0.05),
        SL_ZOOM_RADIUS => (1.0, 5.0, 0.1),
        SL_SPACING => (0.0, 24.0, 1.0),
        SL_DELAY => (200.0, 2500.0, 50.0),
        SL_MARGIN => (0.0, 80.0, 1.0),
        SL_RADIUS_TL | SL_RADIUS_TR | SL_RADIUS_BR | SL_RADIUS_BL => {
            (0.0, MAX_CORNER_RADIUS, 1.0)
        }
        _ => (0.25, 1.0, 0.01),
    }
}

/// Les 4 curseurs de l'onglet Icône (taille, zoom, rayon, espacement).
pub fn is_icon_slider(i: usize) -> bool {
    matches!(i, SL_ICON_SIZE | SL_ZOOM | SL_ZOOM_RADIUS | SL_SPACING)
}

/// Valeur d'un slider d'icônes dans un jeu de réglages donné.
pub fn icon_slider_value(icons: &crate::config::IconSettings, i: usize) -> Option<f32> {
    match i {
        SL_ICON_SIZE => Some(icons.icon_size),
        SL_ZOOM => Some(icons.zoom),
        SL_ZOOM_RADIUS => Some(icons.zoom_radius),
        SL_SPACING => Some(icons.spacing),
        _ => None,
    }
}

/// Valeur affichée d'un slider ; les coins viennent du réglage de l'écran `screen`,
/// les réglages d'icônes des valeurs communes (voir `slider_value_with` pour un écran).
pub fn slider_value(cfg: &Config, i: usize, screen: &ScreenSetting) -> f32 {
    if let Some(local) = radius_slider_local(i) {
        return screen.radius(local);
    }
    if let Some(v) = icon_slider_value(&cfg.icons_global(), i) {
        return v;
    }
    match i {
        SL_DELAY => cfg.auto_hide_delay_ms as f32,
        SL_MARGIN => cfg.edge_margin,
        _ => cfg.background_opacity,
    }
}

/// Valeur d'un slider pour un jeu de réglages d'icônes donné (portée de l'onglet Icône).
pub fn slider_value_with(
    cfg: &Config,
    i: usize,
    screen: &ScreenSetting,
    icons: &crate::config::IconSettings,
) -> f32 {
    if let Some(v) = icon_slider_value(icons, i) {
        return v;
    }
    slider_value(cfg, i, screen)
}

/// Applique la valeur d'un slider ; les coins s'appliquent à l'écran `device`.
#[allow(dead_code)]
pub fn set_slider(cfg: &mut Config, i: usize, value: f32, device: &str) {
    let (min, max, step) = slider_bounds(i);
    let v = value.clamp(min, max);
    let v = if step > 0.0 {
        ((v - min) / step).round() * step + min
    } else {
        v
    };
    let v = v.clamp(min, max);
    if let Some(local) = radius_slider_local(i) {
        cfg.ensure_screen(device).set_radius(local, v);
        return;
    }
    match i {
        SL_ICON_SIZE => cfg.icon_size = v,
        SL_ZOOM => cfg.zoom = v,
        SL_ZOOM_RADIUS => cfg.zoom_radius = v,
        SL_SPACING => cfg.spacing = v,
        SL_DELAY => cfg.auto_hide_delay_ms = v.round() as u32,
        SL_MARGIN => cfg.edge_margin = v,
        _ => cfg.background_opacity = v,
    }
}

#[allow(dead_code)]
pub fn slider_frac(cfg: &Config, i: usize, screen: &ScreenSetting) -> f32 {
    let (min, max, _) = slider_bounds(i);
    ((slider_value(cfg, i, screen) - min) / (max - min)).clamp(0.0, 1.0)
}

#[allow(dead_code)]
pub fn slider_x_to_value(i: usize, x: f32) -> f32 {
    let frac = ((x - SLIDER_X0) / SLIDER_W).clamp(0.0, 1.0);
    let (min, max, _) = slider_bounds(i);
    min + frac * (max - min)
}

/// Contexte géométrique des sliders : largeur (px logiques) de l'écran du dock et nombre
/// d'éléments qu'il contient. Sert à plafonner « Taille des icônes » et « Espacement »
/// pour que le dock ne déborde jamais de l'écran.
#[derive(Debug, Clone, Copy)]
pub struct SettingsCtx {
    pub work_across: f32,
    pub n_items: usize,
    /// Réglages d'icônes de la portée éditée dans l'onglet Icône (communs ou écran choisi).
    pub icons: crate::config::IconSettings,
}

impl Default for SettingsCtx {
    fn default() -> Self {
        Self {
            work_across: 1920.0,
            n_items: 4,
            icons: crate::config::IconSettings::default(),
        }
    }
}

/// Bornes dynamiques d'un slider : identiques à `slider_bounds`, sauf taille d'icône et
/// espacement, plafonnés pour que le dock tienne sur l'écran (avec les réglages d'icônes
/// de la portée `ctx.icons`).
pub fn slider_dyn_bounds(_i: usize, _cfg: &Config, ctx: &SettingsCtx) -> (f32, f32, f32) {
    let (min, mut max, step) = slider_bounds(_i);
    match _i {
        SL_ICON_SIZE => {
            let fit = crate::config::max_icon_size_for_screen(
                ctx.work_across,
                ctx.n_items,
                ctx.icons.spacing,
            );
            max = max.min(fit).max(min);
        }
        SL_SPACING => {
            let fit = crate::config::max_spacing_for_screen(
                ctx.work_across,
                ctx.n_items,
                ctx.icons.icon_size,
            );
            max = max.min(fit).max(min);
        }
        _ => {}
    }
    (min, max, step)
}

/// Valeur affichée d'un slider après plafonnement (la taille et l'espacement sont bornés
/// par la place disponible sur l'écran).
pub fn slider_clamped_value(
    cfg: &Config,
    i: usize,
    screen: &ScreenSetting,
    ctx: &SettingsCtx,
) -> f32 {
    let (min, max, _) = slider_dyn_bounds(i, cfg, ctx);
    slider_value_with(cfg, i, screen, &ctx.icons).clamp(min, max)
}

pub fn slider_frac_ctx(
    cfg: &Config,
    i: usize,
    screen: &ScreenSetting,
    ctx: &SettingsCtx,
) -> f32 {
    let (min, max, _) = slider_dyn_bounds(i, cfg, ctx);
    if max <= min {
        return 0.0;
    }
    ((slider_clamped_value(cfg, i, screen, ctx) - min) / (max - min)).clamp(0.0, 1.0)
}

pub fn slider_x_to_value_ctx(i: usize, x: f32, cfg: &Config, ctx: &SettingsCtx) -> f32 {
    let frac = ((x - SLIDER_X0) / SLIDER_W).clamp(0.0, 1.0);
    let (min, max, _) = slider_dyn_bounds(i, cfg, ctx);
    min + frac * (max - min)
}

/// Applique la valeur d'un slider en respectant les bornes dynamiques.
pub fn set_slider_ctx(
    cfg: &mut Config,
    i: usize,
    value: f32,
    device: &str,
    ctx: &SettingsCtx,
) {
    let (min, max, step) = slider_dyn_bounds(i, cfg, ctx);
    let v = value.clamp(min, max);
    let v = if step > 0.0 {
        ((v - min) / step).round() * step + min
    } else {
        v
    };
    let v = v.clamp(min, max);
    if let Some(local) = radius_slider_local(i) {
        cfg.ensure_screen(device).set_radius(local, v);
        return;
    }
    match i {
        // Curseurs de l'onglet Icône : portée `device` (commun ou écran choisi).
        SL_ICON_SIZE => cfg.set_icon_field_scoped(device, 0, v),
        SL_ZOOM => cfg.set_icon_field_scoped(device, 1, v),
        SL_ZOOM_RADIUS => cfg.set_icon_field_scoped(device, 2, v),
        SL_SPACING => cfg.set_icon_field_scoped(device, 3, v),
        SL_DELAY => cfg.auto_hide_delay_ms = v.round() as u32,
        SL_MARGIN => cfg.edge_margin = v,
        _ => cfg.background_opacity = v,
    }
}

/// Le slider « Taille des icônes » ou « Espacement » est-il à son maximum (limite écran) ?
pub fn slider_at_fit_limit(cfg: &Config, i: usize, ctx: &SettingsCtx) -> bool {
    if i != SL_ICON_SIZE && i != SL_SPACING {
        return false;
    }
    let (min, max, _) = slider_dyn_bounds(i, cfg, ctx);
    let v = match i {
        SL_ICON_SIZE => ctx.icons.icon_size,
        _ => ctx.icons.spacing,
    };
    max < slider_bounds(i).1 && v >= max - 0.01 && max > min
}

/// Interrupteurs de l'onglet Général, dans l'ordre d'affichage.
/// 0 = Démarrer avec Windows, 1 = Utiliser le dock uniquement comme lanceur,
/// 2 = Afficher le nom au survol, 3 = Afficher le nom dans les dossiers,
/// 4 = Verrouiller les icônes, 5 = Masquer automatiquement (en dernier, juste avant
/// le délai).
pub fn toggle_value(cfg: &Config, i: usize) -> bool {
    match i {
        0 => cfg.start_on_login,
        1 => cfg.launcher_only,
        2 => cfg.show_labels,
        3 => cfg.group_labels,
        4 => cfg.lock_items,
        _ => cfg.auto_hide,
    }
}

/// Hit-test du menu déroulant de langue lorsqu'il est ouvert.
pub fn hit_test_lang_dropdown(x: f32, y: f32) -> Hit {
    for i in 0..2 {
        if in_rect(lang_item_rect(i), x, y) {
            return Hit::LangOption(i);
        }
    }
    Hit::None
}

/// Hit-test de la boîte de dialogue de choix (sauvegarde / import).
pub fn hit_test_modal(modal: &ChoiceModal, x: f32, y: f32) -> Hit {
    let (_, buttons) = modal_layout(modal);
    for (choice, rect) in buttons {
        if in_rect(rect, x, y) {
            return match choice {
                Choice::Style => Hit::ModalStyle,
                Choice::Apps => Hit::ModalApps,
                Choice::All => Hit::ModalAll,
                Choice::Cancel => Hit::ModalCancel,
            };
        }
    }
    Hit::None
}

/// Hit-test de la boîte « Ajouter une application » (liste de suggestions).
pub fn hit_test_add_modal(modal: &AddAppsModal, n: usize, x: f32, y: f32) -> Hit {
    let (_, rows, browse, close) = add_modal_layout(modal, n);
    for (global_idx, rect) in rows {
        if in_rect(rect, x, y) {
            return Hit::ModalAddRow(global_idx);
        }
    }
    if in_rect(browse, x, y) {
        return Hit::ModalAddBrowse;
    }
    if in_rect(close, x, y) {
        return Hit::ModalAddClose;
    }
    Hit::None
}

/// Disposition de la boîte « Modifier l'application / le groupe ».
pub struct EditModalLayout {
    pub card: (f32, f32, f32, f32),
    pub name: (f32, f32, f32, f32),
    pub path_field: Option<(f32, f32, f32, f32)>,
    pub path_browse: Option<(f32, f32, f32, f32)>,
    pub icon_field: (f32, f32, f32, f32),
    pub icon_browse: (f32, f32, f32, f32),
    /// (x, y, largeur, hauteur de ligne) de la liste des applications du groupe.
    pub child_list: Option<(f32, f32, f32, f32)>,
    pub child_rows: Vec<(usize, (f32, f32, f32, f32))>,
    pub child_remove: Vec<(usize, (f32, f32, f32, f32))>,
    pub add_child: Option<(f32, f32, f32, f32)>,
    pub browse_child: Option<(f32, f32, f32, f32)>,
    pub save: (f32, f32, f32, f32),
    pub cancel: (f32, f32, f32, f32),
}

fn edit_modal_layout(modal: &EditAppModal) -> EditModalLayout {
    let group = modal.is_group();
    let x = (WIN_W - EDIT_W) * 0.5;
    let x0 = x + 26.0;
    let inner_w = EDIT_W - 52.0;
    let field_h = 38.0;
    let field_step = 64.0;
    let browse_w = 112.0;
    let browse_gap = 8.0;
    let header_h = 78.0;
    let n_fields = if group { 2 } else { 3 };
    let fields_h = (n_fields - 1) as f32 * field_step + 20.0 + field_h;
    let n = modal.children.len();
    let visible = n.min(EDIT_MODAL_VISIBLE_CHILDREN);
    let list_h = if visible == 0 {
        34.0
    } else {
        visible as f32 * EDIT_CHILD_H
    };
    let kids_h = if group {
        24.0 + list_h + 12.0 + 38.0 + 10.0
    } else {
        0.0
    };
    let footer_h = 44.0;
    let after_fields = 10.0;
    let h = header_h + fields_h + after_fields + kids_h + 14.0 + footer_h + 22.0;
    let y = ((WIN_H - h) * 0.5 - 8.0).max(14.0);
    let card = (x, y, EDIT_W, h);
    let mut cy = y + header_h;
    // Nom
    let name = (x0, cy + 20.0, inner_w, field_h);
    cy += field_step;
    // Chemin (applications seulement)
    let (path_field, path_browse) = if group {
        (None, None)
    } else {
        let pf = (x0, cy + 20.0, inner_w - browse_w - browse_gap, field_h);
        let pb = (x0 + inner_w - browse_w, cy + 20.0, browse_w, field_h);
        cy += field_step;
        (Some(pf), Some(pb))
    };
    // Icône
    let icon_field = (x0, cy + 20.0, inner_w - browse_w - browse_gap, field_h);
    let icon_browse = (x0 + inner_w - browse_w, cy + 20.0, browse_w, field_h);
    cy += 20.0 + field_h + after_fields;

    let mut child_list = None;
    let mut child_rows = Vec::new();
    let mut child_remove = Vec::new();
    let mut add_child = None;
    let mut browse_child = None;
    if group {
        let list_y = cy + 24.0;
        if visible > 0 {
            let scroll = modal
                .child_scroll
                .min(n.saturating_sub(EDIT_MODAL_VISIBLE_CHILDREN));
            for local in 0..visible {
                let gi = scroll + local;
                let ry = list_y + local as f32 * EDIT_CHILD_H;
                child_rows.push((gi, (x0, ry, inner_w, EDIT_CHILD_H - 2.0)));
                child_remove.push((
                    gi,
                    (x0 + inner_w - 34.0, ry + 5.0, 30.0, EDIT_CHILD_H - 12.0),
                ));
            }
        }
        child_list = Some((x0, list_y, inner_w, EDIT_CHILD_H));
        let bs_y = list_y + list_h + 12.0;
        let bw = (inner_w - 8.0) / 2.0;
        add_child = Some((x0, bs_y, bw, 38.0));
        browse_child = Some((x0 + bw + 8.0, bs_y, bw, 38.0));
        cy = bs_y + 38.0 + 10.0;
    }
    let fy = cy + 14.0;
    let save = (x0 + inner_w - 2.0 * 150.0 - 10.0, fy, 150.0, footer_h);
    let cancel = (x0 + inner_w - 150.0, fy, 150.0, footer_h);
    EditModalLayout {
        card,
        name,
        path_field,
        path_browse,
        icon_field,
        icon_browse,
        child_list,
        child_rows,
        child_remove,
        add_child,
        browse_child,
        save,
        cancel,
    }
}

/// Hit-test de la boîte « Modifier l'application / le groupe ».
pub fn hit_test_edit_modal(modal: &EditAppModal, x: f32, y: f32) -> Hit {
    let l = edit_modal_layout(modal);
    if in_rect(l.name, x, y) {
        return Hit::EditField(0);
    }
    if let (Some(pf), Some(pb)) = (l.path_field, l.path_browse) {
        if in_rect(pf, x, y) {
            return Hit::EditField(1);
        }
        if in_rect(pb, x, y) {
            return Hit::EditBrowsePath;
        }
    }
    if in_rect(l.icon_field, x, y) {
        return Hit::EditField(2);
    }
    if in_rect(l.icon_browse, x, y) {
        return Hit::EditBrowseIcon;
    }
    for (gi, rect) in &l.child_rows {
        let (rx, ry, _rw, _rh) = *rect;
        if in_rect((rx + 3.0, ry + 3.0, 36.0, 36.0), x, y) {
            return Hit::EditChildIcon(*gi);
        }
    }
    for (gi, rect) in &l.child_remove {
        if in_rect(*rect, x, y) {
            return Hit::EditChildRemove(*gi);
        }
    }
    if let Some(r) = l.add_child {
        if in_rect(r, x, y) {
            return Hit::EditAddChild;
        }
    }
    if let Some(r) = l.browse_child {
        if in_rect(r, x, y) {
            return Hit::EditBrowseChild;
        }
    }
    if in_rect(l.save, x, y) {
        return Hit::EditSave;
    }
    if in_rect(l.cancel, x, y) {
        return Hit::EditCancel;
    }
    Hit::None
}

/// Hit-test avec le nombre d'écrans détectés (la liste des écrans et les boutons de
/// position de l'onglet Position s'adaptent à leur nombre) et le mode des applications
/// (`apps_independent` = une liste par écran).
pub fn hit_test_screens(
    tab: Tab,
    cfg: &Config,
    app_scroll: usize,
    n_screens: usize,
    apps_independent: bool,
    x: f32,
    y: f32,
) -> Hit {
    for i in 0..Tab::ALL.len() {
        if in_rect(tab_rect(i), x, y) {
            return Hit::Tab(i);
        }
    }
    match tab {
        Tab::General => {
            for i in 0..TOGGLE_COUNT {
                if y >= general_toggle_row_y(i)
                    && y < general_toggle_row_y(i) + GEN_TOGGLE_ROW
                    && x >= M - 8.0
                    && x <= RIGHT + 8.0
                {
                    return Hit::Toggle(i);
                }
            }
            if in_rect(LANG_COMBO_RECT, x, y) {
                return Hit::LangCombo;
            }
            if in_rect(SAVE_RECT, x, y) {
                return Hit::SaveConf;
            }
            if in_rect(IMPORT_RECT, x, y) {
                return Hit::ImportConf;
            }
            // Le délai, le masquage complet et le raccourci n'apparaissent (et ne sont
            // cliquables) que si le masquage automatique est activé.
            if cfg.auto_hide {
                let gl = general_layout();
                let ry = gl.delay_row_y;
                if y >= ry + 16.0
                    && y <= ry + 60.0
                    && x >= SLIDER_X0 - 12.0
                    && x <= SLIDER_X1 + 12.0
                {
                    return Hit::Slider(SL_DELAY);
                }
                if y >= gl.full_toggle_y
                    && y < gl.full_toggle_y + GEN_TOGGLE_ROW
                    && x >= M - 8.0
                    && x <= RIGHT + 8.0
                {
                    return Hit::AutoHideFull;
                }
                if cfg.auto_hide_full && in_rect(gl.hotkey_rect, x, y) {
                    return Hit::HotkeyField;
                }
            }
        }
        Tab::Icon => {
            for (i, rect) in icon_mode_rects().iter().enumerate() {
                if in_rect(*rect, x, y) {
                    return if i == 0 {
                        Hit::IconsShared
                    } else {
                        Hit::IconsIndependent
                    };
                }
            }
            if !cfg.shared_icons {
                for i in 0..n_screens.min(5) {
                    if in_rect(screen_chip_rect_at(i, ICON_CHIP_Y), x, y) {
                        return Hit::ScreenPick(i);
                    }
                }
            }
            let layout = icon_layout(cfg.shared_icons);
            for i in 0..ICON_OPT_COUNT {
                let ry = icon_opt_row_y_for(cfg.shared_icons, i);
                if y >= ry && y < ry + TOGGLE_ROW && x >= M - 8.0 && x <= RIGHT + 8.0 {
                    return Hit::IconOpt(i);
                }
            }
            for (i, rect) in indicator_style_rects_for(cfg.shared_icons).iter().enumerate() {
                if in_rect(*rect, x, y) {
                    return Hit::IndicatorStyle(i);
                }
            }
            for (i, rect) in indicator_side_rects_for(cfg.shared_icons).iter().enumerate() {
                if in_rect(*rect, x, y) {
                    return Hit::IndicatorSide(i);
                }
            }
            for (local, &id) in tab_sliders(Tab::Icon).iter().enumerate() {
                let ry = layout.sliders_y0 + local as f32 * ICON_SLIDER_STEP;
                if y >= ry + 16.0
                    && y <= ry + 60.0
                    && x >= SLIDER_X0 - 12.0
                    && x <= SLIDER_X1 + 12.0
                {
                    return Hit::Slider(id);
                }
            }
        }
        Tab::Position => {
            // Chaque écran détecté : case à cocher (gauche) ou ligne à sélectionner pour réglage.
            for i in 0..n_screens.min(12) {
                if in_rect(screen_row_rect(i), x, y) {
                    return if x < M + SCREEN_CHECK_ZONE {
                        Hit::ScreenCheck(i)
                    } else {
                        Hit::ScreenPick(i)
                    };
                }
            }
            for (i, rect) in pos_button_rects_for(n_screens.max(1)).iter().enumerate() {
                if in_rect(*rect, x, y) {
                    return match i {
                        0 => Hit::PosBottom,
                        1 => Hit::PosTop,
                        2 => Hit::PosLeft,
                        _ => Hit::PosRight,
                    };
                }
            }
            // Marge : ligne dynamique sous la section position.
            let mry = margin_row_y(n_screens.max(1));
            if y >= mry + 16.0
                && y <= mry + 60.0
                && x >= SLIDER_X0 - 12.0
                && x <= SLIDER_X1 + 12.0
            {
                return Hit::Slider(SL_MARGIN);
            }
            // Niveau : au premier plan / à l'arrière plan.
            for (i, rect) in level_button_rects(n_screens.max(1)).iter().enumerate() {
                if in_rect(*rect, x, y) {
                    return if i == 0 {
                        Hit::LevelTop
                    } else {
                        Hit::LevelBottom
                    };
                }
            }
        }
        Tab::Style => {
            for i in 0..Theme::ALL.len() {
                if in_rect(theme_rect(i), x, y) {
                    return Hit::Theme(i);
                }
            }
            let sl = style_layout(cfg);
            if cfg.theme == Theme::Custom {
                for (i, rect) in sl.custom_mode.iter().enumerate() {
                    if in_rect(*rect, x, y) {
                        return Hit::CustomMode(i);
                    }
                }
                for (i, rect) in sl.custom_colors.iter().enumerate() {
                    if in_rect(*rect, x, y) {
                        return if i == 0 {
                            Hit::CustomColor
                        } else {
                            Hit::CustomColor2
                        };
                    }
                }
            }
            for i in 0..5 {
                if in_rect(screen_chip_rect_at(i, sl.chips_y), x, y) {
                    return Hit::ScreenPick(i);
                }
            }
            if let Some(r) = sl.plate_color {
                if in_rect(r, x, y) {
                    return Hit::PlateColor;
                }
            }
            let corner_ids = [SL_RADIUS_TL, SL_RADIUS_TR, SL_RADIUS_BR, SL_RADIUS_BL];
            let slider_y = |id: usize| -> f32 {
                if let Some(local) = radius_slider_local(id) {
                    sl.corner_y0 + local as f32 * sl.corner_step
                } else {
                    sl.opacity_y
                }
            };
            for &id in corner_ids.iter().chain(std::iter::once(&SL_OPACITY)) {
                let ry = slider_y(id);
                if y >= ry + 16.0
                    && y <= ry + 60.0
                    && x >= SLIDER_X0 - 12.0
                    && x <= SLIDER_X1 + 12.0
                {
                    return Hit::Slider(id);
                }
            }
        }
        Tab::Applications => {
            for (i, rect) in app_mode_rects().iter().enumerate() {
                if in_rect(*rect, x, y) {
                    return if i == 0 {
                        Hit::AppsShared
                    } else {
                        Hit::AppsIndependent
                    };
                }
            }
            if apps_independent {
                for i in 0..5 {
                    if in_rect(screen_chip_rect_at(i, APP_CHIP_Y), x, y) {
                        return Hit::ScreenPick(i);
                    }
                }
            }
            let list_y = app_list_y(apps_independent);
            for local in 0..APP_VISIBLE {
                if in_rect(app_row_drag_rect(local, list_y), x, y) {
                    return Hit::AppDrag(app_scroll + local);
                }
                let (gear, cross) = app_row_action_rects(local, list_y);
                if in_rect(gear, x, y) {
                    return Hit::AppEdit(app_scroll + local);
                }
                if in_rect(cross, x, y) {
                    return Hit::AppRemove(app_scroll + local);
                }
            }
            if in_rect(APP_ADD_OPEN_RECT, x, y) {
                return Hit::AddAppOpen;
            }
            if in_rect(APP_ADD_BROWSE_RECT, x, y) {
                return Hit::AddAppBrowse;
            }
            if in_rect(APP_ADD_FOLDER_RECT, x, y) {
                return Hit::AddAppFolder;
            }
            if in_rect(APP_ADD_START_RECT, x, y) {
                return Hit::AddStartMenu;
            }
            if in_rect(APP_ADD_CLOCK_RECT, x, y) {
                return Hit::AddClock;
            }
            if in_rect(APP_ADD_SEPARATOR_RECT, x, y) {
                return Hit::AddSeparator;
            }
            if in_rect(APP_CREATE_GROUP_RECT, x, y) {
                return Hit::AddGroup;
            }
        }
        Tab::About => {
            if in_rect(ABOUT_CHECK_RECT, x, y) {
                return Hit::CheckUpdate;
            }
            if in_rect(ABOUT_INSTALL_RECT, x, y) {
                return Hit::InstallUpdate;
            }
            if in_rect(ABOUT_GITHUB_RECT, x, y) {
                return Hit::OpenGitHub;
            }
            if in_rect(OPEN_CFG_RECT, x, y) {
                return Hit::OpenConfigDir;
            }
            if in_rect(RESET_RECT, x, y) {
                return Hit::Reset;
            }
        }
    }
    Hit::None
}

/// Hit-test de référence (disposition à 3 écrans) ; l'application utilise
/// `hit_test_screens` avec le nombre réel d'écrans détectés.
#[allow(dead_code)]
pub fn hit_test(tab: Tab, app_scroll: usize, x: f32, y: f32) -> Hit {
    let mut cfg = Config::default();
    cfg.auto_hide = true;
    hit_test_screens(tab, &cfg, app_scroll, 3, false, x, y)
}

// ---------------------------------------------------------------------------
// État de la vue
// ---------------------------------------------------------------------------

pub struct SettingsView {
    pub hwnd: HWND,
    pub dpi: f32,
    pub pixel_w: i32,
    pub pixel_h: i32,
    pub canvas: Option<Pixmap>,
    dib: Vec<u8>,
    pub hover: Hit,
    pub active_slider: Option<usize>,
    pub tab: Tab,
    pub visible: bool,
    pub lang_open: bool,
    /// Index de l'écran en cours de réglage (onglets Position, Style et Applications).
    pub edit_screen: usize,
    /// Index de l'écran réglé dans l'onglet Icône (mode « icônes différentes selon
    /// l'écran ») — indépendant de `edit_screen` (Position / Style).
    pub icon_screen: usize,
    /// Enregistrement en cours du raccourci clavier global d'affichage du dock.
    pub hotkey_capture: bool,
    pub modal: Option<ChoiceModal>,
    pub add_modal: Option<AddAppsModal>,
    pub edit_modal: Option<EditAppModal>,
    /// Sélecteur de couleur intégré (thème Personnalisé / couleur de plaque).
    pub color_modal: Option<ColorPickerModal>,
    pub app_scroll: usize,
    /// État de la vérification / installation des mises à jour (onglet À propos).
    pub update: crate::update::UpdateStatus,
    about_icon: Option<Pixmap>,
    status: String,
    status_err: bool,
}

impl SettingsView {
    pub fn new() -> Self {
        let about_icon = image::load_from_memory(include_bytes!("../assets/rustdock.png"))
            .ok()
            .and_then(|img| {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                crate::icons::pixmap_from_straight_rgba(w, h, rgba.into_raw())
            });
        Self {
            hwnd: HWND::default(),
            dpi: 1.0,
            pixel_w: 0,
            pixel_h: 0,
            canvas: None,
            dib: Vec::new(),
            hover: Hit::None,
            active_slider: None,
            tab: Tab::General,
            visible: false,
            lang_open: false,
            edit_screen: 0,
            icon_screen: 0,
            hotkey_capture: false,
            modal: None,
            add_modal: None,
            edit_modal: None,
            color_modal: None,
            app_scroll: 0,
            update: crate::update::UpdateStatus::Idle,
            about_icon,
            status: String::new(),
            status_err: false,
        }
    }

    /// Ferme les surfaces temporaires (menu de langue, boîtes de dialogue).
    pub fn close_overlays(&mut self) {
        self.lang_open = false;
        self.modal = None;
        self.add_modal = None;
        self.edit_modal = None;
        self.color_modal = None;
        self.hover = Hit::None;
    }

    pub fn set_status(&mut self, msg: String, err: bool) {
        self.status = msg;
        self.status_err = err;
    }

    pub fn clear_status(&mut self) {
        self.status.clear();
        self.status_err = false;
    }

    /// (Re)dimensionne le canevas client selon l'échelle DPI.
    pub fn configure(&mut self, dpi: f32) {
        self.dpi = dpi;
        let w = (WIN_W * dpi).round().max(1.0) as i32;
        let h = (WIN_H * dpi).round().max(1.0) as i32;
        if w != self.pixel_w || h != self.pixel_h || self.canvas.is_none() {
            self.pixel_w = w;
            self.pixel_h = h;
            self.canvas = Pixmap::new(w as u32, h as u32);
            self.dib = vec![0u8; (w as usize) * (h as usize) * 4];
        }
    }

    /// Dessine la page active dans le canevas et demande un repaint du client.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        r: &Renderer,
        cfg: &Config,
        data_dir: &str,
        apps: &[AppRow],
        suggestions: &[SuggestedRow],
        screens: &ScreenChoices,
        ctx: &SettingsCtx,
    ) {
        if self.pixel_w <= 0 || self.pixel_h <= 0 {
            return;
        }
        // Borne le défilement de la liste des applications.
        let total_apps = apps.len();
        let max_app_scroll = total_apps.saturating_sub(APP_VISIBLE);
        if self.app_scroll > max_app_scroll {
            self.app_scroll = max_app_scroll;
        }
        let s = self.dpi;
        let lang = cfg.language;
        let tab = self.tab;
        let raw_hover = self.hover;
        let active_slider = self.active_slider;
        let status = self.status.clone();
        let status_err = self.status_err;
        let lang_open = self.lang_open;
        let hotkey_capture = self.hotkey_capture;
        let modal = self.modal;
        let add_modal = self.add_modal.clone();
        let color_modal = self.color_modal.clone();
        let app_scroll = self.app_scroll;
        let has_edit_modal = self.edit_modal.is_some();
        let overlay = modal.is_some() || add_modal.is_some() || has_edit_modal || color_modal.is_some();
        let hover = if overlay || lang_open { Hit::None } else { raw_hover };
        let Some(canvas) = self.canvas.as_mut() else {
            return;
        };
        canvas.fill(render::rgba(BG[0], BG[1], BG[2], 255));

        draw_tabs(canvas, r, s, lang, tab, hover);
        draw_separator(canvas, s, TABS_SEP_Y);

        match tab {
            Tab::General => draw_general(
                canvas,
                r,
                s,
                lang,
                cfg,
                hover,
                active_slider,
                lang_open,
                &status,
                status_err,
                ctx,
                hotkey_capture,
            ),
            Tab::Icon => draw_icon(canvas, r, s, lang, cfg, hover, active_slider, ctx, screens),
            Tab::Position => draw_position(
                canvas, r, s, lang, cfg, hover, active_slider, screens, ctx,
            ),
            Tab::Style => draw_style(canvas, r, s, lang, cfg, hover, active_slider, screens, ctx),
            Tab::Applications => draw_applications(
                canvas, r, s, lang, cfg, apps, app_scroll, raw_hover, screens,
            ),
            Tab::About => draw_about(
                canvas,
                r,
                s,
                lang,
                hover,
                self.about_icon.as_ref(),
                data_dir,
                &self.update,
            ),
        }

        // Menu déroulant de la langue (au-dessus du contenu).
        if lang_open && !overlay {
            draw_lang_dropdown(canvas, r, s, lang, raw_hover);
        }

        // Boîte de dialogue de choix (sauvegarde / import).
        if let Some(m) = modal {
            draw_modal(canvas, r, s, lang, &m, raw_hover);
        }

        // Boîte « Modifier l'application / le groupe ».
        if let Some(em) = &self.edit_modal {
            draw_edit_modal(canvas, r, s, lang, em, raw_hover);
        }

        // Boîte « Ajouter une application » (suggestions), au-dessus de la précédente.
        if let Some(am) = &add_modal {
            draw_add_modal(canvas, r, s, lang, am, suggestions, raw_hover);
        }

        // Sélecteur de couleur intégré (au-dessus de tout).
        if let Some(cm) = &color_modal {
            draw_color_modal(canvas, r, s, lang, cm, raw_hover);
        }

        // Copie RGBA -> BGRA dans le tampon DIB puis invalidation du client.
        if let Some(canvas) = self.canvas.as_ref() {
            let src = canvas.data();
            let len = (self.pixel_w as usize) * (self.pixel_h as usize) * 4;
            if src.len() >= len && self.dib.len() >= len {
                for i in (0..len).step_by(4) {
                    self.dib[i] = src[i + 2];
                    self.dib[i + 1] = src[i + 1];
                    self.dib[i + 2] = src[i];
                    self.dib[i + 3] = 255;
                }
            }
        }
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }

    /// Peint le tampon DIB dans le DC de la fenêtre (appelé depuis WM_PAINT).
    pub fn present(&self, hdc: HDC) {
        if self.pixel_w <= 0 || self.pixel_h <= 0 || self.dib.is_empty() {
            return;
        }
        unsafe {
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = self.pixel_w;
            bmi.bmiHeader.biHeight = -self.pixel_h; // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;
            let _ = StretchDIBits(
                hdc,
                0,
                0,
                self.pixel_w,
                self.pixel_h,
                0,
                0,
                self.pixel_w,
                self.pixel_h,
                Some(self.dib.as_ptr() as *const c_void),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Dessin
// ---------------------------------------------------------------------------

fn solid(color: tiny_skia::Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.anti_alias = true;
    p.set_color(color);
    p
}

fn text(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    bold: bool,
    size: f32,
    color: [u8; 4],
    x: f32,
    baseline: f32,
    align: Align,
    label: &str,
    opacity: f32,
) {
    r.draw_text(
        canvas,
        bold,
        size * s,
        render::with_alpha(color, 1.0),
        x * s,
        baseline * s,
        align,
        label,
        opacity,
    );
}

/// Tronque un texte avec « … » pour tenir dans max_w (pixels physiques).
fn fit_text(r: &Renderer, bold: bool, size_px: f32, label: &str, max_w: f32) -> String {
    if r.text_width(bold, size_px, label) <= max_w {
        return label.to_string();
    }
    let mut out = String::new();
    for ch in label.chars() {
        let mut trial = out.clone();
        trial.push(ch);
        trial.push('…');
        if r.text_width(bold, size_px, &trial) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

fn draw_separator(canvas: &mut Pixmap, s: f32, y: f32) {
    render::fill_round_rect(
        canvas,
        M * s,
        y * s,
        (RIGHT - M) * s,
        1.0 * s,
        0.5 * s,
        &solid(render::rgba(255, 255, 255, 18)),
    );
}

fn draw_section(canvas: &mut Pixmap, r: &Renderer, s: f32, label: &str, baseline: f32) {
    render::fill_round_rect(
        canvas,
        (M - 13.5) * s,
        (baseline - 12.0) * s,
        4.0 * s,
        14.0 * s,
        2.0 * s,
        &solid(render::with_alpha(ACCENT, 0.95)),
    );
    text(canvas, r, s, true, 14.0, DIM, M, baseline, Align::Left, label, 0.95);
}

fn draw_note(canvas: &mut Pixmap, r: &Renderer, s: f32, label: &str, baseline: f32) {
    draw_note_colored(canvas, r, s, label, baseline, FAINT);
}

fn draw_note_colored(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    label: &str,
    baseline: f32,
    color: [u8; 4],
) {
    let shown = fit_text(r, false, 14.5 * s, label, (RIGHT - M) * s);
    text(canvas, r, s, false, 14.5, color, M, baseline, Align::Left, &shown, 0.95);
}

fn draw_switch(canvas: &mut Pixmap, s: f32, rect: (f32, f32, f32, f32), on: bool, hot: bool) {
    let (tx, ty, tw, th) = rect;
    let x = tx * s;
    let y = ty * s;
    let w = tw * s;
    let h = th * s;
    let rad = h * 0.5;
    if on {
        let gp = render::lgradient(
            x,
            y,
            x + w,
            y,
            render::with_alpha(ACCENT, 1.0),
            render::with_alpha(ACCENT2, 1.0),
        );
        render::fill_round_rect(canvas, x, y, w, h, rad, &gp);
    } else {
        render::fill_round_rect(
            canvas,
            x,
            y,
            w,
            h,
            rad,
            &solid(render::rgba(255, 255, 255, if hot { 46 } else { 32 })),
        );
    }
    render::stroke_round_rect(
        canvas,
        x + 0.5 * s,
        y + 0.5 * s,
        w - s,
        h - s,
        rad,
        render::rgba(255, 255, 255, 26),
        1.0 * s,
    );
    let knob_r = h * 0.5 - 3.5 * s;
    let kx = if on { x + w - h * 0.5 } else { x + h * 0.5 };
    let ky = y + h * 0.5;
    if !on {
        render::fill_round_rect(
            canvas,
            kx - knob_r,
            ky - knob_r + 1.0 * s,
            knob_r * 2.0,
            knob_r * 2.0,
            knob_r,
            &solid(render::rgba(0, 0, 0, 90)),
        );
    }
    let knob_color = if on {
        render::rgba(24, 25, 28, 255)
    } else {
        render::rgba(255, 255, 255, 255)
    };
    render::fill_round_rect_color(
        canvas,
        kx - knob_r,
        ky - knob_r,
        knob_r * 2.0,
        knob_r * 2.0,
        knob_r,
        knob_color,
    );
}

fn draw_tabs(canvas: &mut Pixmap, r: &Renderer, s: f32, lang: Language, active: Tab, hover: Hit) {
    for (i, t) in Tab::ALL.iter().enumerate() {
        let (tx, ty, tw, th) = tab_rect(i);
        let is_active = *t == active;
        let hot = hover == Hit::Tab(i);
        if is_active {
            render::fill_round_rect(
                canvas,
                tx * s,
                ty * s,
                tw * s,
                th * s,
                10.0 * s,
                &solid(render::rgba(255, 255, 255, 28)),
            );
        } else if hot {
            render::fill_round_rect(
                canvas,
                tx * s,
                ty * s,
                tw * s,
                th * s,
                10.0 * s,
                &solid(render::rgba(255, 255, 255, 14)),
            );
        }
        let col = if is_active {
            [250, 250, 252, 255]
        } else if hot {
            [232, 234, 238, 255]
        } else {
            [176, 180, 188, 255]
        };
        text(
            canvas,
            r,
            s,
            is_active,
            17.5,
            col,
            tx + tw * 0.5,
            ty + th * 0.5 + 5.8,
            Align::Center,
            t.label(lang),
            1.0,
        );
        if is_active {
            let gp = render::lgradient(
                (tx + 22.0) * s,
                0.0,
                (tx + tw - 22.0) * s,
                0.0,
                render::with_alpha(ACCENT, 1.0),
                render::with_alpha(ACCENT2, 1.0),
            );
            render::fill_round_rect(
                canvas,
                (tx + 22.0) * s,
                TAB_UNDERLINE_Y * s,
                (tw - 44.0) * s,
                3.0 * s,
                1.5 * s,
                &gp,
            );
        }
    }
}

fn draw_ghost_button(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    rect: (f32, f32, f32, f32),
    label: &str,
    font_size: f32,
    hot: bool,
) {
    let (rx, ry, rw, rh) = rect;
    let rad = 10.0 * s;
    render::fill_round_rect(
        canvas,
        rx * s,
        ry * s,
        rw * s,
        rh * s,
        rad,
        &solid(render::rgba(255, 255, 255, if hot { 32 } else { 15 })),
    );
    render::stroke_round_rect(
        canvas,
        rx * s + 0.5 * s,
        ry * s + 0.5 * s,
        rw * s - s,
        rh * s - s,
        rad,
        render::rgba(255, 255, 255, if hot { 56 } else { 32 }),
        1.0 * s,
    );
    text(
        canvas,
        r,
        s,
        true,
        font_size,
        TXT,
        rx + rw * 0.5,
        ry + rh * 0.5 + font_size * 0.34,
        Align::Center,
        label,
        0.96,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_slider(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    cfg: &Config,
    screen: &ScreenSetting,
    id: usize,
    row_y: f32,
    active: bool,
    ctx: &SettingsCtx,
) {
    let names_fr = [
        "Taille des icônes",
        "Zoom au survol",
        "Rayon du zoom",
        "Espacement",
        "Délai avant masquage",
        "Marge avec le bord",
        "Opacité du fond",
        "Coin haut gauche",
        "Coin haut droit",
        "Coin bas droit",
        "Coin bas gauche",
    ];
    let names_en = [
        "Icon size",
        "Hover zoom",
        "Zoom radius",
        "Spacing",
        "Hide delay",
        "Edge margin",
        "Background opacity",
        "Top-left corner",
        "Top-right corner",
        "Bottom-right corner",
        "Bottom-left corner",
    ];
    let name = match lang {
        Language::Fr => names_fr[id],
        Language::En => names_en[id],
    };
    let frac = slider_frac_ctx(cfg, id, screen, ctx);
    text(canvas, r, s, false, 17.0, TXT, M, row_y + 19.0, Align::Left, name, 0.95);
    let icons_word = pick(lang, "icônes", "icons");
    let corner_val = radius_slider_local(id).map(|local| screen.radius(local));
    let cur = slider_clamped_value(cfg, id, screen, ctx);
    let val = match id {
        SL_ICON_SIZE => format!("{} px", cur.round() as i32),
        SL_ZOOM => format!("×{:.2}", ctx.icons.zoom),
        SL_ZOOM_RADIUS => format!("{:.1} {icons_word}", ctx.icons.zoom_radius),
        SL_SPACING => format!("{} px", cur.round() as i32),
        SL_DELAY => format!("{} ms", cfg.auto_hide_delay_ms),
        SL_MARGIN => format!("{} px", cfg.edge_margin.round() as i32),
        SL_RADIUS_TL | SL_RADIUS_TR | SL_RADIUS_BR | SL_RADIUS_BL => {
            format!("{} px", corner_val.unwrap_or(0.0).round() as i32)
        }
        _ => format!("{} %", (cfg.background_opacity * 100.0).round() as i32),
    };
    text(canvas, r, s, true, 16.0, ACCENT, RIGHT, row_y + 19.0, Align::Right, &val, 1.0);

    let ty = row_y + 44.0;
    let th = 7.0;
    render::fill_round_rect(
        canvas,
        SLIDER_X0 * s,
        ty * s,
        SLIDER_W * s,
        th * s,
        th * 0.5 * s,
        &solid(render::rgba(255, 255, 255, 26)),
    );
    let kx = SLIDER_X0 + SLIDER_W * frac;
    if kx > SLIDER_X0 + 0.5 {
        let fp = render::lgradient(
            SLIDER_X0 * s,
            ty * s,
            kx * s,
            ty * s,
            render::with_alpha(ACCENT, 1.0),
            render::with_alpha(ACCENT2, 1.0),
        );
        render::fill_round_rect(
            canvas,
            SLIDER_X0 * s,
            ty * s,
            (kx - SLIDER_X0) * s,
            th * s,
            th * 0.5 * s,
            &fp,
        );
    }
    let cy = (ty + th * 0.5) * s;
    let kr = if active { 11.0 } else { 10.0 } * s;
    if active {
        render::fill_round_rect(
            canvas,
            kx * s - kr * 2.0,
            cy - kr * 2.0,
            kr * 4.0,
            kr * 4.0,
            kr * 2.0,
            &solid(render::rgba(255, 255, 255, 42)),
        );
    }
    render::fill_round_rect(
        canvas,
        kx * s - kr,
        cy - kr + 1.8 * s,
        kr * 2.0,
        kr * 2.0,
        kr,
        &solid(render::rgba(0, 0, 0, 120)),
    );
    render::fill_round_rect_color(
        canvas,
        kx * s - kr,
        cy - kr,
        kr * 2.0,
        kr * 2.0,
        kr,
        render::rgba(250, 251, 253, 255),
    );
    render::fill_round_rect_color(
        canvas,
        kx * s - kr * 0.36,
        cy - kr * 0.36,
        kr * 0.72,
        kr * 0.72,
        kr * 0.36,
        render::rgba(24, 25, 28, 255),
    );
}

fn draw_toggle_row(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    row_y: f32,
    title: &str,
    desc: &str,
    on: bool,
    hot: bool,
) {
    draw_toggle_row_h(canvas, r, s, row_y, TOGGLE_ROW, title, desc, on, hot);
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_row_h(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    row_y: f32,
    row_h: f32,
    title: &str,
    desc: &str,
    on: bool,
    hot: bool,
) {
    if hot {
        render::fill_round_rect(
            canvas,
            (M - 8.0) * s,
            (row_y + 2.0) * s,
            (RIGHT - M + 16.0) * s,
            (row_h - 4.0) * s,
            8.0 * s,
            &solid(render::rgba(255, 255, 255, 10)),
        );
    }
    let title_y = row_y + row_h * 0.45;
    let desc_y = row_y + row_h * 0.84;
    text(canvas, r, s, true, 17.0, TXT, M, title_y, Align::Left, title, 0.96);
    let desc_shown = fit_text(
        r,
        false,
        14.5 * s,
        desc,
        (RIGHT - M - TOGGLE_W - 18.0) * s,
    );
    text(
        canvas,
        r,
        s,
        false,
        14.5,
        DIM,
        M,
        desc_y,
        Align::Left,
        &desc_shown,
        0.9,
    );
    let rect = (
        RIGHT - TOGGLE_W,
        row_y + (row_h - TOGGLE_H) * 0.5,
        TOGGLE_W,
        TOGGLE_H,
    );
    draw_switch(canvas, s, rect, on, hot);
}

// ---- Onglet Général ----

#[allow(clippy::too_many_arguments)]
fn draw_general(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    cfg: &Config,
    hover: Hit,
    active_slider: Option<usize>,
    lang_open: bool,
    status: &str,
    status_err: bool,
    ctx: &SettingsCtx,
    hotkey_capture: bool,
) {
    // ---- 1. Langue (menu déroulant) ----
    draw_section(canvas, r, s, pick(lang, "LANGUE", "LANGUAGE"), 86.0);
    draw_lang_combo(canvas, r, s, cfg.language, hover, lang_open);

    // ---- 2. Configuration (.rudo) : uniquement 2 boutons ----
    draw_section(canvas, r, s, "CONFIGURATION", 158.0);
    draw_ghost_button(
        canvas,
        r,
        s,
        SAVE_RECT,
        pick(lang, "Sauvegarder", "Save"),
        15.5,
        hover == Hit::SaveConf,
    );
    draw_ghost_button(
        canvas,
        r,
        s,
        IMPORT_RECT,
        pick(lang, "Importer", "Import"),
        15.5,
        hover == Hit::ImportConf,
    );
    if !status.is_empty() {
        let shown = fit_text(r, false, 14.5 * s, status, (RIGHT - M) * s);
        let color = if status_err { DIM } else { TXT };
        text(canvas, r, s, false, 14.5, color, M, 228.0, Align::Left, &shown, 0.95);
    }

    // ---- 3. Comportement ----
    draw_section(canvas, r, s, pick(lang, "COMPORTEMENT", "BEHAVIOUR"), 250.0);
    let rows: [(&str, &str); 6] = match lang {
        Language::Fr => [
            (
                "Démarrer avec Windows",
                "Lance RustDock à l'ouverture de session",
            ),
            (
                "Utiliser le dock uniquement comme lanceur",
                "Chaque clic ouvre une nouvelle instance ; décoché, ramène les fenêtres",
            ),
            (
                "Afficher le nom au survol",
                "Nom de l'application dans une bulle au survol",
            ),
            (
                "Afficher le nom dans les dossiers",
                "Affiche le nom dans le menu d'un dossier ; sinon icônes seules",
            ),
            (
                "Verrouiller les icônes",
                "Empêche le réordonnancement par glisser-déposer",
            ),
            (
                "Masquer automatiquement",
                "Le dock glisse hors de l'écran et revient au survol du bord",
            ),
        ],
        Language::En => [
            ("Start with Windows", "Launch RustDock at sign-in"),
            (
                "Use the dock only as a launcher",
                "Each click opens a new instance; unchecked, raises existing windows",
            ),
            ("Show name on hover", "App name in a tooltip on hover"),
            (
                "Show names in folders",
                "Shows app names in folder menus; otherwise icons only",
            ),
            ("Lock icons", "Prevents reordering by drag and drop"),
            (
                "Auto-hide",
                "The dock slides off-screen and returns when you hover the edge",
            ),
        ],
    };
    for (i, (title, desc)) in rows.iter().enumerate() {
        let ry = general_toggle_row_y(i);
        let on = toggle_value(cfg, i);
        let hot = hover == Hit::Toggle(i);
        draw_toggle_row_h(canvas, r, s, ry, GEN_TOGGLE_ROW, title, desc, on, hot);
        // Le séparateur après « Masquer automatiquement » n'apparaît que si les options
        // de masquage suivent.
        if i + 1 < rows.len() || cfg.auto_hide {
            render::fill_round_rect(
                canvas,
                M * s,
                (ry + GEN_TOGGLE_ROW - 0.5) * s,
                (RIGHT - M) * s,
                1.0 * s,
                0.5 * s,
                &solid(render::rgba(255, 255, 255, 10)),
            );
        }
    }

    // Les options de masquage n'apparaissent que si le masquage automatique est activé.
    if cfg.auto_hide {
        let gl = general_layout();
        draw_slider(
            canvas,
            r,
            s,
            lang,
            cfg,
            &ScreenSetting::default(),
            SL_DELAY,
            gl.delay_row_y,
            active_slider == Some(SL_DELAY) || hover == Hit::Slider(SL_DELAY),
            ctx,
        );
        draw_note(
            canvas,
            r,
            s,
            pick(
                lang,
                "Le dock s'efface après ce délai quand le curseur n'est plus dessus.",
                "The dock hides after this delay when the pointer is no longer over it.",
            ),
            gl.delay_note_y,
        );
        let full_title = pick(lang, "Cacher complètement le dock", "Hide the dock completely");
        let full_desc = pick(
            lang,
            "Le dock et sa poignée disparaissent : seul le raccourci ci-dessous le réaffiche",
            "The dock and its handle disappear: only the shortcut below brings it back",
        );
        draw_toggle_row_h(
            canvas,
            r,
            s,
            gl.full_toggle_y,
            GEN_TOGGLE_ROW,
            full_title,
            full_desc,
            cfg.auto_hide_full,
            hover == Hit::AutoHideFull,
        );
        if cfg.auto_hide_full {
            let label = pick(lang, "Raccourci d'affichage", "Show shortcut");
            text(
                canvas,
                r,
                s,
                true,
                16.5,
                TXT,
                M,
                gl.hotkey_row_y + 24.0,
                Align::Left,
                label,
                0.96,
            );
            let field_label = if hotkey_capture {
                pick(lang, "Appuyez sur la combinaison…", "Press your key combination…").to_string()
            } else {
                crate::config::Hotkey::parse(&cfg.show_hotkey)
                    .unwrap_or(crate::config::Hotkey {
                        ctrl: false,
                        alt: true,
                        shift: false,
                        win: true,
                        key: None,
                    })
                    .display(lang)
            };
            draw_choice_button(
                canvas,
                r,
                s,
                gl.hotkey_rect,
                &field_label,
                hotkey_capture,
                hover == Hit::HotkeyField,
                false,
            );
            draw_note(
                canvas,
                r,
                s,
                pick(
                    lang,
                    "Cliquez sur le raccourci puis appuyez sur votre combinaison (ex. Win + Alt).",
                    "Click the shortcut, then press your key combination (e.g. Win + Alt).",
                ),
                gl.hotkey_hint_y,
            );
        }
    }
}

/// Combo-box générique (utilisée pour la langue).
fn draw_dropdown_combo(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    rect: (f32, f32, f32, f32),
    label: &str,
    hot: bool,
    open: bool,
    show_chevron: bool,
) {
    let (x, y, w, h) = rect;
    render::fill_round_rect(
        canvas,
        x * s,
        y * s,
        w * s,
        h * s,
        10.0 * s,
        &solid(render::rgba(255, 255, 255, if hot { 24 } else { 14 })),
    );
    render::stroke_round_rect(
        canvas,
        x * s + 0.5 * s,
        y * s + 0.5 * s,
        w * s - s,
        h * s - s,
        10.0 * s,
        render::rgba(255, 255, 255, if open { 76 } else if hot { 54 } else { 30 }),
        1.2 * s,
    );
    let max_w = (w - if show_chevron { 56.0 } else { 32.0 }) * s;
    let shown = fit_text(r, false, 16.5 * s, label, max_w);
    text(
        canvas,
        r,
        s,
        false,
        16.5,
        TXT,
        x + 16.0,
        y + h * 0.5 + 6.0,
        Align::Left,
        &shown,
        0.96,
    );
    if !show_chevron {
        return;
    }
    let cx = x + w - 24.0;
    let cy = y + h * 0.5;
    let mut pb = PathBuilder::new();
    if open {
        pb.move_to(cx - 6.5, cy + 3.0);
        pb.line_to(cx, cy - 3.5);
        pb.line_to(cx + 6.5, cy + 3.0);
    } else {
        pb.move_to(cx - 6.5, cy - 3.0);
        pb.line_to(cx, cy + 3.5);
        pb.line_to(cx + 6.5, cy - 3.0);
    }
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(render::rgba(222, 224, 230, 235));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: 1.9 * s,
            line_join: tiny_skia::LineJoin::Round,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        canvas.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn draw_lang_combo(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    current: Language,
    hover: Hit,
    open: bool,
) {
    let label = match current {
        Language::Fr => "Français",
        Language::En => "English",
    };
    draw_dropdown_combo(
        canvas,
        r,
        s,
        LANG_COMBO_RECT,
        label,
        hover == Hit::LangCombo || open,
        open,
        true,
    );
}

fn draw_lang_dropdown(canvas: &mut Pixmap, r: &Renderer, s: f32, lang: Language, hover: Hit) {
    let (x, y, w, h) = LANG_LIST_RECT;
    render::soft_shadow(
        canvas,
        (x + 2.0) * s,
        (y + 4.0) * s,
        (w - 4.0) * s,
        h * s,
        12.0 * s,
        0.55,
        5,
        2.2 * s,
    );
    render::fill_round_rect(
        canvas,
        x * s,
        y * s,
        w * s,
        h * s,
        12.0 * s,
        &solid(render::rgba(30, 31, 34, 253)),
    );
    render::stroke_round_rect(
        canvas,
        x * s + 0.5 * s,
        y * s + 0.5 * s,
        w * s - s,
        h * s - s,
        12.0 * s,
        render::rgba(255, 255, 255, 46),
        1.0 * s,
    );
    let options = [("Français", Language::Fr), ("English", Language::En)];
    for (i, (label, value)) in options.iter().enumerate() {
        let (ix, iy, iw, ih) = lang_item_rect(i);
        let hot = hover == Hit::LangOption(i);
        let selected = *value == lang;
        if hot || selected {
            render::fill_round_rect(
                canvas,
                ix * s,
                iy * s,
                iw * s,
                ih * s,
                8.0 * s,
                &solid(render::rgba(255, 255, 255, if hot { 32 } else { 16 })),
            );
        }
        text(
            canvas,
            r,
            s,
            selected,
            16.0,
            if selected {
                [255, 255, 255, 255]
            } else {
                [214, 217, 224, 245]
            },
            ix + 14.0,
            iy + ih * 0.5 + 5.6,
            Align::Left,
            label,
            1.0,
        );
        if selected {
            let cx = ix + iw - 18.0;
            let cy = iy + ih * 0.5;
            render::fill_round_rect_color(
                canvas,
                (cx - 4.0) * s,
                (cy - 4.0) * s,
                8.0 * s,
                8.0 * s,
                4.0 * s,
                render::rgba(247, 248, 250, 255),
            );
        }
    }
}

fn draw_modal(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    modal: &ChoiceModal,
    hover: Hit,
) {
    render::fill_round_rect(
        canvas,
        0.0,
        0.0,
        WIN_W * s,
        WIN_H * s,
        0.0,
        &solid(render::rgba(0, 0, 0, 178)),
    );
    let (card, buttons) = modal_layout(modal);
    let (x, y, w, h) = card;
    render::soft_shadow(canvas, x * s, y * s, w * s, h * s, 16.0 * s, 0.55, 6, 3.0 * s);
    render::fill_round_rect(
        canvas,
        x * s,
        y * s,
        w * s,
        h * s,
        16.0 * s,
        &solid(render::rgba(26, 27, 30, 255)),
    );
    render::stroke_round_rect(
        canvas,
        x * s + 0.6 * s,
        y * s + 0.6 * s,
        w * s - 1.2 * s,
        h * s - 1.2 * s,
        15.5 * s,
        render::rgba(255, 255, 255, 38),
        1.1 * s,
    );

    let title = match modal.kind {
        ModalKind::Save => pick(lang, "Sauvegarder la configuration", "Save configuration"),
        ModalKind::Import => pick(lang, "Importer une configuration", "Import a configuration"),
    };
    text(canvas, r, s, true, 20.0, TXT, x + 28.0, y + 42.0, Align::Left, title, 1.0);

    let (desc1, desc2): (&str, &str) = match (modal.kind, modal.has_style, modal.has_items) {
        (ModalKind::Save, _, _) => (
            pick(
                lang,
                "Choisissez ce que vous voulez enregistrer dans le fichier .rudo :",
                "Choose what you want to save in the .rudo file:",
            ),
            "",
        ),
        (ModalKind::Import, true, true) => (
            pick(
                lang,
                "Ce fichier contient le style graphique et les applications.",
                "This file contains the graphic style and the applications.",
            ),
            pick(lang, "Que voulez-vous importer ?", "What do you want to import?"),
        ),
        (ModalKind::Import, true, false) => (
            pick(
                lang,
                "Ce fichier contient uniquement le style graphique.",
                "This file contains the graphic style only.",
            ),
            pick(lang, "Que voulez-vous importer ?", "What do you want to import?"),
        ),
        _ => (
            pick(
                lang,
                "Ce fichier contient uniquement les applications et leur ordre.",
                "This file contains the applications and their order only.",
            ),
            pick(lang, "Que voulez-vous importer ?", "What do you want to import?"),
        ),
    };
    let max_w = (MODAL_W - 56.0) * s;
    let d1 = fit_text(r, false, 14.5 * s, desc1, max_w);
    text(canvas, r, s, false, 14.5, DIM, x + 28.0, y + 68.0, Align::Left, &d1, 1.0);
    if !desc2.is_empty() {
        let d2 = fit_text(r, false, 14.5 * s, desc2, max_w);
        text(canvas, r, s, false, 14.5, DIM, x + 28.0, y + 90.0, Align::Left, &d2, 1.0);
    }

    for (choice, rect) in buttons {
        let (rx, ry, rw, rh) = rect;
        let hit = match choice {
            Choice::Style => Hit::ModalStyle,
            Choice::Apps => Hit::ModalApps,
            Choice::All => Hit::ModalAll,
            Choice::Cancel => Hit::ModalCancel,
        };
        let hot = hover == hit;
        let label: &str = match (choice, modal.kind) {
            (Choice::Cancel, _) => pick(lang, "Annuler", "Cancel"),
            (Choice::Style, _) => pick(lang, "Style graphique uniquement", "Graphic style only"),
            (Choice::Apps, _) => pick(
                lang,
                "Applications et ordre uniquement",
                "Applications and order only",
            ),
            (Choice::All, ModalKind::Save) => pick(lang, "Tout sauvegarder", "Save everything"),
            (Choice::All, ModalKind::Import) => pick(lang, "Tout importer", "Import everything"),
        };
        let is_cancel = choice == Choice::Cancel;
        let bg = if hot {
            34
        } else if is_cancel {
            8
        } else {
            16
        };
        render::fill_round_rect(
            canvas,
            rx * s,
            ry * s,
            rw * s,
            rh * s,
            10.0 * s,
            &solid(render::rgba(255, 255, 255, bg)),
        );
        render::stroke_round_rect(
            canvas,
            rx * s + 0.5 * s,
            ry * s + 0.5 * s,
            rw * s - s,
            rh * s - s,
            10.0 * s,
            render::rgba(
                255,
                255,
                255,
                if hot {
                    62
                } else if is_cancel {
                    22
                } else {
                    36
                },
            ),
            1.0 * s,
        );
        let col = if is_cancel {
            if hot {
                [224, 226, 232, 255]
            } else {
                DIM
            }
        } else {
            TXT
        };
        text(
            canvas,
            r,
            s,
            !is_cancel,
            16.0,
            col,
            rx + rw * 0.5,
            ry + rh * 0.5 + 5.6,
            Align::Center,
            label,
            1.0,
        );
    }
}

/// Sélecteur de couleur intégré : carré saturation/valeur, bande de teinte, aperçu,
/// préréglages et boutons Annuler / Valider.
fn draw_color_modal(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    m: &ColorPickerModal,
    hover: Hit,
) {
    render::fill_round_rect(
        canvas,
        0.0,
        0.0,
        WIN_W * s,
        WIN_H * s,
        0.0,
        &solid(render::rgba(0, 0, 0, 178)),
    );
    let l = color_layout();
    let (x, y, w, h) = l.card;
    render::soft_shadow(canvas, x * s, y * s, w * s, h * s, 16.0 * s, 0.55, 6, 3.0 * s);
    render::fill_round_rect(
        canvas,
        x * s,
        y * s,
        w * s,
        h * s,
        16.0 * s,
        &solid(render::rgba(26, 27, 30, 255)),
    );
    render::stroke_round_rect(
        canvas,
        x * s + 0.6 * s,
        y * s + 0.6 * s,
        w * s - 1.2 * s,
        h * s - 1.2 * s,
        15.5 * s,
        render::rgba(255, 255, 255, 38),
        1.1 * s,
    );
    text(
        canvas,
        r,
        s,
        true,
        20.0,
        TXT,
        x + 26.0,
        y + 40.0,
        Align::Left,
        pick(lang, "Choisir une couleur", "Choose a colour"),
        1.0,
    );
    let cur = hsv_to_rgb(m.h, m.s, m.v);
    let hue_rgb = hsv_to_rgb(m.h, 1.0, 1.0);

    // ---- Carré saturation (X) / valeur (Y) ----
    let (sx, sy, sw, sh) = l.sv;
    let base = render::lgradient(
        sx * s,
        sy * s,
        (sx + sw) * s,
        sy * s,
        render::rgba(255, 255, 255, 255),
        render::rgba(hue_rgb[0], hue_rgb[1], hue_rgb[2], 255),
    );
    render::fill_round_rect(canvas, sx * s, sy * s, sw * s, sh * s, 10.0 * s, &base);
    if let Some(path) = render::round_rect_path(sx * s, sy * s, sw * s, sh * s, 10.0 * s) {
        let dark = render::vgradient(
            sx * s,
            sy * s,
            (sy + sh) * s,
            render::rgba(0, 0, 0, 0),
            render::rgba(0, 0, 0, 255),
        );
        canvas.fill_path(
            &path,
            &dark,
            tiny_skia::FillRule::Winding,
            tiny_skia::Transform::identity(),
            None,
        );
    }
    render::stroke_round_rect(
        canvas,
        sx * s + 0.5 * s,
        sy * s + 0.5 * s,
        sw * s - s,
        sh * s - s,
        10.0 * s,
        render::rgba(255, 255, 255, 40),
        1.0 * s,
    );
    let cx = sx + m.s * sw;
    let cy = sy + (1.0 - m.v) * sh;
    render::fill_round_rect(
        canvas,
        (cx - 8.5) * s,
        (cy - 8.5) * s,
        17.0 * s,
        17.0 * s,
        8.5 * s,
        &solid(render::rgba(12, 13, 16, 180)),
    );
    render::fill_round_rect(
        canvas,
        (cx - 6.5) * s,
        (cy - 6.5) * s,
        13.0 * s,
        13.0 * s,
        6.5 * s,
        &solid(render::rgba(255, 255, 255, 255)),
    );
    render::fill_round_rect_color(
        canvas,
        (cx - 4.5) * s,
        (cy - 4.5) * s,
        9.0 * s,
        9.0 * s,
        4.5 * s,
        render::rgba(cur[0], cur[1], cur[2], 255),
    );

    // ---- Bande de teinte ----
    let (hx, hy, hw, hh) = l.hue;
    let strips = 100usize;
    let inner_h = hh - 3.0;
    for i in 0..strips {
        let t = i as f32 / (strips - 1) as f32;
        let col = hsv_to_rgb(t * 360.0, 1.0, 1.0);
        render::fill_round_rect(
            canvas,
            (hx + 1.5) * s,
            (hy + 1.5 + t * inner_h) * s,
            (hw - 3.0) * s,
            (inner_h / strips as f32) * s + 0.6,
            0.0,
            &solid(render::rgba(col[0], col[1], col[2], 255)),
        );
    }
    render::stroke_round_rect(
        canvas,
        hx * s + 0.5 * s,
        hy * s + 0.5 * s,
        hw * s - s,
        hh * s - s,
        7.0 * s,
        render::rgba(255, 255, 255, 48),
        1.0 * s,
    );
    let py = (hy + 1.5 + (m.h / 360.0).clamp(0.0, 1.0) * inner_h).clamp(hy + 3.0, hy + hh - 3.0);
    render::fill_round_rect(
        canvas,
        (hx - 3.0) * s,
        (py - 2.5) * s,
        (hw + 6.0) * s,
        5.0 * s,
        2.5 * s,
        &solid(render::rgba(255, 255, 255, 250)),
    );
    render::stroke_round_rect(
        canvas,
        (hx - 3.0) * s,
        (py - 2.5) * s,
        (hw + 6.0) * s,
        5.0 * s,
        2.5 * s,
        render::rgba(0, 0, 0, 120),
        1.0 * s,
    );

    // ---- Aperçu courant / couleur d'origine / code hexadécimal ----
    let (px, py0, pw, ph) = l.preview;
    render::fill_round_rect_color(
        canvas,
        px * s,
        py0 * s,
        pw * s,
        ph * s,
        10.0 * s,
        render::rgba(cur[0], cur[1], cur[2], 255),
    );
    render::stroke_round_rect(
        canvas,
        px * s + 0.5 * s,
        py0 * s + 0.5 * s,
        pw * s - s,
        ph * s - s,
        10.0 * s,
        render::rgba(255, 255, 255, 64),
        1.0 * s,
    );
    let hex = rgb_to_hex(cur).to_uppercase();
    text(
        canvas,
        r,
        s,
        true,
        16.0,
        TXT,
        px + pw * 0.5,
        py0 + ph + 26.0,
        Align::Center,
        &hex,
        0.98,
    );
    text(
        canvas,
        r,
        s,
        false,
        12.0,
        FAINT,
        px,
        py0 + ph + 50.0,
        Align::Left,
        pick(lang, "Avant", "Original"),
        0.95,
    );
    let (ox, oy, ow, oh) = l.original;
    let orig_rgb = crate::config::parse_hex_color(&m.initial).unwrap_or([31, 34, 41]);
    render::fill_round_rect_color(
        canvas,
        ox * s,
        oy * s,
        ow * s,
        oh * s,
        8.0 * s,
        render::rgba(orig_rgb[0], orig_rgb[1], orig_rgb[2], 255),
    );
    render::stroke_round_rect(
        canvas,
        ox * s + 0.5 * s,
        oy * s + 0.5 * s,
        ow * s - s,
        oh * s - s,
        8.0 * s,
        render::rgba(255, 255, 255, 50),
        1.0 * s,
    );

    // ---- Préréglages ----
    for (i, rect) in &l.presets {
        let (rx, ry, rw, rh) = *rect;
        let c = COLOR_PRESETS[*i];
        let selected = c == cur;
        let hot = hover == Hit::ColorPreset(*i);
        render::fill_round_rect_color(
            canvas,
            rx * s,
            ry * s,
            rw * s,
            rh * s,
            6.0 * s,
            render::rgba(c[0], c[1], c[2], 255),
        );
        let (col, width) = if selected {
            (render::with_alpha(ACCENT, 1.0), 2.2 * s)
        } else if hot {
            (render::rgba(255, 255, 255, 190), 1.8 * s)
        } else {
            (render::rgba(255, 255, 255, 36), 1.0 * s)
        };
        render::stroke_round_rect(
            canvas,
            rx * s + 0.5 * s,
            ry * s + 0.5 * s,
            rw * s - s,
            rh * s - s,
            6.0 * s,
            col,
            width,
        );
    }

    // ---- Boutons ----
    draw_ghost_button(
        canvas,
        r,
        s,
        l.cancel,
        pick(lang, "Annuler", "Cancel"),
        15.0,
        hover == Hit::ColorCancel,
    );
    let (bx, by, bw, bh) = l.ok;
    let hot_ok = hover == Hit::ColorOk;
    let gp = render::lgradient(
        bx * s,
        by * s,
        (bx + bw) * s,
        by * s,
        render::with_alpha(ACCENT, if hot_ok { 1.0 } else { 0.92 }),
        render::with_alpha(ACCENT2, if hot_ok { 1.0 } else { 0.86 }),
    );
    render::fill_round_rect(canvas, bx * s, by * s, bw * s, bh * s, 10.0 * s, &gp);
    text(
        canvas,
        r,
        s,
        true,
        15.0,
        [20u8, 21, 24, 255],
        bx + bw * 0.5,
        by + bh * 0.5 + 5.2,
        Align::Center,
        pick(lang, "Valider", "Apply"),
        0.97,
    );
}

fn draw_add_modal(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    modal: &AddAppsModal,
    suggestions: &[SuggestedRow],
    hover: Hit,
) {
    render::fill_round_rect(
        canvas,
        0.0,
        0.0,
        WIN_W * s,
        WIN_H * s,
        0.0,
        &solid(render::rgba(0, 0, 0, 178)),
    );
    let n = suggestions.len();
    let scroll = modal.scroll.min(n.saturating_sub(ADD_MODAL_VISIBLE));
    let (card, rows, browse, close) = add_modal_layout(modal, n);
    let (x, y, w, h) = card;
    render::soft_shadow(canvas, x * s, y * s, w * s, h * s, 16.0 * s, 0.55, 6, 3.0 * s);
    render::fill_round_rect(
        canvas,
        x * s,
        y * s,
        w * s,
        h * s,
        16.0 * s,
        &solid(render::rgba(26, 27, 30, 255)),
    );
    render::stroke_round_rect(
        canvas,
        x * s + 0.6 * s,
        y * s + 0.6 * s,
        w * s - 1.2 * s,
        h * s - 1.2 * s,
        15.5 * s,
        render::rgba(255, 255, 255, 38),
        1.1 * s,
    );
    text(
        canvas,
        r,
        s,
        true,
        20.0,
        TXT,
        x + 28.0,
        y + 36.0,
        Align::Left,
        pick(lang, "Ajouter une application", "Add an application"),
        1.0,
    );
    // Barre de recherche (filtre instantané sur le nom ou le chemin).
    let (sx, sy, sw, sh) = add_modal_search_rect(card);
    render::fill_round_rect(
        canvas,
        sx * s,
        sy * s,
        sw * s,
        sh * s,
        9.0 * s,
        &solid(render::rgba(255, 255, 255, 13)),
    );
    render::stroke_round_rect(
        canvas,
        sx * s + 0.5 * s,
        sy * s + 0.5 * s,
        sw * s - s,
        sh * s - s,
        9.0 * s,
        render::with_alpha(ACCENT, 0.55),
        1.3 * s,
    );
    // Loupe
    let (gx, gy) = (sx + 19.0, sy + sh * 0.5 - 1.5);
    let icon_col = render::rgba(200, 204, 212, 235);
    render::stroke_round_rect(
        canvas,
        (gx - 5.5) * s,
        (gy - 5.5) * s,
        11.0 * s,
        11.0 * s,
        5.5 * s,
        icon_col,
        1.8 * s,
    );
    let mut handle = PathBuilder::new();
    handle.move_to((gx + 4.2) * s, (gy + 4.2) * s);
    handle.line_to((gx + 8.8) * s, (gy + 8.8) * s);
    if let Some(path) = handle.finish() {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color(icon_col);
        let stroke = Stroke {
            width: 1.8 * s,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        canvas.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
    let (shown_txt, shown_col) = if modal.search.is_empty() {
        (
            pick(
                lang,
                "Rechercher une application (nom ou chemin)…",
                "Search for an application (name or path)…",
            ),
            FAINT,
        )
    } else {
        (modal.search.as_str(), TXT)
    };
    let search_shown = tail_fit(r, false, 15.0 * s, shown_txt, (sw - 70.0) * s);
    let stx = sx + 38.0;
    text(
        canvas,
        r,
        s,
        false,
        15.0,
        shown_col,
        stx,
        sy + sh * 0.5 + 5.2,
        Align::Left,
        &search_shown,
        0.97,
    );
    // Curseur de saisie : au début quand le champ est vide, sinon après le texte saisi.
    let caret_x = if modal.search.is_empty() {
        stx
    } else {
        (stx + r.text_width(false, 15.0 * s, &search_shown) / s + 1.5).min(sx + sw - 14.0)
    };
    render::fill_round_rect(
        canvas,
        caret_x * s,
        (sy + 9.0) * s,
        1.6 * s,
        (sh - 18.0) * s,
        0.8 * s,
        &solid(render::with_alpha(ACCENT, 0.9)),
    );
    let desc = if modal.search.trim().is_empty() {
        match lang {
            Language::Fr => format!(
                "Menu Démarrer, Microsoft Store et dossiers ({n}) — molette, barre à droite ou tapez pour filtrer :"
            ),
            Language::En => format!(
                "Start menu, Microsoft Store and folders ({n}) — wheel, right scrollbar or type to filter:"
            ),
        }
    } else {
        match (lang, n) {
            (Language::Fr, 1) => "1 résultat — cliquez sur Ajouter :".to_string(),
            (Language::Fr, n) => format!("{n} résultats — cliquez sur Ajouter :"),
            (Language::En, 1) => "1 result — click Add:".to_string(),
            (Language::En, n) => format!("{n} results — click Add:"),
        }
    };
    let desc = fit_text(r, false, 14.0 * s, &desc, (ADD_MODAL_W - 56.0) * s);
    text(canvas, r, s, false, 14.0, DIM, x + 28.0, y + 104.0, Align::Left, &desc, 1.0);

    if n == 0 {
        let empty_msg = if modal.search.trim().is_empty() {
            pick(lang, "Aucune autre application suggérée.", "No other suggested application.")
        } else {
            pick(lang, "Aucune application trouvée.", "No application found.")
        };
        text(
            canvas,
            r,
            s,
            false,
            14.5,
            FAINT,
            x + 28.0,
            y + ADD_HEADER_H + 28.0,
            Align::Left,
            empty_msg,
            0.95,
        );
    }
    for (global_idx, rect) in &rows {
        let (rx, ry, rw, rh) = *rect;
        let Some(row) = suggestions.get(*global_idx) else {
            continue;
        };
        let hot = hover == Hit::ModalAddRow(*global_idx);
        if hot {
            render::fill_round_rect(
                canvas,
                rx * s,
                ry * s,
                rw * s,
                rh * s,
                9.0 * s,
                &solid(render::rgba(255, 255, 255, 22)),
            );
        }
        if let Some(icon) = row.icon {
            render::blit_scaled(
                canvas,
                icon,
                (rx + 6.0) * s,
                (ry + 7.0) * s,
                32.0 * s,
                32.0 * s,
                1.0,
                7.0 * s,
            );
        } else {
            render::fill_round_rect(
                canvas,
                (rx + 8.0) * s,
                (ry + 9.0) * s,
                28.0 * s,
                28.0 * s,
                7.0 * s,
                &solid(render::rgba(255, 255, 255, 24)),
            );
        }
        let text_x = rx + 48.0;
        let name_w = (rx + rw - text_x - 84.0) * s;
        let name = fit_text(r, true, 15.5 * s, &row.name, name_w);
        text(canvas, r, s, true, 15.5, TXT, text_x, ry + 21.0, Align::Left, &name, 0.96);
        let detail = fit_text(r, false, 12.5 * s, &row.detail, name_w);
        text(canvas, r, s, false, 12.5, FAINT, text_x, ry + 39.0, Align::Left, &detail, 0.95);
        text(
            canvas,
            r,
            s,
            true,
            14.5,
            if hot { [255, 255, 255, 255] } else { DIM },
            rx + rw - 12.0,
            ry + rh * 0.5 + 5.2,
            Align::Right,
            pick(lang, "Ajouter", "Add"),
            1.0,
        );
    }

    // Barre de défilement de la liste (piste + pouce déplaçable).
    let _ = scroll;
    if let Some(g) = add_modal_scrollbar(modal, n) {
        let (tx, ty, tw, th) = g.track;
        render::fill_round_rect(
            canvas,
            tx * s,
            ty * s,
            tw * s,
            th * s,
            tw * 0.5 * s,
            &solid(render::rgba(255, 255, 255, 24)),
        );
        let (_, yy, _, hh) = g.thumb;
        let hot_sb = hover == Hit::AddScrollbar;
        render::fill_round_rect(
            canvas,
            tx * s,
            yy * s,
            tw * s,
            hh * s,
            tw * 0.5 * s,
            &solid(render::rgba(235, 237, 241, if hot_sb { 255 } else { 200 })),
        );
    }

    let (bx, by, bw, bh) = browse;
    draw_ghost_button(
        canvas,
        r,
        s,
        (bx, by, bw, bh),
        pick(lang, "Rechercher dans le système…", "Search the system…"),
        15.0,
        hover == Hit::ModalAddBrowse,
    );
    let (cx, cy, cw, ch) = close;
    draw_ghost_button(
        canvas,
        r,
        s,
        (cx, cy, cw, ch),
        pick(lang, "Fermer", "Close"),
        15.0,
        hover == Hit::ModalAddClose,
    );
}

// ---- Onglet Icône ----

/// Paire de boutons de mode (segments) : « Tout partagé » / « Par écran ».
/// `selected` = index du bouton sélectionné.
#[allow(clippy::too_many_arguments)]
fn draw_mode_pair(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    rects: [(f32, f32, f32, f32); 2],
    labels: [&str; 2],
    selected: usize,
    hits: [Hit; 2],
    hover: Hit,
) {
    for i in 0..2 {
        let is_sel = selected == i;
        let hot = hover == hits[i];
        let (mx, my, mw, mh) = rects[i];
        let rad = 11.0 * s;
        if is_sel {
            let gp = render::lgradient(
                mx * s,
                my * s,
                (mx + mw) * s,
                my * s,
                render::with_alpha(ACCENT, 0.20),
                render::with_alpha(ACCENT2, 0.10),
            );
            render::fill_round_rect(canvas, mx * s, my * s, mw * s, mh * s, rad, &gp);
            render::stroke_round_rect(
                canvas,
                mx * s + 1.0 * s,
                my * s + 1.0 * s,
                mw * s - 2.0 * s,
                mh * s - 2.0 * s,
                rad - 1.0 * s,
                render::with_alpha(ACCENT, 0.90),
                1.8 * s,
            );
        } else {
            render::fill_round_rect(
                canvas,
                mx * s,
                my * s,
                mw * s,
                mh * s,
                rad,
                &solid(render::rgba(255, 255, 255, if hot { 26 } else { 12 })),
            );
            render::stroke_round_rect(
                canvas,
                mx * s + 0.5 * s,
                my * s + 0.5 * s,
                mw * s - s,
                mh * s - s,
                rad,
                render::rgba(255, 255, 255, if hot { 52 } else { 30 }),
                1.0 * s,
            );
        }
        let shown = fit_text(r, is_sel, 15.5 * s, labels[i], (mw - 24.0) * s);
        let col = if is_sel {
            [255u8, 255, 255, 255]
        } else {
            [212u8, 215, 222, 240]
        };
        text(
            canvas,
            r,
            s,
            is_sel,
            15.5,
            col,
            mx + mw * 0.5,
            my + mh * 0.5 + 5.5,
            Align::Center,
            &shown,
            1.0,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_icon(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    cfg: &Config,
    hover: Hit,
    active_slider: Option<usize>,
    ctx: &SettingsCtx,
    screens: &ScreenChoices,
) {
    let layout = icon_layout(cfg.shared_icons);

    // ---- Mode : mêmes icônes partout / icônes différentes selon l'écran ----
    let mode_labels = [
        pick(lang, "Mêmes icônes partout", "Same icons everywhere"),
        pick(lang, "Icônes différentes selon l'écran", "Different icons per screen"),
    ];
    draw_mode_pair(
        canvas,
        r,
        s,
        icon_mode_rects(),
        mode_labels,
        if cfg.shared_icons { 0 } else { 1 },
        [Hit::IconsShared, Hit::IconsIndependent],
        hover,
    );
    if let Some(chips_y) = layout.chips_y {
        draw_screen_chips(canvas, r, s, screens, screens.icon, hover, chips_y);
    }

    // ---- Curseurs (portée commune ou écran sélectionné dans les chips) ----
    for (local, &id) in tab_sliders(Tab::Icon).iter().enumerate() {
        let ry = icon_slider_row_y(cfg.shared_icons, local);
        draw_slider(
            canvas,
            r,
            s,
            lang,
            cfg,
            &ScreenSetting::default(),
            id,
            ry,
            active_slider == Some(id) || hover == Hit::Slider(id),
            ctx,
        );
    }
    // ---- Options d'affichage des icônes ----
    draw_section(canvas, r, s, "OPTIONS", layout.opt_section_y);
    let opts: [(&str, &str); 2] = match lang {
        Language::Fr => [
            (
                "Fond derrière les icônes",
                "Afficher une plaque derrière chaque icône, couleur réglable dans le menu Style",
            ),
            (
                "Agrandir le dock au survol",
                "Le fond du dock grandit avec l'icône survolée ; sinon l'icône surgit hors du dock",
            ),
        ],
        Language::En => [
            (
                "Background behind icons",
                "Draws a plate behind each icon; colour can be changed in the Style tab",
            ),
            (
                "Expand dock on hover",
                "The dock background grows with the hovered icon; otherwise the icon pops out of the dock",
            ),
        ],
    };
    for (i, (title, desc)) in opts.iter().enumerate() {
        let ry = icon_opt_row_y_for(cfg.shared_icons, i);
        let on = if i == 0 { cfg.icon_plates } else { cfg.expand_dock };
        draw_toggle_row(canvas, r, s, ry, title, desc, on, hover == Hit::IconOpt(i));
        if i + 1 < opts.len() {
            render::fill_round_rect(
                canvas,
                M * s,
                (ry + TOGGLE_ROW - 0.5) * s,
                (RIGHT - M) * s,
                1.0 * s,
                0.5 * s,
                &solid(render::rgba(255, 255, 255, 10)),
            );
        }
    }
    draw_note(
        canvas,
        r,
        s,
        pick(
            lang,
            "Rayon du zoom : distance (en tailles d'icônes) où les voisines commencent à grossir.",
            "Zoom radius: distance (in icon sizes) where neighbouring icons start to grow.",
        ),
        layout.note_y,
    );
    // Message dynamique : les curseurs « Taille des icônes » et « Espacement » sont
    // plafonnés pour que le dock ne déborde pas de l'écran ; à la limite, on l'explique.
    let at_limit = slider_at_fit_limit(cfg, SL_ICON_SIZE, ctx)
        || slider_at_fit_limit(cfg, SL_SPACING, ctx);
    let (limit_msg, limit_col) = if at_limit {
        (
            pick(
                lang,
                "Limite atteinte : augmenter plus ferait déborder le dock de l'écran.",
                "Limit reached: going higher would make the dock overflow the screen.",
            ),
            ACCENT,
        )
    } else {
        (
            pick(
                lang,
                "Taille des icônes et espacement sont plafonnés pour que le dock tienne sur l'écran.",
                "Icon size and spacing are capped so the dock fits on the screen.",
            ),
            FAINT,
        )
    };
    draw_note_colored(canvas, r, s, limit_msg, layout.limit_y, limit_col);

    // ---- Indicateur d'application en cours ----
    draw_section(
        canvas,
        r,
        s,
        pick(
            lang,
            "INDICATEUR D'APPLICATION EN COURS",
            "RUNNING APPLICATION INDICATOR",
        ),
        layout.ind_section_y,
    );
    let style_labels = [
        pick(lang, "Aucun", "None"),
        pick(lang, "Rond", "Dot"),
        pick(lang, "Barre (trait)", "Bar (line)"),
    ];
    let style_values = [
        IndicatorStyle::None,
        IndicatorStyle::Dot,
        IndicatorStyle::Bar,
    ];
    for (i, rect) in indicator_style_rects_for(cfg.shared_icons).iter().enumerate() {
        draw_choice_button(
            canvas,
            r,
            s,
            *rect,
            style_labels[i],
            cfg.indicator_style == style_values[i],
            hover == Hit::IndicatorStyle(i),
            false,
        );
    }
    let side_labels = [
        pick(lang, "Vers le bord de l'écran", "Toward screen edge"),
        pick(lang, "Vers l'intérieur", "Inward"),
    ];
    let side_values = [IndicatorSide::Edge, IndicatorSide::Inner];
    let dim_side = cfg.indicator_style == IndicatorStyle::None;
    for (i, rect) in indicator_side_rects_for(cfg.shared_icons).iter().enumerate() {
        draw_choice_button(
            canvas,
            r,
            s,
            *rect,
            side_labels[i],
            cfg.indicator_side == side_values[i],
            hover == Hit::IndicatorSide(i),
            dim_side,
        );
    }
    draw_note(
        canvas,
        r,
        s,
        pick(
            lang,
            "Intérieur : de l'autre côté des icônes selon le bord du dock (ex. sous les icônes en haut).",
            "Inner: opposite side of the icons for the dock edge (e.g. below icons on a top dock).",
        ),
        layout.ind_note_y,
    );
}

/// Petit bouton de choix (souligné en blanc s'il est sélectionné).
#[allow(clippy::too_many_arguments)]
fn draw_choice_button(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    rect: (f32, f32, f32, f32),
    label: &str,
    selected: bool,
    hot: bool,
    dim: bool,
) {
    let (x, y, w, h) = rect;
    let rad = 10.0 * s;
    let a = if dim { 0.45 } else { 1.0 };
    if selected {
        let gp = render::lgradient(
            x * s,
            y * s,
            (x + w) * s,
            y * s,
            render::with_alpha(ACCENT, 0.20 * a),
            render::with_alpha(ACCENT2, 0.10 * a),
        );
        render::fill_round_rect(canvas, x * s, y * s, w * s, h * s, rad, &gp);
        render::stroke_round_rect(
            canvas,
            x * s + 1.0 * s,
            y * s + 1.0 * s,
            w * s - 2.0 * s,
            h * s - 2.0 * s,
            rad - 1.0 * s,
            render::with_alpha(ACCENT, 0.9 * a),
            1.8 * s,
        );
    } else {
        render::fill_round_rect(
            canvas,
            x * s,
            y * s,
            w * s,
            h * s,
            rad,
            &solid(render::rgba(255, 255, 255, if hot { 26 } else { 12 })),
        );
        render::stroke_round_rect(
            canvas,
            x * s + 0.5 * s,
            y * s + 0.5 * s,
            w * s - s,
            h * s - s,
            rad,
            render::rgba(255, 255, 255, if dim { 20 } else if hot { 52 } else { 30 }),
            1.0 * s,
        );
    }
    let base_col: [u8; 4] = if selected {
        [255, 255, 255, 255]
    } else if dim {
        [150, 154, 162, 190]
    } else {
        [212, 215, 222, 240]
    };
    let shown = fit_text(r, selected, 15.0 * s, label, (w - 20.0) * s);
    text(
        canvas,
        r,
        s,
        selected,
        15.0,
        base_col,
        x + w * 0.5,
        y + h * 0.5 + 5.4,
        Align::Center,
        &shown,
        0.98,
    );
}

// ---- Onglet Position ----

fn draw_monitor_glyph(
    canvas: &mut Pixmap,
    s: f32,
    x: f32,
    y: f32,
    edge: DockPosition,
    color: tiny_skia::Color,
    bar: tiny_skia::Color,
) {
    render::stroke_round_rect(canvas, x * s, y * s, 24.0 * s, 17.0 * s, 3.0 * s, color, 1.6 * s);
    match edge {
        DockPosition::Bottom => {
            render::fill_round_rect(canvas, (x + 4.0) * s, (y + 12.0) * s, 16.0 * s, 2.4 * s, 1.2 * s, &solid(bar));
        }
        DockPosition::Top => {
            render::fill_round_rect(canvas, (x + 4.0) * s, (y + 2.6) * s, 16.0 * s, 2.4 * s, 1.2 * s, &solid(bar));
        }
        DockPosition::Left => {
            render::fill_round_rect(canvas, (x + 2.6) * s, (y + 4.0) * s, 2.4 * s, 9.2 * s, 1.2 * s, &solid(bar));
        }
        DockPosition::Right => {
            render::fill_round_rect(canvas, (x + 19.0) * s, (y + 4.0) * s, 2.4 * s, 9.2 * s, 1.2 * s, &solid(bar));
        }
    }
    render::fill_round_rect(canvas, (x + 9.0) * s, (y + 17.0) * s, 6.0 * s, 2.2 * s, 1.0 * s, &solid(color));
    render::fill_round_rect(canvas, (x + 5.5) * s, (y + 18.6) * s, 13.0 * s, 1.8 * s, 0.9 * s, &solid(color));
}

#[allow(clippy::too_many_arguments)]
fn draw_position(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    cfg: &Config,
    hover: Hit,
    active_slider: Option<usize>,
    screens: &ScreenChoices,
    ctx: &SettingsCtx,
) {
    let n = screens.rows.len().max(1);

    // ---- Écrans : une case à cocher par écran détecté ----
    draw_section(canvas, r, s, pick(lang, "ÉCRANS", "DISPLAYS"), 96.0);
    for (i, row) in screens.rows.iter().enumerate().take(8) {
        let (rx, ry, rw, rh) = screen_row_rect(i);
        let editing = i == screens.edit;
        let hot_check = hover == Hit::ScreenCheck(i);
        let hot_row = hover == Hit::ScreenPick(i);
        // Fond de ligne : l'écran en cours de réglage est encadré en blanc.
        let bg_alpha = if editing { 22 } else if hot_row || hot_check { 14 } else { 7 };
        render::fill_round_rect(
            canvas,
            rx * s,
            ry * s,
            rw * s,
            rh * s,
            8.0 * s,
            &solid(render::rgba(255, 255, 255, bg_alpha)),
        );
        if editing {
            render::stroke_round_rect(
                canvas,
                rx * s + 0.75 * s,
                ry * s + 0.75 * s,
                rw * s - 1.5 * s,
                rh * s - 1.5 * s,
                8.0 * s,
                render::with_alpha(ACCENT, 0.85),
                1.5 * s,
            );
        }
        // Case à cocher (afficher le dock sur cet écran).
        let cb = 18.0;
        let cx = rx + 12.0;
        let cy = ry + (rh - cb) * 0.5;
        if row.enabled {
            render::fill_round_rect_color(
                canvas,
                cx * s,
                cy * s,
                cb * s,
                cb * s,
                5.0 * s,
                render::rgba(244, 245, 247, 255),
            );
            draw_check(
                canvas,
                (cx + cb * 0.5) * s,
                (cy + cb * 0.5) * s,
                4.6 * s,
                render::rgba(22, 23, 26, 255),
                2.0 * s,
            );
        } else {
            render::stroke_round_rect(
                canvas,
                cx * s,
                cy * s,
                cb * s,
                cb * s,
                5.0 * s,
                render::rgba(255, 255, 255, if hot_check { 150 } else { 78 }),
                1.5 * s,
            );
        }
        // Libellé + détail (résolution) à droite.
        let detail_w = r.text_width(false, 12.5 * s, &row.detail) / s;
        let label_x = rx + 42.0;
        let max_label = (rx + rw - 14.0 - detail_w - 14.0 - label_x).max(40.0);
        let label = fit_text(r, true, 15.5 * s, &row.label, max_label * s);
        let label_col = if row.enabled { TXT } else { DIM };
        text(
            canvas,
            r,
            s,
            true,
            15.5,
            label_col,
            label_x,
            ry + rh * 0.5 + 5.5,
            Align::Left,
            &label,
            0.97,
        );
        text(
            canvas,
            r,
            s,
            false,
            12.5,
            FAINT,
            rx + rw - 14.0,
            ry + rh * 0.5 + 4.5,
            Align::Right,
            &row.detail,
            0.95,
        );
    }
    let list_end = screen_list_end(n);
    draw_note(
        canvas,
        r,
        s,
        pick(
            lang,
            "Cochez un écran pour y afficher le dock ; cliquez sur une ligne pour régler sa position et ses coins.",
            "Tick a display to show the dock on it; click a row to adjust its position and corners.",
        ),
        list_end + 24.0,
    );

    // ---- Position (indépendante pour l'écran en cours de réglage) ----
    let pos_title = format!(
        "{} · {}",
        pick(lang, "POSITION À L'ÉCRAN", "SCREEN POSITION"),
        screens.edit_label.to_uppercase()
    );
    draw_section(canvas, r, s, &pos_title, pos_section_y(n));

    let rects = pos_button_rects_for(n);
    let buttons = [
        (
            DockPosition::Bottom,
            Hit::PosBottom,
            pick(lang, "Bas", "Bottom"),
        ),
        (DockPosition::Top, Hit::PosTop, pick(lang, "Haut", "Top")),
        (DockPosition::Left, Hit::PosLeft, pick(lang, "Gauche", "Left")),
        (
            DockPosition::Right,
            Hit::PosRight,
            pick(lang, "Droite", "Right"),
        ),
    ];
    for (idx, (pos, hit, label)) in buttons.iter().enumerate() {
        let selected = screens.edit_setting.position == *pos;
        let hot = hover == *hit;
        let (rx, ry, rw, rh) = rects[idx];
        let rad = 12.0 * s;
        if selected {
            let gp = render::lgradient(
                rx * s,
                ry * s,
                (rx + rw) * s,
                ry * s,
                render::with_alpha(ACCENT, 0.20),
                render::with_alpha(ACCENT2, 0.10),
            );
            render::fill_round_rect(canvas, rx * s, ry * s, rw * s, rh * s, rad, &gp);
            render::stroke_round_rect(
                canvas,
                rx * s + 1.0 * s,
                ry * s + 1.0 * s,
                rw * s - 2.0 * s,
                rh * s - 2.0 * s,
                rad - 1.0 * s,
                render::with_alpha(ACCENT, 0.90),
                1.8 * s,
            );
        } else {
            render::fill_round_rect(
                canvas,
                rx * s,
                ry * s,
                rw * s,
                rh * s,
                rad,
                &solid(render::rgba(255, 255, 255, if hot { 26 } else { 12 })),
            );
            render::stroke_round_rect(
                canvas,
                rx * s + 0.5 * s,
                ry * s + 0.5 * s,
                rw * s - s,
                rh * s - s,
                rad,
                render::rgba(255, 255, 255, if hot { 52 } else { 30 }),
                1.0 * s,
            );
        }
        let txt_col = if selected {
            [255u8, 255, 255, 255]
        } else {
            [212u8, 215, 222, 240]
        };
        let glyph_col = if selected {
            render::with_alpha(ACCENT, 1.0)
        } else {
            render::rgba(170, 174, 182, 230)
        };
        let bar_col = if selected {
            render::with_alpha(ACCENT, 1.0)
        } else {
            render::rgba(170, 174, 182, 210)
        };
        let tw = r.text_width(true, 17.5 * s, label) / s;
        let content_w = 24.0 + 10.0 + tw;
        let sx = rx + (rw - content_w) * 0.5;
        draw_monitor_glyph(canvas, s, sx, ry + (rh - 20.5) * 0.5, *pos, glyph_col, bar_col);
        text(
            canvas,
            r,
            s,
            selected,
            17.5,
            txt_col,
            sx + 24.0 + 10.0,
            ry + rh * 0.5 + 6.0,
            Align::Left,
            label,
            1.0,
        );
    }

    // ---- Marge (commune à tous les écrans) ----
    draw_section(canvas, r, s, pick(lang, "MARGE", "MARGIN"), margin_section_y(n));
    let row_y = margin_row_y(n);
    draw_slider(
        canvas,
        r,
        s,
        lang,
        cfg,
        &screens.edit_setting,
        SL_MARGIN,
        row_y,
        active_slider == Some(SL_MARGIN) || hover == Hit::Slider(SL_MARGIN),
        ctx,
    );
    draw_note(
        canvas,
        r,
        s,
        pick(
            lang,
            "Espace entre le dock et le bord de la zone de travail (0 = collé au bord).",
            "Space between the dock and the edge of the work area (0 = flush with the edge).",
        ),
        row_y + 74.0,
    );
    draw_note(
        canvas,
        r,
        s,
        pick(
            lang,
            "Chaque écran coché a sa propre position ; le dock reste centré sur chaque écran.",
            "Each ticked display has its own edge; the dock stays centred on every display.",
        ),
        row_y + 98.0,
    );

    // ---- Niveau (comme « Level » de RocketDock) ----
    draw_section(canvas, r, s, pick(lang, "NIVEAU", "LEVEL"), niveau_section_y(n));
    let lrects = level_button_rects(n);
    let levels = [
        (
            DockLevel::Top,
            Hit::LevelTop,
            pick(lang, "Au premier plan", "Always on top"),
        ),
        (
            DockLevel::Bottom,
            Hit::LevelBottom,
            pick(lang, "À l'arrière plan", "In background"),
        ),
    ];
    for (idx, (lvl, hit, label)) in levels.iter().enumerate() {
        let selected = cfg.dock_level == *lvl;
        let hot = hover == *hit;
        let (lx, ly, lw, lh) = lrects[idx];
        let rad = 12.0 * s;
        if selected {
            let gp = render::lgradient(
                lx * s,
                ly * s,
                (lx + lw) * s,
                ly * s,
                render::with_alpha(ACCENT, 0.20),
                render::with_alpha(ACCENT2, 0.10),
            );
            render::fill_round_rect(canvas, lx * s, ly * s, lw * s, lh * s, rad, &gp);
            render::stroke_round_rect(
                canvas,
                lx * s + 1.0 * s,
                ly * s + 1.0 * s,
                lw * s - 2.0 * s,
                lh * s - 2.0 * s,
                rad - 1.0 * s,
                render::with_alpha(ACCENT, 0.90),
                1.8 * s,
            );
        } else {
            render::fill_round_rect(
                canvas,
                lx * s,
                ly * s,
                lw * s,
                lh * s,
                rad,
                &solid(render::rgba(255, 255, 255, if hot { 26 } else { 12 })),
            );
            render::stroke_round_rect(
                canvas,
                lx * s + 0.5 * s,
                ly * s + 0.5 * s,
                lw * s - s,
                lh * s - s,
                rad,
                render::rgba(255, 255, 255, if hot { 52 } else { 30 }),
                1.0 * s,
            );
        }
        // Petit glyphe : deux fenêtres superposées, la fenêtre « dock » devant ou derrière.
        let gx = lx + 16.0;
        let gy = ly + (lh - 19.0) * 0.5;
        let front_top = *lvl == DockLevel::Top;
        let back_col = if selected {
            render::with_alpha(ACCENT2, 0.55)
        } else {
            render::rgba(140, 144, 152, 175)
        };
        let front_col = if selected {
            render::with_alpha(ACCENT, 1.0)
        } else {
            render::rgba(205, 208, 215, 230)
        };
        let inner_col = if selected {
            render::rgba(24, 25, 28, 200)
        } else {
            render::rgba(24, 25, 28, 170)
        };
        let (fx, fy, bx, by) = if front_top {
            (gx, gy, gx + 5.0, gy + 5.0)
        } else {
            (gx + 5.0, gy + 5.0, gx, gy)
        };
        render::fill_round_rect(canvas, bx * s, by * s, 18.0 * s, 14.0 * s, 3.0 * s, &solid(back_col));
        render::fill_round_rect(canvas, fx * s, fy * s, 18.0 * s, 14.0 * s, 3.0 * s, &solid(front_col));
        render::fill_round_rect(
            canvas,
            (fx + 4.0) * s,
            (fy + 4.5) * s,
            10.0 * s,
            2.0 * s,
            1.0 * s,
            &solid(inner_col),
        );
        let txt_col = if selected {
            [255u8, 255, 255, 255]
        } else {
            [212u8, 215, 222, 240]
        };
        let shown = fit_text(r, selected, 16.5 * s, label, (lw - 60.0) * s);
        text(
            canvas,
            r,
            s,
            selected,
            16.5,
            txt_col,
            lx + 46.0,
            ly + lh * 0.5 + 5.8,
            Align::Left,
            &shown,
            1.0,
        );
    }
    let note_y = niveau_buttons_y(n) + LEVEL_H + 26.0;
    if note_y + 6.0 < WIN_H {
        draw_note(
            canvas,
            r,
            s,
            pick(
                lang,
                "Au premier plan : au-dessus des fenêtres. À l'arrière plan : derrière les fenêtres.",
                "Always on top: above all windows. In background: behind other windows.",
            ),
            note_y,
        );
    }
}

// ---- Onglet Style ----

#[allow(clippy::too_many_arguments)]
fn draw_style(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    cfg: &Config,
    hover: Hit,
    active_slider: Option<usize>,
    screens: &ScreenChoices,
    ctx: &SettingsCtx,
) {
    let sl = style_layout(cfg);
    draw_section(canvas, r, s, pick(lang, "THÈME", "THEME"), 96.0);
    for (i, theme) in Theme::ALL.iter().enumerate() {
        let (tx, ty, tw, th) = theme_rect(i);
        let selected = cfg.theme == *theme;
        let hot = hover == Hit::Theme(i);
        let (c0, c1) = render::theme_swatch_colors(
            *theme,
            &cfg.custom_bg,
            &cfg.custom_bg2,
            cfg.custom_gradient,
        );
        let (px0, py0, pw0, ph0) = (tx * s, ty * s, tw * s, th * s);
        let rad = 12.0 * s;
        let paint = render::lgradient(
            px0,
            py0,
            px0 + pw0,
            py0 + ph0,
            render::rgba(c0[0], c0[1], c0[2], 255),
            render::rgba(c1[0], c1[1], c1[2], 255),
        );
        render::fill_round_rect(canvas, px0, py0, pw0, ph0, rad, &paint);
        let lum = 0.299 * c0[0] as f32 + 0.587 * c0[1] as f32 + 0.114 * c0[2] as f32;
        let dark_label = lum < 165.0;
        let veil = render::vgradient(
            px0,
            py0 + ph0 * 0.4,
            py0 + ph0,
            render::rgba(0, 0, 0, 0),
            if dark_label {
                render::rgba(0, 0, 0, 104)
            } else {
                render::rgba(255, 255, 255, 120)
            },
        );
        if let Some(p) = render::round_rect_path(px0, py0, pw0, ph0, rad) {
            canvas.fill_path(&p, &veil, tiny_skia::FillRule::Winding, Transform::identity(), None);
        }
        let label_color = if dark_label {
            [255u8, 255, 255, 246]
        } else {
            [26u8, 34, 50, 246]
        };
        let label = fit_text(r, true, 15.0 * s, theme.label_lang(lang), (tw - 20.0) * s);
        text(
            canvas,
            r,
            s,
            true,
            15.0,
            label_color,
            tx + 11.0,
            ty + th - 15.0,
            Align::Left,
            &label,
            1.0,
        );
        if selected {
            render::stroke_round_rect(
                canvas,
                px0 + 1.25 * s,
                py0 + 1.25 * s,
                pw0 - 2.5 * s,
                ph0 - 2.5 * s,
                rad - 1.25 * s,
                render::with_alpha(ACCENT, 1.0),
                2.5 * s,
            );
            let cx = px0 + pw0 - 18.0 * s;
            let cy = py0 + 18.0 * s;
            render::fill_round_rect_color(
                canvas,
                cx - 9.5 * s,
                cy - 9.5 * s,
                19.0 * s,
                19.0 * s,
                9.5 * s,
                render::rgba(247, 248, 250, 255),
            );
            draw_check(canvas, cx, cy, 4.8 * s, render::rgba(22, 23, 26, 255), 2.1 * s);
        } else if hot {
            render::stroke_round_rect(
                canvas,
                px0 + 1.0 * s,
                py0 + 1.0 * s,
                pw0 - 2.0 * s,
                ph0 - 2.0 * s,
                rad - 1.0 * s,
                render::rgba(255, 255, 255, 120),
                1.6 * s,
            );
        } else {
            render::stroke_round_rect(
                canvas,
                px0 + 0.75 * s,
                py0 + 0.75 * s,
                pw0 - 1.5 * s,
                ph0 - 1.5 * s,
                rad - 0.75 * s,
                render::rgba(255, 255, 255, 28),
                1.0 * s,
            );
        }
    }

    // ---- Thème « Personnalisé » : une couleur ou dégradé (visible seulement si Custom) ----
    if cfg.theme == Theme::Custom {
        let mode_labels = [
            pick(lang, "Une couleur", "Single colour"),
            pick(lang, "Dégradé", "Gradient"),
        ];
        for (i, rect) in sl.custom_mode.iter().enumerate() {
            let selected = if i == 1 {
                cfg.custom_gradient
            } else {
                !cfg.custom_gradient
            };
            let hot = hover == Hit::CustomMode(i);
            draw_choice_button(canvas, r, s, *rect, mode_labels[i], selected, hot, false);
        }
        let draw_color_row = |canvas: &mut Pixmap,
                              rect: (f32, f32, f32, f32),
                              hex: &str,
                              label: &str,
                              hit: Hit| {
            let (cx0, cy0, cw, ch) = rect;
            let hot_col = hover == hit;
            let rgb = crate::config::parse_hex_color(hex).unwrap_or([43, 47, 58]);
            render::fill_round_rect(
                canvas,
                cx0 * s,
                cy0 * s,
                cw * s,
                ch * s,
                10.0 * s,
                &solid(render::rgba(255, 255, 255, if hot_col { 20 } else { 12 })),
            );
            render::stroke_round_rect(
                canvas,
                cx0 * s + 0.5 * s,
                cy0 * s + 0.5 * s,
                cw * s - s,
                ch * s - s,
                10.0 * s,
                render::rgba(255, 255, 255, if hot_col { 76 } else { 40 }),
                1.0 * s,
            );
            let sw = 22.0;
            let sx = cx0 + 10.0;
            let sy = cy0 + (ch - sw) * 0.5;
            render::fill_round_rect_color(
                canvas,
                sx * s,
                sy * s,
                sw * s,
                sw * s,
                6.0 * s,
                render::rgba(rgb[0], rgb[1], rgb[2], 255),
            );
            render::stroke_round_rect(
                canvas,
                sx * s,
                sy * s,
                sw * s,
                sw * s,
                6.0 * s,
                render::rgba(255, 255, 255, 90),
                1.0 * s,
            );
            let title_shown = fit_text(r, true, 14.5 * s, label, (cw - 128.0) * s);
            text(
                canvas,
                r,
                s,
                true,
                14.5,
                TXT,
                cx0 + 40.0,
                cy0 + ch * 0.5 + 5.0,
                Align::Left,
                &title_shown,
                0.97,
            );
            let hex_txt = crate::config::normalize_hex_color(hex)
                .unwrap_or_else(|| hex.to_string())
                .to_uppercase();
            let hex_w = r.text_width(true, 14.5 * s, &hex_txt) / s;
            text(
                canvas,
                r,
                s,
                true,
                14.5,
                ACCENT,
                cx0 + cw - 12.0,
                cy0 + ch * 0.5 + 5.0,
                Align::Right,
                &hex_txt,
                0.97,
            );
            if cw > 380.0 {
                let modify = pick(lang, "Modifier…", "Change…");
                text(
                    canvas,
                    r,
                    s,
                    false,
                    13.0,
                    FAINT,
                    cx0 + cw - 12.0 - hex_w - 12.0,
                    cy0 + ch * 0.5 + 4.5,
                    Align::Right,
                    modify,
                    0.95,
                );
            }
        };
        if cfg.custom_gradient {
            if let Some(r0) = sl.custom_colors.first() {
                draw_color_row(
                    canvas,
                    *r0,
                    &cfg.custom_bg,
                    pick(lang, "Couleur 1 (haut)", "Colour 1 (top)"),
                    Hit::CustomColor,
                );
            }
            if let Some(r1) = sl.custom_colors.get(1) {
                draw_color_row(
                    canvas,
                    *r1,
                    &cfg.custom_bg2,
                    pick(lang, "Couleur 2 (bas)", "Colour 2 (bottom)"),
                    Hit::CustomColor2,
                );
            }
        } else if let Some(r0) = sl.custom_colors.first() {
            draw_color_row(
                canvas,
                *r0,
                &cfg.custom_bg,
                pick(lang, "Couleur du fond", "Background colour"),
                Hit::CustomColor,
            );
        }
    }
    // ---- Arrondi des coins (4 coins indépendants, par écran) ----
    draw_section(
        canvas,
        r,
        s,
        pick(lang, "ARRONDI DES COINS", "CORNER ROUNDING"),
        sl.corners_section_y,
    );
    draw_screen_chips(canvas, r, s, screens, screens.edit, hover, sl.chips_y);
    for (local, &id) in [
        SL_RADIUS_TL,
        SL_RADIUS_TR,
        SL_RADIUS_BR,
        SL_RADIUS_BL,
    ]
    .iter()
    .enumerate()
    {
        let ry = sl.corner_y0 + local as f32 * sl.corner_step;
        draw_slider(
            canvas,
            r,
            s,
            lang,
            cfg,
            &screens.edit_setting,
            id,
            ry,
            active_slider == Some(id) || hover == Hit::Slider(id),
            ctx,
        );
    }

    // ---- Fond ----
    draw_section(canvas, r, s, pick(lang, "FOND", "BACKGROUND"), sl.fond_section_y);
    draw_slider(
        canvas,
        r,
        s,
        lang,
        cfg,
        &screens.edit_setting,
        SL_OPACITY,
        sl.opacity_y,
        active_slider == Some(SL_OPACITY) || hover == Hit::Slider(SL_OPACITY),
        ctx,
    );
    draw_note(
        canvas,
        r,
        s,
        pick(
            lang,
            "L'opacité s'applique au fond du dock ; les icônes et les étiquettes restent opaques.",
            "Opacity applies to the dock background; icons and labels stay opaque.",
        ),
        sl.note_y,
    );

    // ---- Plaque derrière les icônes : couleur (visible seulement si l'option est cochée) ----
    if let Some(prect) = sl.plate_color {
        draw_section(
            canvas,
            r,
            s,
            pick(lang, "PLAQUE DERRIÈRE LES ICÔNES", "PLATE BEHIND ICONS"),
            sl.plate_section_y,
        );
        let (cx0, cy0, cw, ch) = prect;
        let hot = hover == Hit::PlateColor;
        let rgb = crate::config::parse_hex_color(&cfg.plate_color).unwrap_or([31, 34, 41]);
        render::fill_round_rect(
            canvas,
            cx0 * s,
            cy0 * s,
            cw * s,
            ch * s,
            10.0 * s,
            &solid(render::rgba(255, 255, 255, if hot { 20 } else { 12 })),
        );
        render::stroke_round_rect(
            canvas,
            cx0 * s + 0.5 * s,
            cy0 * s + 0.5 * s,
            cw * s - s,
            ch * s - s,
            10.0 * s,
            render::rgba(255, 255, 255, if hot { 76 } else { 40 }),
            1.0 * s,
        );
        let sw = 22.0;
        let sx = cx0 + 10.0;
        let sy = cy0 + (ch - sw) * 0.5;
        render::fill_round_rect_color(
            canvas,
            sx * s,
            sy * s,
            sw * s,
            sw * s,
            6.0 * s,
            render::rgba(rgb[0], rgb[1], rgb[2], 255),
        );
        render::stroke_round_rect(
            canvas,
            sx * s,
            sy * s,
            sw * s,
            sw * s,
            6.0 * s,
            render::rgba(255, 255, 255, 90),
            1.0 * s,
        );
        let title = pick(lang, "Couleur de la plaque", "Plate colour");
        let title_shown = fit_text(r, true, 14.5 * s, title, (cw - 160.0) * s);
        text(
            canvas,
            r,
            s,
            true,
            14.5,
            TXT,
            cx0 + 40.0,
            cy0 + ch * 0.5 + 5.0,
            Align::Left,
            &title_shown,
            0.97,
        );
        let hex_txt = crate::config::normalize_hex_color(&cfg.plate_color)
            .unwrap_or_else(|| cfg.plate_color.clone())
            .to_uppercase();
        let hex_w = r.text_width(true, 14.5 * s, &hex_txt) / s;
        text(
            canvas,
            r,
            s,
            true,
            14.5,
            ACCENT,
            cx0 + cw - 12.0,
            cy0 + ch * 0.5 + 5.0,
            Align::Right,
            &hex_txt,
            0.97,
        );
        let modify = pick(lang, "Modifier…", "Change…");
        text(
            canvas,
            r,
            s,
            false,
            13.0,
            FAINT,
            cx0 + cw - 12.0 - hex_w - 12.0,
            cy0 + ch * 0.5 + 4.5,
            Align::Right,
            modify,
            0.95,
        );
    }
}
// ---- Onglet Applications ----

#[allow(clippy::too_many_arguments)]
fn draw_applications(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    cfg: &Config,
    apps: &[AppRow],
    scroll: usize,
    hover: Hit,
    screens: &ScreenChoices,
) {
    let independent = !cfg.shared_apps;
    draw_section(canvas, r, s, pick(lang, "APPLICATIONS", "APPLICATIONS"), 96.0);

    // ---- Mode : mêmes applications partout / une liste indépendante par écran ----
    let mode_labels = [
        pick(lang, "Mêmes applications partout", "Same apps everywhere"),
        pick(lang, "Une liste par écran", "One list per screen"),
    ];
    draw_mode_pair(
        canvas,
        r,
        s,
        app_mode_rects(),
        mode_labels,
        if independent { 1 } else { 0 },
        [Hit::AppsShared, Hit::AppsIndependent],
        hover,
    );

    if independent {
        draw_screen_chips(canvas, r, s, screens, screens.edit, hover, APP_CHIP_Y);
    }
    let list_y = app_list_y(independent);
    let total = apps.len();
    if total == 0 {
        text(
            canvas,
            r,
            s,
            false,
            15.0,
            FAINT,
            M,
            list_y + 24.0,
            Align::Left,
            pick(
                lang,
                "Aucune application dans le dock. Ajoutez-en une ci-dessous.",
                "No application in the dock yet. Add one below.",
            ),
            0.95,
        );
    }
    let visible = total.saturating_sub(scroll).min(APP_VISIBLE);
    for local in 0..visible {
        let idx = scroll + local;
        let Some(row) = apps.get(idx) else { continue };
        let ry = list_y + local as f32 * APP_ROW_H;
        let (gear_rect, cross_rect) = app_row_action_rects(local, list_y);
        let drag_rect = app_row_drag_rect(local, list_y);
        let hot_edit = hover == Hit::AppEdit(idx);
        let hot_remove = hover == Hit::AppRemove(idx);
        let hot_drag = hover == Hit::AppDrag(idx);
        let row_hot = hot_edit || hot_remove || hot_drag;
        if row_hot {
            render::fill_round_rect(
                canvas,
                (M - 8.0) * s,
                (ry + 2.0) * s,
                (RIGHT - M + 16.0) * s,
                (APP_ROW_H - 4.0) * s,
                8.0 * s,
                &solid(render::rgba(255, 255, 255, if hot_drag { 22 } else { 10 })),
            );
        } else if idx % 2 == 1 {
            render::fill_round_rect(
                canvas,
                (M - 8.0) * s,
                (ry + 2.0) * s,
                (RIGHT - M + 16.0) * s,
                (APP_ROW_H - 4.0) * s,
                8.0 * s,
                &solid(render::rgba(255, 255, 255, 5)),
            );
        }
        // Poignée de glisser-déposer : 6 points (2 colonnes x 3 lignes) à gauche de la ligne.
        let hx = drag_rect.0 + drag_rect.2 * 0.5;
        let hy = drag_rect.1 + drag_rect.3 * 0.5;
        let dot_col = if hot_drag {
            render::rgba(250, 251, 253, 255)
        } else {
            render::rgba(168, 172, 182, 185)
        };
        for (dx, dy) in [
            (-4.5, -6.0),
            (4.5, -6.0),
            (-4.5, 0.0),
            (4.5, 0.0),
            (-4.5, 6.0),
            (4.5, 6.0),
        ] {
            render::fill_round_rect_color(
                canvas,
                (hx + dx) * s - 1.8 * s,
                (hy + dy) * s - 1.8 * s,
                3.6 * s,
                3.6 * s,
                1.8 * s,
                dot_col,
            );
        }
        // Icône 34 x 34
        render::blit_scaled(
            canvas,
            row.icon,
            APP_ROW_ICON_X * s,
            (ry + 8.0) * s,
            34.0 * s,
            34.0 * s,
            1.0,
            7.0 * s,
        );
        let text_x = APP_ROW_TEXT_X;
        let avail = (RIGHT - 74.0 - 12.0 - text_x) * s;
        let name = fit_text(r, true, 16.0 * s, &row.name, avail);
        text(canvas, r, s, true, 16.0, TXT, text_x, ry + 22.0, Align::Left, &name, 0.96);
        let detail = fit_text(r, false, 12.5 * s, &row.detail, avail);
        text(canvas, r, s, false, 12.5, FAINT, text_x, ry + 40.0, Align::Left, &detail, 0.95);
        // Engrenage : modifier les propriétés de l'application (pas pour séparateur / horloge / Démarrer).
        if row.editable {
            draw_row_action(canvas, s, gear_rect, hot_edit, false);
        }
        // Croix : retirer l'élément du dock (confirmation).
        draw_row_action(canvas, s, cross_rect, hot_remove, true);
    }

    // Infobulle de la poignée de réordonnancement (au-dessus des lignes).
    if let Hit::AppDrag(idx) = hover {
        if idx >= scroll && idx < scroll + visible {
            let local = idx - scroll;
            let ry = list_y + local as f32 * APP_ROW_H;
            let tip = pick(lang, "Glisser pour réordonner", "Drag to reorder");
            let tw = r.text_width(true, 13.0 * s, tip) + 22.0 * s;
            let tx = M + 4.0;
            let ty = ry + 31.0;
            render::fill_round_rect(
                canvas,
                tx * s,
                ty * s,
                tw,
                25.0 * s,
                7.0 * s,
                &solid(render::rgba(20, 21, 26, 250)),
            );
            render::stroke_round_rect(
                canvas,
                tx * s + 0.5 * s,
                ty * s + 0.5 * s,
                tw - s,
                25.0 * s - s,
                7.0 * s,
                render::rgba(255, 255, 255, 48),
                1.0 * s,
            );
            text(
                canvas,
                r,
                s,
                true,
                13.0,
                TXT,
                tx + 11.0,
                ty + 17.0,
                Align::Left,
                tip,
                0.96,
            );
        }
    }

    // Barre de défilement (piste + pouce déplaçable) si plus de lignes visibles.
    if let Some(g) = app_list_scrollbar(independent, total, scroll) {
        let (tx, ty, tw, th) = g.track;
        render::fill_round_rect(
            canvas,
            tx * s,
            ty * s,
            tw * s,
            th * s,
            tw * 0.5 * s,
            &solid(render::rgba(255, 255, 255, 22)),
        );
        let (_, yy, _, hh) = g.thumb;
        let hot_sb = hover == Hit::AppScrollbar;
        render::fill_round_rect(
            canvas,
            tx * s,
            yy * s,
            tw * s,
            hh * s,
            tw * 0.5 * s,
            &solid(render::rgba(235, 237, 241, if hot_sb { 255 } else { 200 })),
        );
    }

    // Zone d'ajout
    render::fill_round_rect(
        canvas,
        M * s,
        560.0 * s,
        (RIGHT - M) * s,
        1.0 * s,
        0.5 * s,
        &solid(render::rgba(255, 255, 255, 18)),
    );
    draw_section(
        canvas,
        r,
        s,
        pick(lang, "AJOUTER UN ÉLÉMENT", "ADD AN ITEM"),
        580.0,
    );
    draw_ghost_button(
        canvas,
        r,
        s,
        APP_ADD_OPEN_RECT,
        pick(lang, "Ajouter une application", "Add an application"),
        14.0,
        hover == Hit::AddAppOpen,
    );
    draw_ghost_button(
        canvas,
        r,
        s,
        APP_ADD_FOLDER_RECT,
        pick(lang, "Ajouter un dossier…", "Add a folder…"),
        14.0,
        hover == Hit::AddAppFolder,
    );
    draw_ghost_button(
        canvas,
        r,
        s,
        APP_CREATE_GROUP_RECT,
        pick(lang, "Créer un groupe…", "Create a group…"),
        14.0,
        hover == Hit::AddGroup,
    );
    draw_ghost_button(
        canvas,
        r,
        s,
        APP_ADD_BROWSE_RECT,
        pick(lang, "Rechercher dans le système…", "Search the system…"),
        14.0,
        hover == Hit::AddAppBrowse,
    );
    draw_ghost_button(
        canvas,
        r,
        s,
        APP_ADD_START_RECT,
        pick(lang, "Ajouter le menu Démarrer", "Add the Start menu"),
        14.0,
        hover == Hit::AddStartMenu,
    );
    draw_ghost_button(
        canvas,
        r,
        s,
        APP_ADD_CLOCK_RECT,
        pick(lang, "Ajouter une horloge", "Add a clock"),
        14.0,
        hover == Hit::AddClock,
    );
    draw_ghost_button(
        canvas,
        r,
        s,
        APP_ADD_SEPARATOR_RECT,
        pick(lang, "Ajouter un séparateur", "Add a separator"),
        14.0,
        hover == Hit::AddSeparator,
    );
    draw_note(
        canvas,
        r,
        s,
        pick(
            lang,
            "Un groupe est une icône de dossier qui ouvre un menu avec ses applications (Writer, Calc, Impress…).",
            "A group is a folder icon that opens a menu of its applications (Writer, Calc, Impress…).",
        ),
        726.0,
    );
}
/// Petits boutons d'action d'une ligne d'application : engrenage (modifier) ou croix (retirer).
fn draw_row_action(
    canvas: &mut Pixmap,
    s: f32,
    rect: (f32, f32, f32, f32),
    hot: bool,
    cross: bool,
) {
    let (x, y, w, h) = rect;
    if hot {
        render::fill_round_rect(
            canvas,
            x * s,
            y * s,
            w * s,
            h * s,
            8.0 * s,
            &solid(render::rgba(255, 255, 255, 22)),
        );
    }
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let col = if cross {
        if hot {
            render::rgba(255, 176, 176, 255)
        } else {
            render::rgba(190, 194, 202, 235)
        }
    } else if hot {
        render::with_alpha(ACCENT, 1.0)
    } else {
        render::rgba(190, 194, 202, 235)
    };
    if cross {
        let mut pb = PathBuilder::new();
        let r = 5.5;
        pb.move_to((cx - r) * s, (cy - r) * s);
        pb.line_to((cx + r) * s, (cy + r) * s);
        pb.move_to((cx + r) * s, (cy - r) * s);
        pb.line_to((cx - r) * s, (cy + r) * s);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(col);
            let stroke = Stroke {
                width: 2.0 * s,
                line_cap: tiny_skia::LineCap::Round,
                ..Default::default()
            };
            canvas.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    } else {
        // Engrenage : anneau + 8 dents + moyeu.
        render::stroke_round_rect(
            canvas,
            (cx - 5.2) * s,
            (cy - 5.2) * s,
            10.4 * s,
            10.4 * s,
            5.2 * s,
            col,
            2.1 * s,
        );
        for k in 0..8 {
            let ang = k as f32 * std::f32::consts::PI / 4.0;
            let dx = ang.cos() * 8.2;
            let dy = ang.sin() * 8.2;
            render::fill_round_rect_color(
                canvas,
                (cx + dx - 1.4) * s,
                (cy + dy - 1.4) * s,
                2.8 * s,
                2.8 * s,
                1.4 * s,
                col,
            );
        }
        render::fill_round_rect_color(
            canvas,
            (cx - 1.5) * s,
            (cy - 1.5) * s,
            3.0 * s,
            3.0 * s,
            1.5 * s,
            col,
        );
    }
}

/// Tronque le début d'un texte pour garder la fin visible (chemins, champs en cours
/// d'édition) avec une ellipsis.
fn tail_fit(r: &Renderer, bold: bool, size_px: f32, txt: &str, max_w: f32) -> String {
    if r.text_width(bold, size_px, txt) <= max_w {
        return txt.to_string();
    }
    let chars: Vec<char> = txt.chars().collect();
    let mut start = 0usize;
    while start < chars.len() {
        let tail: String = chars[start..].iter().collect();
        let cand = format!("…{tail}");
        if r.text_width(bold, size_px, &cand) <= max_w {
            return cand;
        }
        start += 1;
    }
    "…".to_string()
}

/// Boîte « Modifier l'application / le groupe » : champs texte éditables, sélecteur
/// d'icône, applications d'un groupe.
fn draw_edit_modal(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    modal: &EditAppModal,
    hover: Hit,
) {
    render::fill_round_rect(
        canvas,
        0.0,
        0.0,
        WIN_W * s,
        WIN_H * s,
        0.0,
        &solid(render::rgba(0, 0, 0, 178)),
    );
    let l = edit_modal_layout(modal);
    let (x, y, w, h) = l.card;
    render::soft_shadow(canvas, x * s, y * s, w * s, h * s, 16.0 * s, 0.55, 6, 3.0 * s);
    render::fill_round_rect(
        canvas,
        x * s,
        y * s,
        w * s,
        h * s,
        16.0 * s,
        &solid(render::rgba(26, 27, 30, 255)),
    );
    render::stroke_round_rect(
        canvas,
        x * s + 0.6 * s,
        y * s + 0.6 * s,
        w * s - 1.2 * s,
        h * s - 1.2 * s,
        15.5 * s,
        render::rgba(255, 255, 255, 38),
        1.1 * s,
    );
    let (title, subtitle) = match modal.kind {
        EditKind::App => (
            pick(lang, "Modifier l'application", "Edit application"),
            pick(
                lang,
                "Nom affiché, chemin cible et icône personnalisée.",
                "Display name, target path and custom icon.",
            ),
        ),
        EditKind::GroupNew => (
            pick(lang, "Nouveau groupe", "New group"),
            pick(
                lang,
                "Un dossier sur le dock qui ouvre un menu de ses applications au clic.",
                "A dock folder that opens a menu of its applications when clicked.",
            ),
        ),
        EditKind::GroupEdit => (
            pick(lang, "Modifier le groupe", "Edit group"),
            pick(
                lang,
                "Nom, icône et applications affichées dans le menu du groupe.",
                "Name, icon and applications listed in the group menu.",
            ),
        ),
    };
    text(canvas, r, s, true, 20.0, TXT, x + 26.0, y + 42.0, Align::Left, title, 1.0);
    let sub = fit_text(r, false, 13.5 * s, subtitle, (w - 52.0) * s);
    text(canvas, r, s, false, 13.5, DIM, x + 26.0, y + 66.0, Align::Left, &sub, 0.98);

    let group = modal.is_group();
    let field_defs: Vec<(
        usize,
        &str,
        (f32, f32, f32, f32),
        Option<((f32, f32, f32, f32), &str)>,
        &str,
        bool,
    )> = {
        let mut v = Vec::new();
        v.push((
            0usize,
            pick(lang, "Nom", "Name"),
            l.name,
            None,
            "",
            false,
        ));
        if !group {
            if let (Some(pf), Some(pb)) = (l.path_field, l.path_browse) {
                v.push((
                    1usize,
                    pick(lang, "Chemin", "Path"),
                    pf,
                    Some((pb, pick(lang, "Parcourir…", "Browse…"))),
                    pick(
                        lang,
                        "Chemin du fichier, dossier, raccourci ou URL",
                        "File, folder, shortcut or URL path",
                    ),
                    true,
                ));
            }
        }
        v.push((
            2usize,
            pick(lang, "Icône", "Icon"),
            l.icon_field,
            Some((l.icon_browse, pick(lang, "Choisir…", "Choose…"))),
            pick(
                lang,
                "Icône personnalisée (facultatif)",
                "Custom icon (optional)",
            ),
            false,
        ));
        v
    };
    for (field, label, rect, browse, placeholder, is_path) in field_defs {
        let (fx, fy, fw, fh) = rect;
        let focused = modal.focus == field;
        let hot_field = hover == Hit::EditField(field);
        text(canvas, r, s, true, 13.0, DIM, fx, fy - 7.0, Align::Left, label, 0.96);
        render::fill_round_rect(
            canvas,
            fx * s,
            fy * s,
            fw * s,
            fh * s,
            9.0 * s,
            &solid(render::rgba(255, 255, 255, if focused { 18 } else if hot_field { 14 } else { 9 })),
        );
        render::stroke_round_rect(
            canvas,
            fx * s + 0.5 * s,
            fy * s + 0.5 * s,
            fw * s - s,
            fh * s - s,
            9.0 * s,
            if focused {
                render::with_alpha(ACCENT, 0.92)
            } else if hot_field {
                render::rgba(255, 255, 255, 78)
            } else {
                render::rgba(255, 255, 255, 34)
            },
            if focused { 1.6 * s } else { 1.0 * s },
        );
        let value = modal.field_text(field);
        let display = if value.is_empty() { placeholder } else { value };
        let text_col = if value.is_empty() { FAINT } else { TXT };
        let shown = tail_fit(r, false, 15.0 * s, display, (fw - 24.0) * s);
        text(
            canvas,
            r,
            s,
            false,
            15.0,
            text_col,
            fx + 12.0,
            fy + fh * 0.5 + 5.2,
            Align::Left,
            &shown,
            0.97,
        );
        if focused {
            let tw = r.text_width(false, 15.0 * s, &shown) / s;
            let caret_x = (fx + 12.0 + tw + 2.0).min(fx + fw - 8.0);
            render::fill_round_rect(
                canvas,
                caret_x * s,
                (fy + 9.0) * s,
                1.7 * s,
                (fh - 18.0) * s,
                0.8 * s,
                &solid(render::with_alpha(ACCENT, 1.0)),
            );
        }
        if let Some((browse_rect, browse_label)) = browse {
            let _ = is_path;
            let hot_b = if field == 1 {
                hover == Hit::EditBrowsePath
            } else {
                hover == Hit::EditBrowseIcon
            };
            draw_ghost_button(canvas, r, s, browse_rect, browse_label, 14.5, hot_b);
        }
    }

    if group {
        if let Some((lx, ly, _lw, _lh)) = l.child_list {
            let total = modal.children.len();
            let base = format!(
                "{} ({})",
                pick(lang, "APPLICATIONS DU GROUPE", "GROUP APPLICATIONS"),
                total
            );
            let title = if total > 0 {
                format!(
                    "{} · {}",
                    base,
                    pick(
                        lang,
                        "cliquez sur une icône pour l'utiliser comme icône du groupe",
                        "click an icon to use it as the group icon",
                    )
                )
            } else {
                base
            };
            let title = fit_text(r, true, 13.0 * s, &title, (RIGHT - M) * s);
            text(canvas, r, s, true, 13.0, DIM, lx, ly - 8.0, Align::Left, &title, 0.96);
            if total == 0 {
                text(
                    canvas,
                    r,
                    s,
                    false,
                    14.5,
                    FAINT,
                    lx,
                    ly + 22.0,
                    Align::Left,
                    pick(
                        lang,
                        "Aucune application — ajoutez-en avec les boutons ci-dessous.",
                        "No application yet — add some with the buttons below.",
                    ),
                    0.95,
                );
            }
            for (gi, rect) in &l.child_rows {
                let (rx, ry, rw, rh) = *rect;
                let Some(child) = modal.children.get(*gi) else { continue };
                render::fill_round_rect(
                    canvas,
                    rx * s,
                    ry * s,
                    rw * s,
                    rh * s,
                    8.0 * s,
                    &solid(render::rgba(255, 255, 255, 9)),
                );
                if hover == Hit::EditChildIcon(*gi) {
                    render::fill_round_rect(
                        canvas,
                        (rx + 3.0) * s,
                        (ry + 3.0) * s,
                        36.0 * s,
                        36.0 * s,
                        9.0 * s,
                        &solid(render::rgba(255, 255, 255, 22)),
                    );
                    render::stroke_round_rect(
                        canvas,
                        (rx + 3.5) * s,
                        (ry + 3.5) * s,
                        35.0 * s,
                        35.0 * s,
                        9.0 * s,
                        render::with_alpha(ACCENT, 0.85),
                        1.4 * s,
                    );
                }
                if let Some(icon) = modal.child_icons.get(*gi) {
                    render::blit_scaled(
                        canvas,
                        icon,
                        (rx + 6.0) * s,
                        (ry + 6.0) * s,
                        28.0 * s,
                        28.0 * s,
                        1.0,
                        6.0 * s,
                    );
                } else {
                    render::fill_round_rect(
                        canvas,
                        (rx + 8.0) * s,
                        (ry + 8.0) * s,
                        24.0 * s,
                        24.0 * s,
                        6.0 * s,
                        &solid(render::rgba(255, 255, 255, 26)),
                    );
                }
                let max_w = (rw - 44.0 - 44.0) * s;
                let nm = fit_text(r, true, 14.5 * s, &child.display_name(), max_w);
                text(canvas, r, s, true, 14.5, TXT, rx + 42.0, ry + 19.0, Align::Left, &nm, 0.96);
                let dt = fit_text(r, false, 11.5 * s, &child.path, max_w);
                text(canvas, r, s, false, 11.5, FAINT, rx + 42.0, ry + 35.0, Align::Left, &dt, 0.95);
            }
            for (gi, rect) in &l.child_remove {
                draw_row_action(canvas, s, *rect, hover == Hit::EditChildRemove(*gi), true);
            }
            if total > EDIT_MODAL_VISIBLE_CHILDREN {
                let (rx, ry, rw, _) = *l.child_list.as_ref().unwrap();
                let track_x = rx + rw + 2.0;
                let track_h = EDIT_MODAL_VISIBLE_CHILDREN as f32 * EDIT_CHILD_H - 4.0;
                render::fill_round_rect(
                    canvas,
                    track_x * s,
                    ry * s,
                    3.0 * s,
                    track_h * s,
                    1.5 * s,
                    &solid(render::rgba(255, 255, 255, 22)),
                );
                let scroll = modal
                    .child_scroll
                    .min(total.saturating_sub(EDIT_MODAL_VISIBLE_CHILDREN));
                let thumb_h = (track_h * EDIT_MODAL_VISIBLE_CHILDREN as f32 / total as f32).max(12.0);
                let max_scroll = (total - EDIT_MODAL_VISIBLE_CHILDREN).max(1) as f32;
                let ty = ry + (track_h - thumb_h) * scroll as f32 / max_scroll;
                render::fill_round_rect(
                    canvas,
                    track_x * s,
                    ty * s,
                    3.0 * s,
                    thumb_h * s,
                    1.5 * s,
                    &solid(render::rgba(235, 237, 241, 200)),
                );
            }
            if let Some(rect) = l.add_child {
                draw_ghost_button(
                    canvas,
                    r,
                    s,
                    rect,
                    pick(lang, "Ajouter une application…", "Add an application…"),
                    14.0,
                    hover == Hit::EditAddChild,
                );
            }
            if let Some(rect) = l.browse_child {
                draw_ghost_button(
                    canvas,
                    r,
                    s,
                    rect,
                    pick(lang, "Rechercher dans le système…", "Search the system…"),
                    14.0,
                    hover == Hit::EditBrowseChild,
                );
            }
        }
    }

    // Pied : Enregistrer / Annuler.
    let (sx, sy, sw, sh) = l.save;
    let hot_save = hover == Hit::EditSave;
    let gp = render::lgradient(
        sx * s,
        sy * s,
        (sx + sw) * s,
        sy * s,
        render::with_alpha(ACCENT, if hot_save { 1.0 } else { 0.92 }),
        render::with_alpha(ACCENT2, if hot_save { 0.95 } else { 0.80 }),
    );
    render::fill_round_rect(canvas, sx * s, sy * s, sw * s, sh * s, 10.0 * s, &gp);
    text(
        canvas,
        r,
        s,
        true,
        15.5,
        [22u8, 23, 26, 255],
        sx + sw * 0.5,
        sy + sh * 0.5 + 5.5,
        Align::Center,
        pick(lang, EDIT_SAVE_LABEL_FR, EDIT_SAVE_LABEL_EN),
        0.98,
    );
    let (cx, cy, cw, ch) = l.cancel;
    draw_ghost_button(
        canvas,
        r,
        s,
        (cx, cy, cw, ch),
        pick(lang, "Annuler", "Cancel"),
        15.5,
        hover == Hit::EditCancel,
    );
}

/// Rangée de chips « Écran 1 / Écran 2 / … » pour choisir l'écran en cours de réglage.
fn draw_screen_chips(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    screens: &ScreenChoices,
    selected: usize,
    hover: Hit,
    y: f32,
) {
    for (i, row) in screens.rows.iter().enumerate().take(5) {
        let (x, cy, w, h) = screen_chip_rect_at(i, y);
        let selected = i == selected;
        let hot = hover == Hit::ScreenPick(i);
        let (rx, ry, rw, rh) = (x * s, cy * s, w * s, h * s);
        if selected {
            let gp = render::lgradient(
                rx,
                ry,
                rx + rw,
                ry,
                render::with_alpha(ACCENT, 0.20),
                render::with_alpha(ACCENT2, 0.10),
            );
            render::fill_round_rect(canvas, rx, ry, rw, rh, 9.0 * s, &gp);
            render::stroke_round_rect(
                canvas,
                rx + s,
                ry + s,
                rw - 2.0 * s,
                rh - 2.0 * s,
                8.0 * s,
                render::with_alpha(ACCENT, 0.85),
                1.6 * s,
            );
        } else {
            render::fill_round_rect(
                canvas,
                rx,
                ry,
                rw,
                rh,
                9.0 * s,
                &solid(render::rgba(255, 255, 255, if hot { 22 } else { 10 })),
            );
            render::stroke_round_rect(
                canvas,
                rx + 0.5 * s,
                ry + 0.5 * s,
                rw - s,
                rh - s,
                9.0 * s,
                render::rgba(255, 255, 255, if hot { 52 } else { 28 }),
                1.0 * s,
            );
        }
        let name = fit_text(r, true, 14.5 * s, &row.short, (w - 16.0) * s);
        let txt_col = if selected {
            [255u8, 255, 255, 255]
        } else if row.enabled {
            [212u8, 215, 222, 240]
        } else {
            [140u8, 144, 152, 220]
        };
        text(
            canvas,
            r,
            s,
            selected,
            14.5,
            txt_col,
            x + w * 0.5,
            cy + h * 0.5 + 5.0,
            Align::Center,
            &name,
            0.97,
        );
    }
}

// ---- Onglet À propos ----

/// Bouton de l'onglet À propos : fantôme (normal), primaire (blanc, action principale)
/// ou désactivé (gris, non cliquable).
fn draw_about_button(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    rect: (f32, f32, f32, f32),
    label: &str,
    font_size: f32,
    hot: bool,
    enabled: bool,
    primary: bool,
) {
    let (rx, ry, rw, rh) = rect;
    if !enabled {
        render::fill_round_rect(
            canvas,
            rx * s,
            ry * s,
            rw * s,
            rh * s,
            10.0 * s,
            &solid(render::rgba(255, 255, 255, 8)),
        );
        render::stroke_round_rect(
            canvas,
            rx * s + 0.5 * s,
            ry * s + 0.5 * s,
            rw * s - s,
            rh * s - s,
            10.0 * s,
            render::rgba(255, 255, 255, 18),
            1.0 * s,
        );
        text(
            canvas,
            r,
            s,
            true,
            font_size,
            FAINT,
            rx + rw * 0.5,
            ry + rh * 0.5 + font_size * 0.34,
            Align::Center,
            label,
            0.96,
        );
        return;
    }
    if !primary {
        draw_ghost_button(canvas, r, s, rect, label, font_size, hot);
        return;
    }
    let top = if hot { [255, 255, 255, 255] } else { ACCENT };
    let bottom = if hot { [236, 238, 242, 255] } else { ACCENT2 };
    let gp = render::lgradient(
        rx * s,
        ry * s,
        rx * s,
        (ry + rh) * s,
        render::with_alpha(top, 1.0),
        render::with_alpha(bottom, 1.0),
    );
    render::fill_round_rect(canvas, rx * s, ry * s, rw * s, rh * s, 10.0 * s, &gp);
    text(
        canvas,
        r,
        s,
        true,
        font_size,
        [24, 25, 28, 255],
        rx + rw * 0.5,
        ry + rh * 0.5 + font_size * 0.34,
        Align::Center,
        label,
        0.98,
    );
}

/// Deux lignes de texte décrivant l'état de la mise à jour (titre + détail).
fn update_status_lines(lang: Language, update: &UpdateStatus) -> (String, String) {
    let checked = |at: &str| match lang {
        Language::Fr => format!("Dernière vérification : {at} · essai suivant dans 30 min"),
        Language::En => format!("Last checked: {at} · next try in 30 min"),
    };
    match update {
        UpdateStatus::Idle => (
            pick(
                lang,
                "Vérification automatique toutes les 30 minutes.",
                "Automatic check every 30 minutes.",
            )
            .to_string(),
            pick(
                lang,
                "Les mises à jour sont publiées sur GitHub (France-OPG/RustDock).",
                "Updates are published on GitHub (France-OPG/RustDock).",
            )
            .to_string(),
        ),
        UpdateStatus::Checking => (
            pick(
                lang,
                "Vérification des mises à jour en cours…",
                "Checking for updates…",
            )
            .to_string(),
            String::new(),
        ),
        UpdateStatus::Downloading { release } => (
            match lang {
                Language::Fr => format!("Téléchargement de la version {}…", release.version),
                Language::En => format!("Downloading version {}…", release.version),
            },
            pick(
                lang,
                "Installation automatique dès la fin du téléchargement.",
                "Installed automatically once the download completes.",
            )
            .to_string(),
        ),
        UpdateStatus::Installing { release } => (
            match lang {
                Language::Fr => format!("Installation de la version {}…", release.version),
                Language::En => format!("Installing version {}…", release.version),
            },
            pick(
                lang,
                "RustDock va redémarrer automatiquement.",
                "RustDock will restart automatically.",
            )
            .to_string(),
        ),
        UpdateStatus::UpToDate {
            version,
            checked_at,
        } => (
            match lang {
                Language::Fr => format!("Vous utilisez la dernière version ({version})."),
                Language::En => format!("You are using the latest version ({version})."),
            },
            match lang {
                Language::Fr => format!("Dernière vérification : {checked_at}"),
                Language::En => format!("Last checked: {checked_at}"),
            },
        ),
        UpdateStatus::Available {
            release,
            checked_at,
        } => {
            let first = match lang {
                Language::Fr => format!(
                    "Mise à jour {} disponible — version installée : {}.",
                    release.version, CURRENT_VERSION
                ),
                Language::En => format!(
                    "Update {} available — installed version: {}.",
                    release.version, CURRENT_VERSION
                ),
            };
            let second = if release.asset_url.is_some() {
                pick(
                    lang,
                    "Téléchargement et installation automatiques depuis GitHub.",
                    "Automatic download and installation from GitHub.",
                )
            } else {
                pick(
                    lang,
                    "Aucun exécutable joint : la page GitHub de la release s'ouvrira.",
                    "No executable attached: the GitHub release page will open.",
                )
            };
            let second = match lang {
                Language::Fr => format!("{second} (vérifié à {checked_at})"),
                Language::En => format!("{second} (checked at {checked_at})"),
            };
            (first, second)
        }
        UpdateStatus::NoRelease { checked_at } => (
            pick(
                lang,
                "Aucune release n'est publiée sur GitHub pour l'instant.",
                "No release has been published on GitHub yet.",
            )
            .to_string(),
            checked(checked_at),
        ),
        UpdateStatus::Failed { error, checked_at } => (error.message(lang), checked(checked_at)),
    }
}

fn draw_about(
    canvas: &mut Pixmap,
    r: &Renderer,
    s: f32,
    lang: Language,
    hover: Hit,
    icon: Option<&Pixmap>,
    data_dir: &str,
    update: &UpdateStatus,
) {
    if let Some(icon) = icon {
        render::soft_shadow(canvas, M * s, 84.0 * s, 80.0 * s, 80.0 * s, 18.0 * s, 0.4, 4, 1.8 * s);
        render::blit_scaled(canvas, icon, M * s, 82.0 * s, 80.0 * s, 80.0 * s, 1.0, 18.0 * s);
    }
    let tx = M + 80.0 + 20.0;
    text(canvas, r, s, true, 32.0, TXT, tx, 118.0, Align::Left, "RustDock", 1.0);
    text(
        canvas,
        r,
        s,
        false,
        16.0,
        DIM,
        tx,
        144.0,
        Align::Left,
        &format!("Version {}", CURRENT_VERSION),
        1.0,
    );
    text(
        canvas,
        r,
        s,
        false,
        15.5,
        DIM,
        tx,
        168.0,
        Align::Left,
        pick(
            lang,
            "Un projet France-OPG — fopg.fr · rustdock.fopg.fr",
            "A France-OPG project — fopg.fr · rustdock.fopg.fr",
        ),
        1.0,
    );
    text(
        canvas,
        r,
        s,
        false,
        14.5,
        FAINT,
        tx,
        190.0,
        Align::Left,
        pick(
            lang,
            "Dock Windows natif en Rust — licence MIT",
            "Native Windows dock written in Rust — MIT licence",
        ),
        1.0,
    );

    // ---- Mises à jour (GitHub) ----
    draw_separator(canvas, s, 212.0);
    draw_section(canvas, r, s, pick(lang, "MISES À JOUR", "UPDATES"), 238.0);
    let (line1, line2) = update_status_lines(lang, update);
    let full_w = (RIGHT - M) * s;
    let has_update = update.available().is_some();
    let l1 = fit_text(r, true, 15.5 * s, &line1, full_w);
    text(
        canvas,
        r,
        s,
        true,
        15.5,
        if has_update { TXT } else { DIM },
        M,
        262.0,
        Align::Left,
        &l1,
        1.0,
    );
    if !line2.is_empty() {
        let l2 = fit_text(r, false, 14.0 * s, &line2, full_w);
        text(canvas, r, s, false, 14.0, FAINT, M, 283.0, Align::Left, &l2, 1.0);
    }
    let busy = update.is_busy();
    let checking = matches!(update, UpdateStatus::Checking);
    let downloading = matches!(update, UpdateStatus::Downloading { .. });
    let installing = matches!(update, UpdateStatus::Installing { .. });
    let check_label = if checking {
        pick(lang, "Vérification…", "Checking…")
    } else {
        pick(lang, "Vérifier les mises à jour", "Check for updates")
    };
    draw_about_button(
        canvas,
        r,
        s,
        ABOUT_CHECK_RECT,
        check_label,
        15.5,
        hover == Hit::CheckUpdate,
        !busy,
        false,
    );
    let install_label = if downloading {
        pick(lang, "Téléchargement…", "Downloading…")
    } else if installing {
        pick(lang, "Installation…", "Installing…")
    } else {
        pick(lang, "Installer la mise à jour", "Install update")
    };
    let install_enabled = has_update && !busy;
    draw_about_button(
        canvas,
        r,
        s,
        ABOUT_INSTALL_RECT,
        install_label,
        15.5,
        hover == Hit::InstallUpdate,
        install_enabled,
        install_enabled,
    );
    draw_about_button(
        canvas,
        r,
        s,
        ABOUT_GITHUB_RECT,
        pick(lang, "Voir sur GitHub", "View on GitHub"),
        14.5,
        hover == Hit::OpenGitHub,
        true,
        false,
    );
    draw_note(
        canvas,
        r,
        s,
        pick(
            lang,
            "Les mises à jour sont téléchargées depuis GitHub puis RustDock redémarre automatiquement.",
            "Updates are downloaded from GitHub, then RustDock restarts automatically.",
        ),
        358.0,
    );

    // ---- Informations ----
    draw_separator(canvas, s, 378.0);
    draw_section(canvas, r, s, pick(lang, "INFORMATIONS", "INFORMATION"), 402.0);
    let rows: [(&str, String); 5] = [
        (
            pick(lang, "Rendu", "Rendering"),
            pick(
                lang,
                "tiny-skia (anti-aliasé) + Win32 natif — sans WebView",
                "tiny-skia (anti-aliased) + native Win32 — no WebView",
            )
            .to_string(),
        ),
        (
            pick(lang, "Mémoire", "Memory"),
            pick(
                lang,
                "~25–35 Mo de travail, ~0 % de CPU au repos",
                "~25–35 MB working set, ~0% CPU at rest",
            )
            .to_string(),
        ),
        (
            pick(lang, "Auteur", "Author"),
            "France-OPG — fopg.fr · rustdock.fopg.fr".to_string(),
        ),
        (
            "GitHub",
            pick(
                lang,
                "github.com/France-OPG/RustDock — mises à jour publiées ici",
                "github.com/France-OPG/RustDock — updates published here",
            )
            .to_string(),
        ),
        (pick(lang, "Configuration", "Configuration"), data_dir.to_string()),
    ];
    let value_x = 158.0;
    let max_w = (RIGHT - value_x) * s;
    for (i, (label, value)) in rows.iter().enumerate() {
        let baseline = 428.0 + i as f32 * 28.0;
        text(canvas, r, s, true, 13.5, FAINT, M, baseline, Align::Left, label, 1.0);
        let shown = fit_text(r, false, 15.0 * s, value, max_w);
        text(canvas, r, s, false, 15.0, TXT, value_x, baseline, Align::Left, &shown, 0.92);
    }

    // ---- Configuration : dossier + réinitialiser ----
    draw_ghost_button(
        canvas,
        r,
        s,
        OPEN_CFG_RECT,
        pick(lang, "Ouvrir le dossier de configuration", "Open the configuration folder"),
        15.5,
        hover == Hit::OpenConfigDir,
    );
    draw_ghost_button(
        canvas,
        r,
        s,
        RESET_RECT,
        pick(lang, "Réinitialiser", "Reset"),
        15.5,
        hover == Hit::Reset,
    );
    let hint = pick(
        lang,
        "Réinitialiser remet la configuration par défaut (réglages et applications).",
        "Reset restores the default configuration (settings and applications).",
    );
    draw_note(canvas, r, s, hint, 624.0);

    text(
        canvas,
        r,
        s,
        false,
        14.0,
        FAINT,
        M,
        660.0,
        Align::Left,
        pick(
            lang,
            "© 2026 France-OPG — RustDock, logiciel libre sous licence MIT",
            "© 2026 France-OPG — RustDock, free software under the MIT licence",
        ),
        0.95,
    );
    text(
        canvas,
        r,
        s,
        false,
        14.0,
        FAINT,
        M,
        684.0,
        Align::Left,
        pick(
            lang,
            "Merci d'avoir choisi un dock natif plutôt qu'un navigateur déguisé en bureau.",
            "Thanks for choosing a native dock instead of a browser in disguise.",
        ),
        0.95,
    );
}

fn draw_check(canvas: &mut Pixmap, cx: f32, cy: f32, r: f32, color: tiny_skia::Color, width: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - r, cy + r * 0.05);
    pb.line_to(cx - r * 0.25, cy + r * 0.7);
    pb.line_to(cx + r, cy - r * 0.6);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_join: tiny_skia::LineJoin::Round,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        canvas.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn center(r: (f32, f32, f32, f32)) -> (f32, f32) {
        (r.0 + r.2 * 0.5, r.1 + r.3 * 0.5)
    }

    #[test]
    fn tabs_are_aligned_and_cover_the_strip() {
        assert_eq!(Tab::ALL.len(), 6);
        let first = tab_rect(0);
        let last = tab_rect(5);
        assert!((first.0 - TAB_X0).abs() < 0.01);
        assert!((last.0 + last.2 - RIGHT).abs() < 0.01);
        for i in 0..5 {
            let a = tab_rect(i);
            let b = tab_rect(i + 1);
            assert!(a.0 + a.2 < b.0, "onglets {i} et {} se chevauchent", i + 1);
        }
        // L'onglet Applications est bien entre Style et À propos
        assert_eq!(Tab::ALL[3], Tab::Style);
        assert_eq!(Tab::ALL[4], Tab::Applications);
        assert_eq!(Tab::ALL[5], Tab::About);
    }

    #[test]
    fn tab_labels_are_translated() {
        assert_eq!(Tab::General.label(Language::Fr), "Général");
        assert_eq!(Tab::General.label(Language::En), "General");
        assert_eq!(Tab::Icon.label(Language::En), "Icons");
        assert_eq!(Tab::Applications.label(Language::Fr), "Applications");
        assert_eq!(Tab::Applications.label(Language::En), "Applications");
        assert_eq!(Tab::About.label(Language::En), "About");
        assert_eq!(Theme::Dark.label_lang(Language::En), "Dark");
        assert_eq!(Theme::Dark.label_lang(Language::Fr), "Sombre");
    }

    #[test]
    fn hit_test_is_scoped_to_active_tab() {
        let (x, y) = center(theme_rect(1));
        assert_eq!(hit_test(Tab::Style, 0, x, y), Hit::Theme(1));
        assert_ne!(hit_test(Tab::General, 0, x, y), Hit::Theme(1));
        let (x, y) = center(toggle_rect(2));
        assert_eq!(hit_test(Tab::General, 0, x, y), Hit::Toggle(2));
        assert_ne!(hit_test(Tab::Icon, 0, x, y), Hit::Toggle(2));
        let rects = pos_button_rects();
        let expected = [Hit::PosBottom, Hit::PosTop, Hit::PosLeft, Hit::PosRight];
        for (rect, hit) in rects.iter().zip(expected.iter()) {
            let (x, y) = center(*rect);
            assert_eq!(hit_test(Tab::Position, 0, x, y), *hit);
            assert_ne!(hit_test(Tab::Style, 0, x, y), *hit);
        }
    }

    #[test]
    fn position_tab_has_four_edges_and_screen_checkboxes() {
        // Chaque écran détecté (jusqu'à 5 ici) a sa ligne : case à cocher à gauche,
        // reste de la ligne = sélection pour le réglage.
        let n_screens = 5;
        for i in 0..n_screens {
            let (rx, ry, rw, rh) = screen_row_rect(i);
            assert_eq!(hit_test_screens(Tab::Position, &Config::default(), 0, n_screens, false, M + 15.0, ry + rh * 0.5), Hit::ScreenCheck(i));
            assert_eq!(hit_test_screens(Tab::Position, &Config::default(), 0, n_screens, false, M + 80.0, ry + rh * 0.5), Hit::ScreenPick(i));
            assert_eq!(hit_test_screens(Tab::Position, &Config::default(), 0, n_screens, false, rx + rw - 10.0, ry + rh * 0.5), Hit::ScreenPick(i));
            // pas de case à cocher hors de l'onglet Position
            assert_ne!(hit_test_screens(Tab::General, &Config::default(), 0, n_screens, false, M + 15.0, ry + rh * 0.5), Hit::ScreenCheck(i));
        }
        // Les lignes ne se chevauchent pas
        for i in 0..n_screens - 1 {
            let a = screen_row_rect(i);
            let b = screen_row_rect(i + 1);
            assert!(a.1 + a.3 <= b.1);
        }
        // 4 boutons de position adaptés au nombre d'écrans, sans chevauchement
        for n in [1usize, 2, 3, 5, 7] {
            let rects = pos_button_rects_for(n);
            assert!((rects[0].0 - M).abs() < 0.01);
            assert!((rects[3].0 + rects[3].2 - RIGHT).abs() < 0.01);
            for i in 0..3 {
                assert!(rects[i].0 + rects[i].2 < rects[i + 1].0);
            }
            assert!(screen_list_end(n) + 24.0 < pos_section_y(n));
            assert!(pos_section_y(n) < rects[0].1);
            // la marge reste sous les boutons et dans la fenêtre
            let ry = margin_row_y(n);
            assert!(rects[0].1 + rects[0].3 < ry);
            assert!(ry + 98.0 + 10.0 < WIN_H, "n={n} déborde");
            let expected = [Hit::PosBottom, Hit::PosTop, Hit::PosLeft, Hit::PosRight];
            for (rect, hit) in rects.iter().zip(expected.iter()) {
                let (x, y) = center(*rect);
                assert_eq!(hit_test_screens(Tab::Position, &Config::default(), 0, n, false, x, y), *hit);
            }
            assert_eq!(hit_test_screens(Tab::Position, &Config::default(), 0, n, false, SLIDER_X0 + 5.0, ry + 40.0), Hit::Slider(SL_MARGIN));
        }
        let ry = slider_row_y(Tab::Position, 0);
        assert_eq!(hit_test(Tab::Position, 0, SLIDER_X0 + 5.0, ry + 40.0), Hit::Slider(SL_MARGIN));
    }

    #[test]
    fn style_tab_has_custom_theme_color_and_per_screen_corners() {
        // 3 cartes de thème : Sombre en premier (défaut), Clair, Personnalisé.
        assert_eq!(Theme::ALL.len(), THEME_COUNT);
        assert_eq!(Theme::ALL[0], Theme::Dark);
        assert_eq!(Theme::ALL[1], Theme::Light);
        assert_eq!(Theme::ALL[2], Theme::Custom);
        for i in 0..THEME_COUNT {
            let (x, y) = center(theme_rect(i));
            assert_eq!(hit_test(Tab::Style, 0, x, y), Hit::Theme(i));
            let (tx, _ty, tw, _th) = theme_rect(i);
            if i + 1 < THEME_COUNT {
                assert!(tx + tw < theme_rect(i + 1).0 + 0.01);
            }
        }
        // Thème non personnalisé : aucun contrôle de couleur personnalisée.
        let dark = Config::default();
        let sl_dark = style_layout(&dark);
        assert!(sl_dark.custom_colors.is_empty());
        assert!(sl_dark.plate_color.is_none());
        // Thème Personnalisé : mode une couleur / dégradé + ligne(s) de couleur.
        let mut custom = Config::default();
        custom.theme = Theme::Custom;
        let sl_custom = style_layout(&custom);
        assert_eq!(sl_custom.custom_colors.len(), 1);
        let (x, y) = center(sl_custom.custom_mode[0]);
        assert_eq!(hit_test_screens(Tab::Style, &custom, 0, 3, false, x, y), Hit::CustomMode(0));
        let (x, y) = center(sl_custom.custom_mode[1]);
        assert_eq!(hit_test_screens(Tab::Style, &custom, 0, 3, false, x, y), Hit::CustomMode(1));
        let (x, y) = center(sl_custom.custom_colors[0]);
        assert_eq!(hit_test_screens(Tab::Style, &custom, 0, 3, false, x, y), Hit::CustomColor);
        // Mode dégradé : deux couleurs.
        custom.custom_gradient = true;
        let sl_grad = style_layout(&custom);
        assert_eq!(sl_grad.custom_colors.len(), 2);
        let (x, y) = center(sl_grad.custom_colors[1]);
        assert_eq!(hit_test_screens(Tab::Style, &custom, 0, 3, false, x, y), Hit::CustomColor2);
        // Chips de sélection de l'écran à régler (jusqu'à 5 écrans)
        for i in 0..5 {
            let (x, y) = center(screen_chip_rect(i));
            assert_eq!(hit_test(Tab::Style, 0, x, y), Hit::ScreenPick(i));
            let (x, y) = center(screen_chip_rect_at(i, sl_custom.chips_y));
            assert_eq!(hit_test_screens(Tab::Style, &custom, 0, 3, false, x, y), Hit::ScreenPick(i));
        }
        // 4 sliders de coins + opacité, tous atteignables et dans la fenêtre
        for (local, &id) in tab_sliders(Tab::Style).iter().enumerate() {
            let ry = slider_row_y(Tab::Style, local);
            assert_eq!(hit_test(Tab::Style, 0, SLIDER_X0 + 5.0, ry + 40.0), Hit::Slider(id));
            assert!(ry + 60.0 < WIN_H);
            let ry_c = if local < 4 {
                sl_grad.corner_y0 + local as f32 * sl_grad.corner_step
            } else {
                sl_grad.opacity_y
            };
            assert_eq!(
                hit_test_screens(Tab::Style, &custom, 0, 3, false, SLIDER_X0 + 5.0, ry_c + 40.0),
                Hit::Slider(id)
            );
        }
        // Couleur de la plaque : visible et cliquable seulement si « Fond derrière les icônes ».
        let mut plates = custom.clone();
        plates.icon_plates = true;
        let sl_plates = style_layout(&plates);
        let pr = sl_plates.plate_color.expect("plage attendue");
        assert!(pr.1 + pr.3 < WIN_H, "plaque hors fenêtre");
        let (x, y) = center(pr);
        assert_eq!(hit_test_screens(Tab::Style, &plates, 0, 3, false, x, y), Hit::PlateColor);
        assert_ne!(hit_test_screens(Tab::Style, &custom, 0, 3, false, x, y), Hit::PlateColor);
        // Chaque coin est un slider distinct
        let ids: Vec<usize> = tab_sliders(Tab::Style).to_vec();
        assert_eq!(
            ids,
            vec![SL_RADIUS_TL, SL_RADIUS_TR, SL_RADIUS_BR, SL_RADIUS_BL, SL_OPACITY]
        );
    }
    #[test]
    fn icon_tab_has_background_and_expand_options() {
        for i in 0..ICON_OPT_COUNT {
            let ry = icon_opt_row_y(i);
            assert_eq!(hit_test(Tab::Icon, 0, M + 40.0, ry + 20.0), Hit::IconOpt(i));
            // tout le début de ligne est cliquable, jusqu'à l'interrupteur
            assert_eq!(hit_test(Tab::Icon, 0, RIGHT - 20.0, ry + 20.0), Hit::IconOpt(i));
        }
        // pas d'options d'icône dans General
        let ry = icon_opt_row_y(0);
        assert_ne!(hit_test(Tab::General, 0, M + 40.0, ry + 20.0), Hit::IconOpt(0));
        // les options ne recouvrent pas les sliders de l'onglet Icône
        let last_slider = slider_row_y(Tab::Icon, 3);
        assert!(last_slider + 60.0 < icon_opt_row_y(0));
        let last_opt = icon_opt_row_y(ICON_OPT_COUNT - 1) + TOGGLE_ROW;
        assert!(last_opt < 548.0);
    }

    #[test]
    fn icon_tab_has_running_indicator_style_and_side() {
        // 3 styles : Aucun, Rond, Barre ; 2 côtés : bord, intérieur.
        let styles = indicator_style_rects();
        for (i, rect) in styles.iter().enumerate() {
            let (x, y) = center(*rect);
            assert_eq!(hit_test(Tab::Icon, 0, x, y), Hit::IndicatorStyle(i));
            assert_ne!(hit_test(Tab::General, 0, x, y), Hit::IndicatorStyle(i));
        }
        for i in 0..2 {
            assert!(styles[i].0 + styles[i].2 < styles[i + 1].0);
        }
        let sides = indicator_side_rects();
        for (i, rect) in sides.iter().enumerate() {
            let (x, y) = center(*rect);
            assert_eq!(hit_test(Tab::Icon, 0, x, y), Hit::IndicatorSide(i));
            assert_ne!(hit_test(Tab::Style, 0, x, y), Hit::IndicatorSide(i));
        }
        assert!(sides[0].0 + sides[0].2 < sides[1].0);
        assert!((sides[1].0 + sides[1].2 - RIGHT).abs() < 0.01);
        // Sous les notes de l'onglet Icône, sans chevauchement, et dans la fenêtre
        // (modes partagé et indépendant : les chips d'écran décalent le bas de l'onglet).
        for shared in [true, false] {
            let layout = icon_layout(shared);
            let styles = indicator_style_rects_for(shared);
            let sides = indicator_side_rects_for(shared);
            assert!(layout.ind_section_y > layout.limit_y + 4.0);
            assert!(styles[0].1 > layout.ind_section_y);
            assert!(sides[0].1 > styles[0].1 + styles[0].3);
            assert!(sides[0].1 + sides[0].3 < layout.ind_note_y);
            assert!(layout.ind_note_y + 8.0 < WIN_H);
        }
    }

    #[test]
    fn hit_test_finds_tabs_sliders_and_about_buttons() {
        for (i, tab) in Tab::ALL.iter().enumerate() {
            let (x, y) = center(tab_rect(i));
            assert_eq!(hit_test(Tab::General, 0, x, y), Hit::Tab(i));
            for (local, &id) in tab_sliders(*tab).iter().enumerate() {
                let ry = slider_row_y(*tab, local);
                assert_eq!(hit_test(*tab, 0, SLIDER_X0 + 5.0, ry + 40.0), Hit::Slider(id));
            }
        }
        for (rect, expected) in [
            (ABOUT_CHECK_RECT, Hit::CheckUpdate),
            (ABOUT_INSTALL_RECT, Hit::InstallUpdate),
            (ABOUT_GITHUB_RECT, Hit::OpenGitHub),
            (OPEN_CFG_RECT, Hit::OpenConfigDir),
            (RESET_RECT, Hit::Reset),
        ] {
            let (x, y) = center(rect);
            assert_eq!(hit_test(Tab::About, 0, x, y), expected);
            assert_ne!(hit_test(Tab::General, 0, x, y), expected);
        }
        // Boutons de mise à jour sur une rangée, sans chevauchement, dans la fenêtre.
        assert!((ABOUT_CHECK_RECT.1 - ABOUT_INSTALL_RECT.1).abs() < 0.01);
        assert!((ABOUT_INSTALL_RECT.1 - ABOUT_GITHUB_RECT.1).abs() < 0.01);
        assert!(ABOUT_CHECK_RECT.0 + ABOUT_CHECK_RECT.2 < ABOUT_INSTALL_RECT.0);
        assert!(ABOUT_INSTALL_RECT.0 + ABOUT_INSTALL_RECT.2 < ABOUT_GITHUB_RECT.0);
        assert!((ABOUT_GITHUB_RECT.0 + ABOUT_GITHUB_RECT.2 - RIGHT).abs() < 0.01);
        assert!(ABOUT_UPDATE_Y + ABOUT_BTN_H < 358.0);
        assert!(OPEN_CFG_RECT.1 > 402.0 + 5.0 * 28.0);
        assert!(OPEN_CFG_RECT.0 + OPEN_CFG_RECT.2 < RESET_RECT.0);
        assert!(RESET_RECT.0 + RESET_RECT.2 <= RIGHT + 0.01);
        assert!(OPEN_CFG_RECT.1 + OPEN_CFG_RECT.3 < 624.0);
        assert!(624.0 < 660.0 && 684.0 + 12.0 < WIN_H);
        // Plus aucun bouton de pied de fenêtre : sous le raccourci, l'onglet est vide.
        // (Le helper `hit_test` active le masquage auto : la ligne « Cacher complètement »
        // est cliquable, le champ du raccourci ne l'est que si le masquage complet est coché.)
        let gl = general_layout();
        assert_eq!(
            hit_test(Tab::General, 0, 50.0, gl.full_toggle_y + 10.0),
            Hit::AutoHideFull
        );
        assert_eq!(
            hit_test(Tab::General, 0, gl.hotkey_rect.0 + 20.0, gl.hotkey_row_y + 15.0),
            Hit::None
        );
        assert_eq!(hit_test(Tab::General, 0, 50.0, 730.0), Hit::None);
    }

    #[test]
    fn about_update_status_lines_cover_every_state_in_both_languages() {
        let rel = crate::update::ReleaseInfo {
            version: "0.0.2".to_string(),
            tag: "v0.0.2".to_string(),
            title: "RustDock 0.0.2".to_string(),
            notes: "notes".to_string(),
            html_url: "https://github.com/France-OPG/RustDock/releases/tag/v0.0.2".to_string(),
            published_at: "2026-12-27T10:00:00Z".to_string(),
            asset_url: Some("https://example.test/RustDock.exe".to_string()),
            asset_name: Some("RustDock.exe".to_string()),
            asset_size: 100,
        };
        let no_asset = crate::update::ReleaseInfo {
            asset_url: None,
            asset_name: None,
            asset_size: 0,
            ..rel.clone()
        };
        let states = vec![
            UpdateStatus::Idle,
            UpdateStatus::Checking,
            UpdateStatus::Downloading { release: rel.clone() },
            UpdateStatus::Installing { release: rel.clone() },
            UpdateStatus::UpToDate { version: CURRENT_VERSION.to_string(), checked_at: "12:34".to_string() },
            UpdateStatus::Available { release: rel.clone(), checked_at: "12:34".to_string() },
            UpdateStatus::Available { release: no_asset, checked_at: "12:34".to_string() },
            UpdateStatus::NoRelease { checked_at: "12:34".to_string() },
            UpdateStatus::Failed { error: crate::update::CheckError::NoRelease, checked_at: "12:34".to_string() },
            UpdateStatus::Failed { error: crate::update::CheckError::Http(503), checked_at: "12:34".to_string() },
        ];
        for st in &states {
            let (fr1, fr2) = update_status_lines(Language::Fr, st);
            let (en1, en2) = update_status_lines(Language::En, st);
            assert!(!fr1.is_empty() && !en1.is_empty());
            assert_ne!(fr1, en1);
            if let UpdateStatus::Available { .. } = st {
                assert!(fr1.contains("0.0.2") && fr1.contains(CURRENT_VERSION));
                assert!(en1.contains("0.0.2") && en1.contains(CURRENT_VERSION));
                assert!(!fr2.is_empty() && !en2.is_empty());
            }
            if let UpdateStatus::UpToDate { .. } = st {
                assert!(fr1.contains(CURRENT_VERSION) && en1.contains(CURRENT_VERSION));
                assert!(fr2.contains("12:34") && en2.contains("12:34"));
            }
        }
        assert!(update_status_lines(Language::Fr, &UpdateStatus::Checking).1.is_empty());
        assert!(matches!(UpdateStatus::Available { release: rel, checked_at: String::new() }.available(), Some(_)));
        assert!(UpdateStatus::Idle.available().is_none());
    }

    #[test]
    fn hit_test_finds_language_dropdown_and_rudo_controls() {
        let (x, y) = center(LANG_COMBO_RECT);
        assert_eq!(hit_test(Tab::General, 0, x, y), Hit::LangCombo);
        let (x, y) = center(lang_item_rect(0));
        assert_eq!(hit_test_lang_dropdown(x, y), Hit::LangOption(0));
        let (x, y) = center(lang_item_rect(1));
        assert_eq!(hit_test_lang_dropdown(x, y), Hit::LangOption(1));
        assert_eq!(hit_test_lang_dropdown(LANG_COMBO_RECT.0 + 5.0, LANG_COMBO_RECT.1 + 5.0), Hit::None);
        assert_eq!(hit_test_lang_dropdown(660.0, 640.0), Hit::None);

        let (x, y) = center(SAVE_RECT);
        assert_eq!(hit_test(Tab::General, 0, x, y), Hit::SaveConf);
        let (x, y) = center(IMPORT_RECT);
        assert_eq!(hit_test(Tab::General, 0, x, y), Hit::ImportConf);
        assert_ne!(hit_test(Tab::Icon, 0, x, y), Hit::ImportConf);
    }

    #[test]
    fn applications_tab_lists_apps_with_edit_and_remove_actions() {
        // Chaque ligne a un engrenage (modifier) et une croix (retirer), plus d'interrupteur.
        let (gear, cross) = app_row_action_rects(0, APP_LIST_Y);
        let (gx, gy) = center(gear);
        let (cx, cy) = center(cross);
        assert_eq!(hit_test(Tab::Applications, 0, gx, gy), Hit::AppEdit(0));
        assert_eq!(hit_test(Tab::Applications, 0, cx, cy), Hit::AppRemove(0));
        assert!(gear.0 + gear.2 <= cross.0);
        // Le reste de la ligne n'est plus un interrupteur (pas d'action au centre).
        assert_eq!(hit_test(Tab::Applications, 0, M + 60.0, app_row_y(2) + 10.0), Hit::None);
        // Avec défilement de 3 lignes, la première ligne visible est l'index 3.
        let (gear, cross) = app_row_action_rects(0, APP_LIST_Y);
        assert_eq!(hit_test(Tab::Applications, 3, center(gear).0, center(gear).1), Hit::AppEdit(3));
        assert_eq!(hit_test(Tab::Applications, 3, center(cross).0, center(cross).1), Hit::AppRemove(3));
        // Au-delà des lignes visibles : rien.
        assert_eq!(hit_test(Tab::Applications, 0, cx, app_row_y(APP_VISIBLE) + 10.0), Hit::None);
        // Boutons d'ajout / groupe.
        let (x, y) = center(APP_ADD_OPEN_RECT);
        assert_eq!(hit_test(Tab::Applications, 0, x, y), Hit::AddAppOpen);
        let (x, y) = center(APP_ADD_BROWSE_RECT);
        assert_eq!(hit_test(Tab::Applications, 0, x, y), Hit::AddAppBrowse);
        let (x, y) = center(APP_CREATE_GROUP_RECT);
        assert_eq!(hit_test(Tab::Applications, 0, x, y), Hit::AddGroup);
        // Rien de tout ça dans les autres onglets.
        assert_ne!(hit_test(Tab::General, 0, x, y), Hit::AddGroup);
    }

    #[test]
    fn add_modal_has_search_and_usable_scrollbars() {
        let modal = AddAppsModal {
            scroll: 0,
            ..Default::default()
        };
        let (card, rows, _browse, close) = add_modal_layout(&modal, 335);
        // Barre de recherche entre le titre et la liste.
        let (sx, sy, sw, sh) = add_modal_search_rect(card);
        assert!((sx - (card.0 + 28.0)).abs() < 0.01);
        assert!(sy > card.1 && sy + sh < rows[0].1.1);
        assert!(sw > 0.0 && sh >= 34.0);
        // La carte complète (avec recherche) tient dans la fenêtre.
        assert!(card.1 > 0.0 && card.1 + card.3 < WIN_H);
        assert!(close.1 + close.3 < WIN_H);
        // Piste + pouce de la boîte Ajouter.
        let g = add_modal_scrollbar(&modal, 335).expect("barre attendue");
        let (tx, ty, tw, th) = g.track;
        let thumb_h = g.thumb.3;
        assert!(thumb_h >= 18.0 && thumb_h < th);
        assert!(hit_add_scrollbar(&modal, 335, tx + tw * 0.5, ty + 2.0));
        assert!(!hit_add_scrollbar(&modal, 5, tx + tw * 0.5, ty + 2.0));
        // Défilement par la barre : au centre, en haut, en bas.
        let mid = scroll_from_thumb_center(ty, th, thumb_h, 335, 7, ty + th * 0.5);
        assert!(mid > 100 && mid < 328, "mid={mid}");
        assert_eq!(scroll_from_thumb_center(ty, th, thumb_h, 335, 7, ty - 500.0), 0);
        assert_eq!(
            scroll_from_thumb_center(ty, th, thumb_h, 335, 7, ty + th + 500.0),
            335 - 7
        );
        // Barre de l'onglet Applications.
        let ga = app_list_scrollbar(false, 20, 0).expect("barre liste attendue");
        assert!(ga.thumb.3 >= 18.0 && ga.thumb.3 < ga.track.3);
        assert!(app_list_scrollbar(false, 5, 0).is_none());
        let ga2 = app_list_scrollbar(true, 20, 13).unwrap();
        assert!(ga2.thumb.1 > ga.thumb.1);
    }

    #[test]
    fn edit_modal_fields_groups_and_hit_testing() {
        // Application : nom, chemin (avec Parcourir), icône (avec Choisir), Enregistrer/Annuler.
        let mut em = EditAppModal {
            kind: EditKind::App,
            idx: 2,
            name: "Mon appli".into(),
            path: r"C:\Windows\notepad.exe".into(),
            icon: String::new(),
            focus: 0,
            children: Vec::new(),
            child_icons: Vec::new(),
            child_scroll: 0,
        };
        assert!(!em.is_group());
        assert_eq!(em.fields(), vec![0, 1, 2]);
        let l = edit_modal_layout(&em);
        assert!(l.path_field.is_some() && l.add_child.is_none());
        assert_eq!(hit_test_edit_modal(&em, center(l.name).0, center(l.name).1), Hit::EditField(0));
        assert_eq!(
            hit_test_edit_modal(&em, center(l.path_field.unwrap()).0, center(l.path_field.unwrap()).1),
            Hit::EditField(1)
        );
        assert_eq!(
            hit_test_edit_modal(&em, center(l.path_browse.unwrap()).0, center(l.path_browse.unwrap()).1),
            Hit::EditBrowsePath
        );
        assert_eq!(
            hit_test_edit_modal(&em, center(l.icon_field).0, center(l.icon_field).1),
            Hit::EditField(2)
        );
        assert_eq!(
            hit_test_edit_modal(&em, center(l.icon_browse).0, center(l.icon_browse).1),
            Hit::EditBrowseIcon
        );
        assert_eq!(hit_test_edit_modal(&em, center(l.save).0, center(l.save).1), Hit::EditSave);
        assert_eq!(hit_test_edit_modal(&em, center(l.cancel).0, center(l.cancel).1), Hit::EditCancel);
        // La carte tient dans la fenêtre.
        assert!(l.card.1 > 0.0 && l.card.1 + l.card.3 < WIN_H);

        // Groupe : pas de champ chemin ; liste d'applications + boutons d'ajout + croix.
        em.kind = EditKind::GroupEdit;
        em.children = (0..6)
            .map(|i| DockItem::new(format!("C:\\app{i}.exe"), Some(format!("App {i}"))))
            .collect();
        assert!(em.is_group());
        assert_eq!(em.fields(), vec![0, 2]);
        let l = edit_modal_layout(&em);
        assert!(l.path_field.is_none());
        assert_eq!(l.child_rows.len(), EDIT_MODAL_VISIBLE_CHILDREN);
        assert_eq!(l.child_rows[0].0, 0);
        assert_eq!(l.child_rows[3].0, 3);
        assert_eq!(
            hit_test_edit_modal(&em, center(l.child_remove[1].1).0, center(l.child_remove[1].1).1),
            Hit::EditChildRemove(1)
        );
        assert_eq!(
            hit_test_edit_modal(&em, center(l.add_child.unwrap()).0, center(l.add_child.unwrap()).1),
            Hit::EditAddChild
        );
        assert_eq!(
            hit_test_edit_modal(&em, center(l.browse_child.unwrap()).0, center(l.browse_child.unwrap()).1),
            Hit::EditBrowseChild
        );
        // Défilement : on affiche les enfants 2..5.
        em.child_scroll = 2;
        let l2 = edit_modal_layout(&em);
        assert_eq!(l2.child_rows[0].0, 2);
        assert_eq!(l2.child_rows[3].0, 5);
        assert_eq!(
            hit_test_edit_modal(&em, center(l2.child_remove[0].1).0, center(l2.child_remove[0].1).1),
            Hit::EditChildRemove(2)
        );
        assert!(l2.card.1 > 0.0 && l2.card.1 + l2.card.3 < WIN_H);
        // Groupe vide : carte plus courte, toujours dans la fenêtre.
        em.children.clear();
        em.child_scroll = 0;
        let l3 = edit_modal_layout(&em);
        assert!(l3.child_rows.is_empty());
        assert!(l3.card.1 > 0.0 && l3.card.1 + l3.card.3 < WIN_H);
    }

    #[test]
    fn add_apps_modal_scrolls_and_maps_global_indices() {
        let modal = AddAppsModal { scroll: 0, ..Default::default() };
        // 10 suggestions : 7 visibles, lignes 0..6
        let (_, rows, browse, close) = add_modal_layout(&modal, 10);
        assert_eq!(rows.len(), ADD_MODAL_VISIBLE);
        assert_eq!(rows[0].0, 0);
        assert_eq!(rows[6].0, 6);
        let (x, y) = center(rows[0].1);
        assert_eq!(hit_test_add_modal(&modal, 10, x, y), Hit::ModalAddRow(0));
        let (x, y) = center(rows[6].1);
        assert_eq!(hit_test_add_modal(&modal, 10, x, y), Hit::ModalAddRow(6));
        let (x, y) = center(browse);
        assert_eq!(hit_test_add_modal(&modal, 10, x, y), Hit::ModalAddBrowse);
        let (x, y) = center(close);
        assert_eq!(hit_test_add_modal(&modal, 10, x, y), Hit::ModalAddClose);
        // Défilement : la première ligne visible devient l'index 3
        let scrolled = AddAppsModal { scroll: 3, ..Default::default() };
        let (_, rows, _, _) = add_modal_layout(&scrolled, 10);
        assert_eq!(rows[0].0, 3);
        assert_eq!(rows[6].0, 9);
        // Défilement borné au maximum (10 - 7 = 3)
        let (_, rows, _, _) = add_modal_layout(&AddAppsModal { scroll: 99, ..Default::default() }, 10);
        assert_eq!(rows[0].0, 3);
        // Liste vide : aucune ligne, la boîte reste utilisable
        let (_, rows, browse, close) = add_modal_layout(&AddAppsModal { scroll: 0, ..Default::default() }, 0);
        assert!(rows.is_empty());
        assert!(hit_test_add_modal(&modal, 0, center(browse).0, center(browse).1) == Hit::ModalAddBrowse);
        assert!(hit_test_add_modal(&modal, 0, center(close).0, center(close).1) == Hit::ModalAddClose);
    }

    #[test]
    fn modal_offers_only_available_sections() {
        let save = ChoiceModal {
            kind: ModalKind::Save,
            has_style: true,
            has_items: true,
        };
        let kinds: Vec<Choice> = modal_choices(&save).into_iter().map(|(c, _)| c).collect();
        assert_eq!(kinds, vec![Choice::Style, Choice::Apps, Choice::All, Choice::Cancel]);
        for (choice, rect) in modal_choices(&save) {
            let (x, y) = center(rect);
            let expected = match choice {
                Choice::Style => Hit::ModalStyle,
                Choice::Apps => Hit::ModalApps,
                Choice::All => Hit::ModalAll,
                Choice::Cancel => Hit::ModalCancel,
            };
            assert_eq!(hit_test_modal(&save, x, y), expected);
        }
        assert_eq!(hit_test_modal(&save, 5.0, 5.0), Hit::None);

        let style_only = ChoiceModal {
            kind: ModalKind::Import,
            has_style: true,
            has_items: false,
        };
        let kinds: Vec<Choice> = modal_choices(&style_only).into_iter().map(|(c, _)| c).collect();
        assert_eq!(kinds, vec![Choice::Style, Choice::Cancel]);

        let apps_only = ChoiceModal {
            kind: ModalKind::Import,
            has_style: false,
            has_items: true,
        };
        let kinds: Vec<Choice> = modal_choices(&apps_only).into_iter().map(|(c, _)| c).collect();
        assert_eq!(kinds, vec![Choice::Apps, Choice::Cancel]);

        let full = ChoiceModal {
            kind: ModalKind::Import,
            has_style: true,
            has_items: true,
        };
        let kinds: Vec<Choice> = modal_choices(&full).into_iter().map(|(c, _)| c).collect();
        assert_eq!(kinds, vec![Choice::Style, Choice::Apps, Choice::All, Choice::Cancel]);
        let (_, buttons) = modal_layout(&full);
        let last = buttons.last().unwrap().1;
        assert!(last.1 + last.3 < WIN_H - 10.0);
    }

    #[test]
    fn controls_do_not_overlap_in_general_tab() {
        assert!(LANG_COMBO_RECT.1 + LANG_COMBO_RECT.3 < SAVE_RECT.1 - 20.0);
        assert!(SAVE_RECT.1 > LANG_COMBO_RECT.1 && IMPORT_RECT.1 == SAVE_RECT.1);
        assert!(SAVE_RECT.1 + SAVE_RECT.3 < general_toggle_row_y(0) - 8.0);
        let toggles_end = general_toggle_row_y(TOGGLE_COUNT - 1) + GEN_TOGGLE_ROW;
        let gl = general_layout();
        assert!(toggles_end <= gl.delay_row_y);
        assert!(gl.delay_row_y + 60.0 < gl.full_toggle_y);
        assert!(gl.full_toggle_y + GEN_TOGGLE_ROW <= gl.hotkey_row_y);
        assert!(gl.hotkey_rect.1 == gl.hotkey_row_y && gl.hotkey_rect.3 == 38.0);
        assert!(gl.hotkey_row_y + gl.hotkey_rect.3 < gl.hotkey_hint_y);
        assert!(gl.hotkey_hint_y + 8.0 < WIN_H);
        // Le séparateur ne déborde pas de la fenêtre quand le masquage auto est actif.
        assert!(gl.delay_note_y + 8.0 <= gl.full_toggle_y);
    }

    #[test]
    fn general_delay_is_shown_only_with_auto_hide_and_toggle_order() {
        // 6 interrupteurs : lanceur en 2e, nom au survol, nom dans les dossiers,
        // verrouiller, puis masquage automatique en dernier juste avant le délai.
        assert_eq!(TOGGLE_COUNT, 6);
        let def = Config::default();
        assert!(def.launcher_only, "mode lanceur cochée par défaut");
        assert!(!def.group_labels, "noms masqués dans les dossiers par défaut");
        assert!(toggle_value(&def, 1));
        assert!(toggle_value(&def, 2));
        assert!(!toggle_value(&def, 3));
        assert!(!toggle_value(&def, 5));
        // Délai masqué (et non cliquable) si « Masquer automatiquement » est décoché.
        let row = slider_row_y(Tab::General, 0);
        let mut cfg = def.clone();
        cfg.auto_hide = false;
        assert_eq!(
            hit_test_screens(Tab::General, &cfg, 0, 1, false, SLIDER_X0 + 5.0, row + 40.0),
            Hit::None
        );
        cfg.auto_hide = true;
        assert_eq!(
            hit_test_screens(Tab::General, &cfg, 0, 1, false, SLIDER_X0 + 5.0, row + 40.0),
            Hit::Slider(SL_DELAY)
        );
    }

    #[test]
    fn icon_and_spacing_sliders_are_capped_to_fit_the_screen() {
        // Beaucoup d'icônes sur un écran étroit : la taille max est plafonnée.
        let mut cfg = Config::default();
        cfg.items = (0..34).map(|i| DockItem::new(format!("app{i}.exe"), None)).collect();
        cfg.spacing = 10.0;
        let ctx = SettingsCtx {
            work_across: 1920.0,
            n_items: 34,
            icons: cfg.icons_global(),
        };
        let (min_i, max_i, _) = slider_dyn_bounds(SL_ICON_SIZE, &cfg, &ctx);
        assert_eq!(min_i, 28.0);
        assert!(max_i < 100.0 && max_i >= 35.0, "max_i={max_i}");
        // Même avec la taille max, le dock tient sur l'écran.
        cfg.icon_size = max_i;
        assert!((cfg.effective_icon_size(1920.0) - max_i).abs() < 0.01);
        // Espacement plafonné lui aussi.
        cfg.spacing = 24.0;
        let (_, max_s, _) = slider_dyn_bounds(SL_SPACING, &cfg, &ctx);
        assert!(max_s < 24.0);
        ctx_check_spacing(&cfg, &ctx, max_s);
        // Sur un grand écran avec peu d'icônes, les bornes statiques s'appliquent.
        let ctx_wide = SettingsCtx {
            work_across: 3840.0,
            n_items: 4,
            icons: Config::default().icons_global(),
        };
        let (_, max_iw, _) = slider_dyn_bounds(SL_ICON_SIZE, &Config::default(), &ctx_wide);
        assert_eq!(max_iw, 100.0);
        let (_, max_sw, _) = slider_dyn_bounds(SL_SPACING, &Config::default(), &ctx_wide);
        assert_eq!(max_sw, 24.0);
        // Le glissement au-delà du maximum est bloqué à la valeur limite.
        cfg.spacing = 10.0;
        set_slider_ctx(&mut cfg, SL_ICON_SIZE, 999.0, "d", &ctx);
        assert_eq!(cfg.icon_size, max_i);
        assert!(slider_at_fit_limit(&cfg, SL_ICON_SIZE, &ctx));
        let frac = slider_frac_ctx(&cfg, SL_ICON_SIZE, &ScreenSetting::default(), &ctx);
        assert!((frac - 1.0).abs() < 1e-4);
        // Requête au-delà du knob : reste bornée.
        let v = slider_x_to_value_ctx(SL_ICON_SIZE, SLIDER_X1 + 500.0, &cfg, &ctx);
        assert!(v <= max_i + 0.001);
    }

    fn ctx_check_spacing(cfg: &Config, ctx: &SettingsCtx, max_s: f32) {
        let n = ctx.n_items as f32;
        let total = n * cfg.icon_size + (n - 1.0) * max_s;
        assert!(total <= ctx.work_across - 108.0 + 0.01);
    }

    #[test]
    fn applications_tab_controls_fit_the_window() {
        // Mode partagé et mode indépendant : listes, séparateur, boutons d'ajout et note.
        for independent in [false, true] {
            let list_y = app_list_y(independent);
            let list_end = list_y + APP_VISIBLE as f32 * APP_ROW_H;
            assert!(list_end < 560.0, "indep={independent} fin={list_end}");
            assert!(APP_ADD_OPEN_RECT.1 > list_end + 20.0);
            assert!(APP_ROW1_Y + APP_BTN_H < APP_ROW2_Y);
            assert!(APP_ROW2_Y + APP_BTN_H < APP_ROW3_Y);
            assert!(APP_ROW3_Y + APP_BTN_H < 726.0);
            // Rangée 1 : Ajouter une application, Ajouter un dossier, Créer un groupe.
            assert!((APP_ADD_OPEN_RECT.1 - APP_ADD_FOLDER_RECT.1).abs() < 0.01);
            assert!((APP_ADD_FOLDER_RECT.1 - APP_CREATE_GROUP_RECT.1).abs() < 0.01);
            assert!(APP_ADD_OPEN_RECT.0 + APP_ADD_OPEN_RECT.2 < APP_ADD_FOLDER_RECT.0);
            assert!(APP_ADD_FOLDER_RECT.0 + APP_ADD_FOLDER_RECT.2 < APP_CREATE_GROUP_RECT.0);
            assert!((APP_CREATE_GROUP_RECT.0 + APP_CREATE_GROUP_RECT.2 - RIGHT).abs() < 0.01);
            // Rangée 2 : Rechercher, Ajouter le menu Démarrer, Ajouter une horloge.
            assert!((APP_ADD_BROWSE_RECT.1 - APP_ADD_START_RECT.1).abs() < 0.01);
            assert!((APP_ADD_START_RECT.1 - APP_ADD_CLOCK_RECT.1).abs() < 0.01);
            assert!(APP_ADD_BROWSE_RECT.0 + APP_ADD_BROWSE_RECT.2 < APP_ADD_START_RECT.0);
            assert!(APP_ADD_START_RECT.0 + APP_ADD_START_RECT.2 < APP_ADD_CLOCK_RECT.0);
            assert!((APP_ADD_CLOCK_RECT.0 + APP_ADD_CLOCK_RECT.2 - RIGHT).abs() < 0.01);
            // Rangée 3 : bouton séparateur pleine largeur.
            assert_eq!(APP_ADD_SEPARATOR_RECT.0, M);
            assert!((APP_ADD_SEPARATOR_RECT.2 - (RIGHT - M)).abs() < 0.01);
            assert_eq!(APP_ADD_SEPARATOR_RECT.1, APP_ROW3_Y);
        }
        assert!(APP_ROW3_Y + APP_BTN_H < 726.0 && 726.0 < WIN_H);
        // Boutons de mode côte à côte, au-dessus de la liste et des chips.
        let modes = app_mode_rects();
        assert_eq!(modes[0].1, APP_MODE_Y);
        assert!(modes[0].0 + modes[0].2 < modes[1].0);
        assert!((modes[1].0 + modes[1].2 - RIGHT).abs() < 0.01);
        assert!(APP_MODE_Y + APP_MODE_H < app_list_y(false));
        assert!(APP_CHIP_Y >= APP_MODE_Y + APP_MODE_H);
        assert!(APP_CHIP_Y + SCREEN_CHIP_H < app_list_y(true));
    }

    #[test]
    fn applications_tab_has_mode_buttons_and_per_screen_chips() {
        let modes = app_mode_rects();
        for (i, expected) in [Hit::AppsShared, Hit::AppsIndependent].iter().enumerate() {
            let (x, y) = center(modes[i]);
            assert_eq!(hit_test_screens(Tab::Applications, &Config::default(), 0, 3, false, x, y), *expected);
            assert_eq!(hit_test_screens(Tab::Applications, &Config::default(), 0, 3, true, x, y), *expected);
            assert_ne!(hit_test_screens(Tab::General, &Config::default(), 0, 3, false, x, y), *expected);
        }
        // Chips de sélection d'écran : uniquement en mode « une liste par écran ».
        for i in 0..3 {
            let (x, y) = center(screen_chip_rect_at(i, APP_CHIP_Y));
            assert_eq!(
                hit_test_screens(Tab::Applications, &Config::default(), 0, 3, true, x, y),
                Hit::ScreenPick(i)
            );
            assert_ne!(
                hit_test_screens(Tab::Applications, &Config::default(), 0, 3, false, x, y),
                Hit::ScreenPick(i)
            );
        }
        // Boutons d'ajout : dossier, séparateur et groupe accessibles.
        for (rect, expected) in [
            (APP_ADD_FOLDER_RECT, Hit::AddAppFolder),
            (APP_ADD_START_RECT, Hit::AddStartMenu),
            (APP_ADD_CLOCK_RECT, Hit::AddClock),
            (APP_ADD_SEPARATOR_RECT, Hit::AddSeparator),
            (APP_CREATE_GROUP_RECT, Hit::AddGroup),
        ] {
            let (x, y) = center(rect);
            assert_eq!(
                hit_test_screens(Tab::Applications, &Config::default(), 0, 3, false, x, y),
                expected
            );
            assert_ne!(
                hit_test_screens(Tab::General, &Config::default(), 0, 3, false, x, y),
                expected
            );
        }
        // Actions de ligne : décalées en mode indépendant.
        let (gear_s, cross_s) = app_row_action_rects(0, app_list_y(false));
        let (gear_i, cross_i) = app_row_action_rects(0, app_list_y(true));
        assert_eq!(
            hit_test_screens(Tab::Applications, &Config::default(), 0, 3, false, center(cross_s).0, center(cross_s).1),
            Hit::AppRemove(0)
        );
        assert_eq!(
            hit_test_screens(Tab::Applications, &Config::default(), 0, 3, false, center(gear_s).0, center(gear_s).1),
            Hit::AppEdit(0)
        );
        assert_eq!(
            hit_test_screens(Tab::Applications, &Config::default(), 0, 3, true, center(gear_i).0, center(gear_i).1),
            Hit::AppEdit(0)
        );
        assert_eq!(
            hit_test_screens(Tab::Applications, &Config::default(), 0, 3, true, center(cross_i).0, center(cross_i).1),
            Hit::AppRemove(0)
        );
        assert_ne!(
            hit_test_screens(Tab::Applications, &Config::default(), 0, 3, false, center(cross_i).0, center(cross_i).1),
            Hit::AppRemove(0)
        );
    }

    #[test]
    fn position_tab_has_level_buttons_below_margin() {
        for n in [1usize, 3, 5, 7] {
            let mry = margin_row_y(n);
            assert!(mry + 98.0 < niveau_section_y(n));
            let rects = level_button_rects(n);
            assert!((rects[0].0 - M).abs() < 0.01);
            assert!((rects[1].0 + rects[1].2 - RIGHT).abs() < 0.01);
            assert!(rects[0].0 + rects[0].2 < rects[1].0);
            assert!(rects[0].1 > niveau_section_y(n));
            assert!(rects[0].1 + rects[0].3 < WIN_H, "n={n} niveau déborde");
            for (i, expected) in [Hit::LevelTop, Hit::LevelBottom].iter().enumerate() {
                let (x, y) = center(rects[i]);
                assert_eq!(hit_test_screens(Tab::Position, &Config::default(), 0, n, false, x, y), *expected);
                assert_ne!(hit_test_screens(Tab::Style, &Config::default(), 0, n, false, x, y), *expected);
            }
        }
    }

    #[test]
    fn start_with_windows_is_first_toggle() {
        let mut cfg = Config::default();
        assert!(!toggle_value(&cfg, 0));
        cfg.start_on_login = true;
        assert!(toggle_value(&cfg, 0));
        // Le mode lanceur (2e interrupteur) est coché par défaut.
        assert!(toggle_value(&cfg, 1));
        cfg.launcher_only = false;
        assert!(!toggle_value(&cfg, 1));
        // Le masquage automatique est le dernier interrupteur (juste avant le délai).
        assert!(!toggle_value(&cfg, TOGGLE_COUNT - 1));
        cfg.auto_hide = true;
        assert!(toggle_value(&cfg, TOGGLE_COUNT - 1));
    }

    #[test]
    fn slider_mapping_is_reversible_and_quantized() {
        let device = r"\\.\DISPLAY1";
        for i in 0..SLIDER_COUNT {
            let (min, max, step) = slider_bounds(i);
            let mut cfg = Config::default();
            set_slider(&mut cfg, i, min, device);
            let scr = cfg.screen_or_default(device);
            assert!((slider_value(&cfg, i, &scr) - min).abs() < 1e-4, "slider {i} min");
            set_slider(&mut cfg, i, max, device);
            let scr = cfg.screen_or_default(device);
            assert!((slider_value(&cfg, i, &scr) - max).abs() < 1e-4, "slider {i} max");
            assert!((slider_frac(&cfg, i, &scr) - 1.0).abs() < 1e-4);
            let v = slider_x_to_value(i, SLIDER_X0 + SLIDER_W * 0.37);
            set_slider(&mut cfg, i, v, device);
            let scr = cfg.screen_or_default(device);
            let stored = slider_value(&cfg, i, &scr);
            let k = (stored - min) / step;
            assert!((k - k.round()).abs() < 1e-3, "slider {i} pas");
            assert!(stored >= min - 1e-4 && stored <= max + 1e-4);
        }
    }

    #[test]
    fn corner_sliders_are_independent_per_corner_and_per_screen() {
        let a = r"\\.\DISPLAY1";
        let b = r"\\.\DISPLAY2";
        let mut cfg = Config::default();
        // Les 4 coins du dock sont réglables séparément sur l'écran A.
        set_slider(&mut cfg, SL_RADIUS_TL, 5.0, a);
        set_slider(&mut cfg, SL_RADIUS_TR, 12.0, a);
        set_slider(&mut cfg, SL_RADIUS_BR, 25.0, a);
        set_slider(&mut cfg, SL_RADIUS_BL, 60.0, a);
        let sa = cfg.screen_or_default(a);
        assert_eq!(sa.radius(0), 5.0);
        assert_eq!(sa.radius(1), 12.0);
        assert_eq!(sa.radius(2), 25.0);
        assert_eq!(sa.radius(3), 60.0);
        // L'écran B garde ses propres coins (ceux par défaut) : aucun mélange entre écrans.
        let sb = cfg.screen_or_default(b);
        assert_eq!(sb.radii(), [crate::config::DEFAULT_CORNER_RADIUS; 4]);
        set_slider(&mut cfg, SL_RADIUS_TL, 0.0, b);
        assert_eq!(cfg.screen_or_default(b).radius(0), 0.0);
        assert_eq!(cfg.screen_or_default(a).radius(0), 5.0);
        // Les coins sont bornés au maximum réglable.
        set_slider(&mut cfg, SL_RADIUS_BL, 999.0, a);
        assert_eq!(cfg.screen_or_default(a).radius(3), MAX_CORNER_RADIUS);
    }

    #[test]
    fn toggle_values_match_config() {
        let mut cfg = Config::default();
        for i in 0..TOGGLE_COUNT {
            let before = toggle_value(&cfg, i);
            match i {
                0 => cfg.start_on_login = !before,
                1 => cfg.launcher_only = !before,
                2 => cfg.show_labels = !before,
                3 => cfg.group_labels = !before,
                4 => cfg.lock_items = !before,
                _ => cfg.auto_hide = !before,
            }
            assert_eq!(toggle_value(&cfg, i), !before);
        }
    }

    #[test]
    fn color_picker_roundtrips_and_hits_all_controls() {
        // Conversion RGB -> HSV -> RGB fidèle (à 1 près) pour tous les préréglages.
        for c in COLOR_PRESETS {
            let (h, s, v) = rgb_to_hsv(c);
            let b = hsv_to_rgb(h, s, v);
            for k in 0..3 {
                assert!((b[k] as i32 - c[k] as i32).abs() <= 1, "{c:?} -> {b:?}");
            }
            assert!((0.0..=360.0).contains(&h));
        }
        assert_eq!(rgb_to_hex([20, 20, 20]), "#141414");
        assert_eq!(rgb_to_hex([255, 255, 255]), "#ffffff");
        // Disposition dans la fenêtre et zones cliquables.
        let l = color_layout();
        assert!(l.card.0 >= 0.0 && l.card.0 + l.card.2 <= WIN_W);
        assert!(l.card.1 >= 0.0 && l.card.1 + l.card.3 <= WIN_H);
        assert_eq!(hit_test_color_modal(l.sv.0 + 10.0, l.sv.1 + 10.0), Hit::ColorSV);
        assert_eq!(hit_test_color_modal(l.hue.0 + 2.0, l.hue.1 + 2.0), Hit::ColorHue);
        let (px, py) = center(l.presets[17].1);
        assert_eq!(hit_test_color_modal(px, py), Hit::ColorPreset(17));
        let (ox, oy) = center(l.ok);
        assert_eq!(hit_test_color_modal(ox, oy), Hit::ColorOk);
        let (cx, cy) = center(l.cancel);
        assert_eq!(hit_test_color_modal(cx, cy), Hit::ColorCancel);
        assert_eq!(hit_test_color_modal(2.0, 2.0), Hit::None);
        for (i, r) in &l.presets {
            assert!(r.0 + r.2 <= l.card.0 + l.card.2 - 20.0, "préréglage {i} hors carte");
        }
        // Couleur dérivée du sélecteur : blanc en haut à gauche (s=0, v=1).
        let m = ColorPickerModal {
            target: ColorTarget::CustomBg,
            initial: "#000000".into(),
            h: 0.0,
            s: 0.0,
            v: 1.0,
            drag: None,
        };
        assert_eq!(color_modal_hex(&m), "#ffffff");
        // Le modal est prioritaire dans le hit-test des paramètres.
        assert!(color_modal_hex(&ColorPickerModal {
            h: 120.0,
            s: 1.0,
            v: 1.0,
            ..m
        }) == "#00ff00");
    }

    #[test]
    fn every_tab_has_reachable_sliders() {
        for tab in Tab::ALL {
            for (local, &id) in tab_sliders(tab).iter().enumerate() {
                let ry = slider_row_y(tab, local);
                assert!(ry > 80.0 && ry < 640.0, "slider {id} hors zone dans {tab:?}");
                assert!(ry + 60.0 < WIN_H);
            }
        }
    }

    #[test]
    fn icon_tab_has_shared_or_per_screen_modes() {
        // Deux boutons de mode côte à côte, sous le titre de l'onglet.
        let modes = icon_mode_rects();
        assert!(modes[0].0 + modes[0].2 < modes[1].0);
        assert!((modes[1].0 + modes[1].2 - RIGHT).abs() < 0.01);
        assert_eq!(modes[0].1, ICON_MODE_Y);
        assert!(modes[0].1 + modes[0].3 < icon_layout(true).sliders_y0);
        let (x, y) = center(modes[0]);
        assert_eq!(hit_test(Tab::Icon, 0, x, y), Hit::IconsShared);
        let (x, y) = center(modes[1]);
        assert_eq!(hit_test(Tab::Icon, 0, x, y), Hit::IconsIndependent);
        assert_ne!(hit_test(Tab::General, 0, x, y), Hit::IconsIndependent);

        // Mode partagé : pas de chips d'écran ; chips d'un autre onglet non cliquables ici.
        let shared = Config::default();
        assert!(shared.shared_icons);
        let (cx, cy) = center(screen_chip_rect_at(1, ICON_CHIP_Y));
        assert_ne!(
            hit_test_screens(Tab::Icon, &shared, 0, 3, false, cx, cy),
            Hit::ScreenPick(1)
        );
        // Chaque curseur d'icônes répond aux coordonnées du mode partagé.
        for (local, &id) in tab_sliders(Tab::Icon).iter().enumerate() {
            let ry = icon_slider_row_y(true, local);
            assert_eq!(hit_test(Tab::Icon, 0, SLIDER_X0 + 5.0, ry + 40.0), Hit::Slider(id));
        }

        // Mode « icônes différentes selon l'écran » : chips visibles et cliquables.
        let mut indep = Config::default();
        indep.shared_icons = false;
        for i in 0..3 {
            let (x, y) = center(screen_chip_rect_at(i, ICON_CHIP_Y));
            assert_eq!(
                hit_test_screens(Tab::Icon, &indep, 0, 3, false, x, y),
                Hit::ScreenPick(i)
            );
        }
        // Le décalage des chips est bien pris en compte pour curseurs, options et indicateur.
        let lay = icon_layout(false);
        assert!(lay.chips_y.is_some());
        assert!(icon_slider_row_y(false, 0) > icon_slider_row_y(true, 0));
        for (local, &id) in tab_sliders(Tab::Icon).iter().enumerate() {
            let ry = icon_slider_row_y(false, local);
            assert_eq!(
                hit_test_screens(Tab::Icon, &indep, 0, 3, false, SLIDER_X0 + 5.0, ry + 40.0),
                Hit::Slider(id)
            );
        }
        for i in 0..ICON_OPT_COUNT {
            let ry = icon_opt_row_y_for(false, i);
            assert_eq!(
                hit_test_screens(Tab::Icon, &indep, 0, 3, false, M + 40.0, ry + 20.0),
                Hit::IconOpt(i)
            );
        }
        for (i, rect) in indicator_style_rects_for(false).iter().enumerate() {
            let (x, y) = center(*rect);
            assert_eq!(
                hit_test_screens(Tab::Icon, &indep, 0, 3, false, x, y),
                Hit::IndicatorStyle(i)
            );
        }
        for (i, rect) in indicator_side_rects_for(false).iter().enumerate() {
            let (x, y) = center(*rect);
            assert_eq!(
                hit_test_screens(Tab::Icon, &indep, 0, 3, false, x, y),
                Hit::IndicatorSide(i)
            );
        }
        // Tout tient dans la fenêtre.
        assert!(lay.ind_note_y + 8.0 < WIN_H);
    }

    #[test]
    fn general_full_hide_and_hotkey_are_hit_tested() {
        let gl = general_layout();
        let mut cfg = Config::default();
        cfg.auto_hide = true;
        // Masquage complet : interrupteur cliquable, champ du raccourci masqué tant qu'il est décoché.
        let (fx, fy) = (M + 50.0, gl.full_toggle_y + 10.0);
        assert_eq!(
            hit_test_screens(Tab::General, &cfg, 0, 1, false, fx, fy),
            Hit::AutoHideFull
        );
        let (hx, hy) = center(gl.hotkey_rect);
        assert_eq!(
            hit_test_screens(Tab::General, &cfg, 0, 1, false, hx, hy),
            Hit::None
        );
        cfg.auto_hide_full = true;
        assert_eq!(
            hit_test_screens(Tab::General, &cfg, 0, 1, false, hx, hy),
            Hit::HotkeyField
        );
        assert_eq!(
            hit_test_screens(Tab::General, &cfg, 0, 1, false, fx, fy),
            Hit::AutoHideFull
        );
        // Sans masquage automatique, ni l'un ni l'autre n'est accessible.
        cfg.auto_hide = false;
        assert_eq!(
            hit_test_screens(Tab::General, &cfg, 0, 1, false, fx, fy),
            Hit::None
        );
        assert_eq!(
            hit_test_screens(Tab::General, &cfg, 0, 1, false, hx, hy),
            Hit::None
        );
        // Le champ du raccourci ne recouvre pas l'interrupteur ni la note d'aide.
        assert!(gl.hotkey_rect.1 >= gl.full_toggle_y + GEN_TOGGLE_ROW);
        assert!(gl.hotkey_hint_y > gl.hotkey_rect.1 + gl.hotkey_rect.3);
        assert!(gl.hotkey_hint_y + 8.0 < WIN_H);
    }

    #[test]
    fn applications_rows_have_a_drag_handle_before_the_icon() {
        for independent in [false, true] {
            let list_y = app_list_y(independent);
            let drag = app_row_drag_rect(0, list_y);
            let (dx, dy) = center(drag);
            let hit = hit_test_screens(
                Tab::Applications,
                &Config::default(),
                0,
                3,
                independent,
                dx,
                dy,
            );
            assert_eq!(hit, Hit::AppDrag(0), "indep={independent}");
            // La poignée est à gauche de l'icône et du texte (décalés à droite).
            assert!(drag.0 + drag.2 < APP_ROW_ICON_X);
            assert!(APP_ROW_ICON_X + 34.0 < APP_ROW_TEXT_X);
            assert!(drag.1 >= list_y && drag.1 + drag.3 <= list_y + APP_ROW_H);
            // Un point entre la poignée et l'icône ne déclenche aucune action de ligne.
            let gap_x = (drag.0 + drag.2 + APP_ROW_ICON_X) * 0.5;
            assert_eq!(
                hit_test_screens(Tab::Applications, &Config::default(), 0, 3, independent, gap_x, dy),
                Hit::None
            );
            // Avec défilement, la poignée vise bien la ligne visible (scroll + local).
            let drag2 = app_row_drag_rect(2, list_y);
            assert_eq!(
                hit_test_screens(
                    Tab::Applications,
                    &Config::default(),
                    5,
                    3,
                    independent,
                    center(drag2).0,
                    center(drag2).1
                ),
                Hit::AppDrag(7)
            );
            // Hors de la liste (ligne suivante non visible) : rien.
            let drag_off = app_row_drag_rect(APP_VISIBLE, list_y);
            assert_eq!(
                hit_test_screens(
                    Tab::Applications,
                    &Config::default(),
                    0,
                    3,
                    independent,
                    center(drag_off).0,
                    center(drag_off).1
                ),
                Hit::None
            );
        }
    }
}
