//! État, géométrie, animation et rendu du dock.
//!
//! Le dock peut être posé sur les 4 bords de l'écran. Pour unifier le code, tout est
//! calculé dans un repère `(a, u)` : `a` = position le long de l'axe du dock (x pour
//! bas/haut, y pour gauche/droite), `u` = profondeur depuis le bord de l'écran
//! (0 = bord de l'écran). La conversion vers les pixels de la fenêtre se fait au rendu.

use std::f32::consts::PI;
use std::time::Instant;

use tiny_skia::{Color, FillRule, Paint, Pixmap, Transform};
use windows::Win32::Foundation::HWND;

use crate::config::{Config, DockPosition, IndicatorSide, IndicatorStyle};
use crate::layered::LayeredSurface;
use crate::platform::{MonitorInfo, ResolvedItem};
use crate::render::{self, Align, Renderer};
use crate::util::{approach, ease_in_out, ease_out_cubic};

// Métriques logiques (px à 96 DPI).
/// Réserve côté bord de l'écran : 0 → le dock est collé au bord quand la marge vaut 0.
pub const SHADOW_BOTTOM: f32 = 0.0;
pub const PAD_X: f32 = 12.0;
pub const PAD_TOP: f32 = 10.0;
pub const PAD_BOTTOM: f32 = 10.0;
pub const IND_H: f32 = 7.0;
pub const LABEL_GAP: f32 = 8.0;
pub const LABEL_H: f32 = 27.0;
pub const TOP_MARGIN: f32 = 6.0;
pub const BOUNCE_LIFT: f32 = 12.0;
pub const BOUNCE_TOTAL: f32 = 0.65;
pub const HANDLE_W: f32 = 42.0;
pub const HANDLE_H: f32 = 4.0;
pub const DOCK_EDGE_MARGIN: f32 = 14.0; // réserve d'ombre autour du contenu
/// Largeur (px logiques) d'un séparateur visuel entre deux groupes d'icônes.
pub const SEPARATOR_W: f32 = 10.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct RunState {
    pub count: u32,
    pub active: bool,
}

/// Application contenue dans un groupe personnalisé (menu déroulant du dock).
pub struct DockChild {
    pub icon: Pixmap,
    pub resolved: ResolvedItem,
    pub name: String,
    /// Chemin (ou cible `shell:AppsFolder\…` / URL) de l'application enfant.
    pub path: String,
}

pub struct DockEntry {
    pub icon: Pixmap,
    pub resolved: ResolvedItem,
    pub name: String,
    pub run: RunState,
    /// Applications d'un groupe personnalisé (menu de raccourcis) ; vide sinon.
    pub children: Vec<DockChild>,
    /// Vrai si l'élément est un groupe (même vide).
    pub is_group: bool,
    /// Vrai si l'élément est un simple séparateur visuel (non lançable).
    pub separator: bool,
    /// Widget horloge (heure + date du jour dessinées dans la tuile).
    pub clock: bool,
    /// Bouton d'ouverture du menu Démarrer de Windows.
    pub start_menu: bool,
}

/// Libellé court de la date pour la tuile horloge (ex. « sam. 26 » / « Sat 26 »).
fn clock_date_label(lang: crate::config::Language, weekday: u16, day: u16) -> String {
    const WD_FR: [&str; 7] = ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."];
    const WD_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let i = (weekday as usize).min(6);
    match lang {
        crate::config::Language::Fr => format!("{} {:02}", WD_FR[i], day),
        crate::config::Language::En => format!("{} {:02}", WD_EN[i], day),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Slot {
    pub center_x: f32,
    pub width: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Geometry {
    /// Taille de la fenêtre le long de l'axe du dock (pile d'icônes).
    pub across: f32,
    /// Profondeur de la fenêtre (perpendiculaire au bord de l'écran).
    pub depth: f32,
    pub icon_size: f32,
    /// Coordonnée u (depuis le bord de l'écran) du bas des icônes au repos.
    pub u_icon_base: f32,
    /// Coordonnée u du centre de l'indicateur d'application en cours (rond / barre).
    pub u_indicator: f32,
    /// L'indicateur est-il du côté intérieur du dock (de l'autre côté des icônes) ?
    pub indicator_inner: bool,
    /// Épaisseur de la bande réservée à l'indicateur (0 si aucun indicateur).
    pub indicator_band: f32,
    /// Réglages d'icônes effectifs de ce dock (propres à son écran si le mode
    /// « icônes différentes selon l'écran » est actif).
    pub spacing: f32,
    pub zoom: f32,
    pub zoom_radius: f32,
    pub edge: DockPosition,
}

#[derive(Debug, Clone, Copy)]
pub struct DragState {
    pub index: usize,
    pub start_x: f32,
    pub start_y: f32,
    pub active: bool,
}

pub struct Dock {
    pub hwnd: HWND,
    /// Écran sur lequel ce dock est affiché (zone de travail, DPI…).
    pub monitor: MonitorInfo,
    pub dpi_scale: f32,
    pub pixel_w: i32,
    pub pixel_h: i32,
    pub win_x: i32,
    pub win_y: i32,
    /// Rectangle écran (x, y, largeur, hauteur en pixels) du fond visible du dock.
    pub bg_screen: (i32, i32, i32, i32),
    pub geo: Geometry,
    /// Arrondi des 4 coins du fond (px logiques) : haut gauche, haut droit,
    /// bas droit, bas gauche — réglé indépendamment pour chaque écran.
    pub corner_radii: [f32; 4],
    pub entries: Vec<DockEntry>,
    pub scales: Vec<f32>,
    pub bounces: Vec<f32>,
    pub hover: Option<usize>,
    pub hover_t: f32,
    pub pressed: Option<usize>,
    pub drag: Option<DragState>,
    pub reveal: f32,
    pub inside: bool,
    /// Dock affiché par le raccourci clavier (masquage complet) : reste visible tant que
    /// le curseur ne l'a pas survolé, puis le masquage automatique reprend son cours.
    pub hotkey_revealed: bool,
    pub hide_at: Option<Instant>,
    pub surface: Option<LayeredSurface>,
    pub canvas: Option<Pixmap>,
    pub slots: Vec<Slot>,
    /// Dernière géométrie du fond (coordonnées logiques, repère (a, u)).
    pub dock_rect: (f32, f32, f32, f32),
    pub handle_rect: (f32, f32, f32, f32),
    pub anim_timer: bool,
    pub last_tick: Instant,
    pub visible: bool,
}

impl Dock {
    pub fn new() -> Self {
        Self {
            hwnd: HWND::default(),
            monitor: MonitorInfo::default(),
            dpi_scale: 1.0,
            pixel_w: 0,
            pixel_h: 0,
            win_x: 0,
            win_y: 0,
            bg_screen: (0, 0, 0, 0),
            geo: Geometry {
                across: 600.0,
                depth: 200.0,
                icon_size: 54.0,
                u_icon_base: SHADOW_BOTTOM + PAD_BOTTOM,
                u_indicator: SHADOW_BOTTOM + PAD_BOTTOM,
                indicator_inner: true,
                indicator_band: 0.0,
                spacing: 10.0,
                zoom: 1.85,
                zoom_radius: 2.5,
                edge: DockPosition::Bottom,
            },
            corner_radii: [
                crate::config::DEFAULT_CORNER_RADIUS;
                4
            ],
            entries: Vec::new(),
            scales: vec![1.0],
            bounces: Vec::new(),
            hover: None,
            hover_t: 0.0,
            pressed: None,
            drag: None,
            reveal: 1.0,
            inside: false,
            hotkey_revealed: false,
            hide_at: None,
            surface: None,
            canvas: None,
            slots: Vec::new(),
            dock_rect: (0.0, 0.0, 0.0, 0.0),
            handle_rect: (0.0, 0.0, HANDLE_W, HANDLE_H),
            anim_timer: false,
            last_tick: Instant::now(),
            visible: true,
        }
    }

    /// (Re)dimensionne la surface de rendu et mémorise la position de la fenêtre.
    pub fn configure_geometry(
        &mut self,
        geo: Geometry,
        win_x: i32,
        win_y: i32,
        pixel_w: i32,
        pixel_h: i32,
        dpi: f32,
        corner_radii: [f32; 4],
    ) {
        self.geo = geo;
        self.dpi_scale = dpi;
        self.win_x = win_x;
        self.win_y = win_y;
        self.corner_radii = corner_radii;
        if pixel_w != self.pixel_w || pixel_h != self.pixel_h || self.surface.is_none() {
            self.pixel_w = pixel_w.max(1);
            self.pixel_h = pixel_h.max(1);
            self.canvas = Pixmap::new(self.pixel_w as u32, self.pixel_h as u32);
            self.surface = LayeredSurface::new(self.pixel_w, self.pixel_h);
        }
        let n = self.entries.len().max(1);
        self.scales.resize(n, 1.0);
        self.bounces.resize(self.entries.len(), 0.0);
        self.hover = None;
        self.hover_t = 0.0;
        self.drag = None;
        self.pressed = None;
    }

    pub fn sync_entries(&mut self, entries: Vec<DockEntry>) {
        self.entries = entries;
        let n = self.entries.len().max(1);
        if self.scales.len() != n {
            self.scales.resize(n, 1.0);
        }
        self.bounces.resize(self.entries.len(), 0.0);
        if let Some(h) = self.hover {
            if h >= n {
                self.hover = None;
            }
        }
    }

    /// Remet les animations à plat (utilisé quand les entrées sont reconstruites).
    pub fn reset_motion(&mut self) {
        let n = self.entries.len().max(1);
        self.scales = vec![1.0; n];
        self.bounces = vec![0.0; self.entries.len()];
        self.hover = None;
        self.hover_t = 0.0;
        self.pressed = None;
        self.drag = None;
    }

    pub fn swap_entries(&mut self, a: usize, b: usize) {
        if a < self.entries.len() && b < self.entries.len() && a != b {
            self.entries.swap(a, b);
        }
        if a < self.scales.len() && b < self.scales.len() && a != b {
            self.scales.swap(a, b);
        }
        if a < self.bounces.len() && b < self.bounces.len() && a != b {
            self.bounces.swap(a, b);
        }
    }

    /// Convertit des coordonnées logiques client (lx, ly) en (a, u) :
    /// `a` le long de l'axe du dock, `u` la profondeur depuis le bord de l'écran.
    pub fn to_au(&self, lx: f32, ly: f32) -> (f32, f32) {
        let d = self.geo.depth;
        match self.geo.edge {
            DockPosition::Bottom => (lx, d - ly),
            DockPosition::Top => (lx, ly),
            DockPosition::Left => (ly, lx),
            DockPosition::Right => (ly, d - lx),
        }
    }

    /// Le curseur est-il dans la zone du fond du dock (ou des icônes) ?
    pub fn point_in_dock(&self, lx: f32, ly: f32) -> bool {
        let (da, du, dw, dh) = self.dock_rect;
        if dw <= 0.0 || dh <= 0.0 {
            return false;
        }
        let (a, u) = self.to_au(lx, ly);
        a >= da - 8.0 && a <= da + dw + 8.0 && u >= du - 6.0 && u <= du + dh + 20.0
    }

    /// Zone interactive complète (dock + bandelette de révélation en auto-hide).
    pub fn is_interactive_at(&self, cfg: &Config, lx: f32, ly: f32) -> bool {
        let (a, u) = self.to_au(lx, ly);
        if cfg.auto_hide {
            // Masquage complet : aucune zone de révélation au bord, le dock caché n'est
            // réaffiché que par le raccourci clavier global.
            if !cfg.auto_hide_full {
                let (ha, _hu, hw, _hh) = self.handle_rect;
                if a >= ha - 30.0 && a <= ha + hw + 30.0 && u >= 0.0 && u <= 18.0 {
                    return true;
                }
            }
            if self.reveal < 0.35 {
                return false;
            }
        }
        self.point_in_dock(lx, ly)
    }

    /// Avance l'animation d'une image. Retourne true s'il reste des mouvements en cours.
    pub fn animate(
        &mut self,
        cfg: &Config,
        dt: f32,
        now: Instant,
        cursor: Option<(f32, f32)>,
        hold_open: bool,
    ) -> bool {
        let dt = dt.clamp(0.001, 0.05);
        let seps: Vec<bool> = self.entries.iter().map(|e| e.separator).collect();
        let slots = compute_slots_for(&self.geo, &self.scales, self.geo.spacing, &seps);
        let active_drag = self.drag.map(|d| d.active).unwrap_or(false);
        let dragging = self.drag.is_some();

        let mut hover: Option<usize> = None;
        let mut targets = vec![1.0f32; slots.len()];
        let interact = !active_drag && self.reveal > 0.85;

        if active_drag {
            hover = self.drag.map(|d| d.index);
        } else if let Some((lx, ly)) = cursor {
            if interact && self.point_in_dock(lx, ly) {
                let (a, _u) = self.to_au(lx, ly);
                hover = slot_at(&slots, a, self.geo.spacing);
                if hover.is_some() {
                    let radius = (self.geo.zoom_radius * self.geo.icon_size).max(8.0);
                    for (i, sl) in slots.iter().enumerate() {
                        // Un séparateur ne grossit jamais et n'a pas de bulle de nom.
                        if seps.get(i).copied().unwrap_or(false) {
                            continue;
                        }
                        let q = ((a - sl.center_x).abs() / radius).min(1.0);
                        let bell = (1.0 - q * q).powi(2);
                        targets[i] = 1.0 + (self.geo.zoom - 1.0) * bell;
                    }
                }
            }
        }
        if let Some(h) = hover {
            if h >= slots.len()
                || (!active_drag && seps.get(h).copied().unwrap_or(false))
            {
                hover = None;
            }
        }

        let mut animating = false;
        if self.scales.len() != slots.len() {
            self.scales.resize(slots.len(), 1.0);
        }
        for i in 0..self.scales.len() {
            let t = targets[i];
            let s = approach(self.scales[i], t, 16.0, dt);
            self.scales[i] = s;
            if (s - t).abs() > 0.0012 {
                animating = true;
            }
        }

        self.hover = hover;
        let ht_target = if cfg.show_labels
            && self.hover.is_some()
            && !active_drag
            && self.reveal > 0.95
        {
            1.0
        } else {
            0.0
        };
        let ht = approach(self.hover_t, ht_target, 18.0, dt);
        self.hover_t = ht;
        if (ht - ht_target).abs() > 0.002 {
            animating = true;
        }

        // Auto-masquage : démarre le compte à rebours dès qu'on est hors du dock,
        // puis glisse le dock hors de l'écran une fois le délai écoulé.
        if !cfg.auto_hide || !cfg.auto_hide_full {
            self.hotkey_revealed = false;
        }
        if !cfg.auto_hide {
            self.hide_at = None;
        } else if !hold_open
            && !self.inside
            && !dragging
            && self.hide_at.is_none()
            && !self.hotkey_revealed
        {
            self.hide_at = Some(now + std::time::Duration::from_millis(cfg.auto_hide_delay_ms as u64));
        }
        let reveal_target = if !cfg.auto_hide
            || hold_open
            || self.inside
            || dragging
            || self.hotkey_revealed
        {
            1.0
        } else {
            match self.hide_at {
                Some(t) if now >= t => 0.0,
                _ => 1.0,
            }
        };
        if cfg.auto_hide || self.reveal < 1.0 {
            let speed = if reveal_target > self.reveal { 20.0 } else { 12.0 };
            let r = approach(self.reveal, reveal_target, speed, dt);
            self.reveal = r;
            if (r - reveal_target).abs() > 0.002 {
                animating = true;
            }
        } else {
            self.reveal = 1.0;
        }

        for b in self.bounces.iter_mut() {
            if *b > 0.0 {
                *b = (*b - dt).max(0.0);
                animating = true;
            }
        }
        animating
    }

    /// Dessine une image complète et met à jour la fenêtre layered.
    pub fn render(&mut self, r: &Renderer, cfg: &Config) {
        if self.pixel_w <= 0 || self.pixel_h <= 0 {
            return;
        }
        let s = self.dpi_scale;
        let edge = self.geo.edge;
        let is_vert = edge.is_vertical();
        let w_px = self.pixel_w as f32;
        let h_px = self.pixel_h as f32;
        let across_l = self.geo.across;
        let depth_l = self.geo.depth;
        let icon_l = self.geo.icon_size;
        let u_icon_base = self.geo.u_icon_base;

        let seps: Vec<bool> = self.entries.iter().map(|e| e.separator).collect();
        let slots = compute_slots_for(&self.geo, &self.scales, self.geo.spacing, &seps);
        if slots.is_empty() {
            return;
        }
        // Mémorisée pour le hit-testing (clics, drag & drop, réordonnancement).
        self.slots = slots.clone();
        let n = slots.len();
        let empty = self.entries.is_empty();

        let reveal = self.reveal.clamp(0.0, 1.0);
        let shift = (1.0 - ease_in_out(reveal)) * (depth_l - 6.0);

        let bounce_off: Vec<f32> = (0..n)
            .map(|i| {
                let rem = *self.bounces.get(i).unwrap_or(&0.0);
                if rem > 0.0 {
                    let p = (1.0 - rem / BOUNCE_TOTAL).clamp(0.0, 1.0);
                    BOUNCE_LIFT * ((p * 2.0 * PI).sin().abs()) * (1.0 - p)
                } else {
                    0.0
                }
            })
            .collect();

        let x_left = slots[0].center_x - slots[0].width * 0.5;
        let x_right = slots[n - 1].center_x + slots[n - 1].width * 0.5;
        let da0 = x_left - PAD_X;
        let dw = (x_right - x_left) + 2.0 * PAD_X;

        let active_drag = self.drag.map(|d| d.active).unwrap_or(false);
        let drag_index = self.drag.map(|d| d.index);

        // Hauteur du fond : fixe par défaut (les icônes surgissent du dock au survol),
        // ou extensible avec l'icône survolée si l'option est activée.
        let ind_inner_extra = if self.geo.indicator_inner {
            self.geo.indicator_band
        } else {
            0.0
        };
        let mut u_high = u_icon_base + icon_l + ind_inner_extra + PAD_TOP;
        if cfg.expand_dock {
            for i in 0..n {
                let sc = self.scales.get(i).copied().unwrap_or(1.0);
                let lift = if active_drag && drag_index == Some(i) {
                    7.0
                } else {
                    0.0
                };
                u_high = u_high.max(
                    u_icon_base + icon_l * sc + bounce_off[i] + ind_inner_extra + PAD_TOP + lift,
                );
            }
        }
        let dock_u_low = SHADOW_BOTTOM;
        let dock_depth_l = u_high - dock_u_low;
        self.dock_rect = (da0, dock_u_low, dw, dock_depth_l);
        let handle_a = across_l * 0.5 - HANDLE_W * 0.5;
        self.handle_rect = (handle_a, 1.2, HANDLE_W, HANDLE_H);

        // Repère (a, u) logique -> rectangle pixel (x, y, w, h).
        let map_rect = |a: f32, u: f32, alen: f32, ulen: f32| -> (f32, f32, f32, f32) {
            if !is_vert {
                let x = a * s;
                let w = alen * s;
                let h = ulen * s;
                let y = match edge {
                    DockPosition::Top => u * s,
                    _ => h_px - (u + ulen) * s,
                };
                (x, y, w, h)
            } else {
                let y = a * s;
                let h = alen * s;
                let w = ulen * s;
                let x = match edge {
                    DockPosition::Left => u * s,
                    _ => w_px - (u + ulen) * s,
                };
                (x, y, w, h)
            }
        };
        // Point (a, u) -> centre pixel.
        let map_point = |a: f32, u: f32| -> (f32, f32) {
            if !is_vert {
                let y = match edge {
                    DockPosition::Top => u * s,
                    _ => h_px - u * s,
                };
                (a * s, y)
            } else {
                let x = match edge {
                    DockPosition::Left => u * s,
                    _ => w_px - u * s,
                };
                (x, a * s)
            }
        };

        let Some(canvas) = self.canvas.as_mut() else {
            return;
        };
        canvas.fill(Color::TRANSPARENT);

        // ---- Poignée de révélation (auto-hide) ----
        // Pas de poignée en masquage complet : le dock ne revient qu'au raccourci clavier.
        if cfg.auto_hide && !cfg.auto_hide_full && reveal < 0.985 {
            let a_fade = (1.0 - reveal).clamp(0.0, 1.0).powf(0.7);
            let (ha, hu, hw, hh) = self.handle_rect;
            let (px, py, pw, ph) = map_rect(ha, hu, hw, hh);
            let rad = pw.min(ph) * 0.5;
            let mut under = Paint::default();
            under.set_color(render::rgba(0, 0, 0, (70.0 * a_fade) as u8));
            render::fill_round_rect(canvas, px - s, py - s, pw + 2.0 * s, ph + 2.0 * s, rad + s, &under);
            let mut pill = Paint::default();
            pill.set_color(render::rgba(255, 255, 255, (225.0 * a_fade) as u8));
            render::fill_round_rect(canvas, px, py, pw, ph, rad, &pill);
        }

        // ---- Fond du dock ----
        let du = dock_u_low - shift;
        let (bg_x, bg_y, bg_w, bg_h) = map_rect(da0, du, dw, dock_depth_l);
        // Mémorisé pour ancrer le menu (thémé) d'un groupe personnalisé près du dock.
        self.bg_screen = (
            self.win_x + bg_x.round() as i32,
            self.win_y + bg_y.round() as i32,
            bg_w.round() as i32,
            bg_h.round() as i32,
        );
        // Coins réglés indépendamment pour l'écran de ce dock [HG, HD, BD, BG].
        let radii = self
            .corner_radii
            .map(|r| r.clamp(0.0, crate::config::MAX_CORNER_RADIUS) * s);
        render::soft_shadow_corners(
            canvas,
            bg_x,
            bg_y,
            bg_w,
            bg_h,
            radii,
            0.40 * (0.25 + 0.75 * reveal),
            5,
            2.2 * s,
        );

        let pal = render::palette(cfg.theme, &cfg.custom_bg, &cfg.custom_bg2, cfg.custom_gradient);
        let pal_lum = 0.299 * pal.dock_top[0] as f32
            + 0.587 * pal.dock_top[1] as f32
            + 0.114 * pal.dock_top[2] as f32;
        let sep_rgb: (u8, u8, u8) = if pal_lum > 150.0 {
            (0, 0, 0)
        } else {
            (255, 255, 255)
        };
        let opacity = cfg.background_opacity.clamp(0.0, 1.0);
        let c_top = render::with_alpha(pal.dock_top, opacity);
        let c_bottom = render::with_alpha(pal.dock_bottom, opacity);
        let bg_paint = if !is_vert {
            render::vgradient(bg_x, bg_y, bg_y + bg_h, c_top, c_bottom)
        } else {
            render::lgradient(bg_x, bg_y, bg_x + bg_w, bg_y, c_top, c_bottom)
        };
        render::fill_round_rect_corners(canvas, bg_x, bg_y, bg_w, bg_h, radii, &bg_paint);

        // Reflet (côté « intérieur » du dock)
        if !is_vert {
            let gloss_h = bg_h * 0.46;
            if gloss_h > 2.0 {
                let gloss = render::vgradient(
                    bg_x,
                    bg_y,
                    bg_y + gloss_h,
                    render::rgba(255, 255, 255, (24.0 * opacity) as u8),
                    render::rgba(255, 255, 255, 0),
                );
                let gr = [
                    (radii[0] - 1.0 * s).max(0.0),
                    (radii[1] - 1.0 * s).max(0.0),
                    0.0,
                    0.0,
                ];
                if let Some(p) =
                    render::round_rect_path_corners(bg_x + 1.2 * s, bg_y + 1.0 * s, bg_w - 2.4 * s, gloss_h, gr)
                {
                    canvas.fill_path(&p, &gloss, FillRule::Winding, Transform::identity(), None);
                }
            }
        } else {
            let gloss_w = bg_w * 0.46;
            if gloss_w > 2.0 {
                let gloss = render::lgradient(
                    bg_x,
                    bg_y,
                    bg_x + gloss_w,
                    bg_y,
                    render::rgba(255, 255, 255, (24.0 * opacity) as u8),
                    render::rgba(255, 255, 255, 0),
                );
                let gr = [
                    (radii[0] - 1.0 * s).max(0.0),
                    0.0,
                    0.0,
                    (radii[3] - 1.0 * s).max(0.0),
                ];
                if let Some(p) =
                    render::round_rect_path_corners(bg_x + 1.0 * s, bg_y + 1.2 * s, gloss_w, bg_h - 2.4 * s, gr)
                {
                    canvas.fill_path(&p, &gloss, FillRule::Winding, Transform::identity(), None);
                }
            }
        }
        let inner_radii = radii.map(|r| (r - 0.6 * s).max(0.0));
        render::stroke_round_rect_corners(
            canvas,
            bg_x + 0.6 * s,
            bg_y + 0.6 * s,
            (bg_w - 1.2 * s).max(0.0),
            (bg_h - 1.2 * s).max(0.0),
            inner_radii,
            render::with_alpha(pal.border, 0.30 + 0.70 * opacity),
            1.1 * s,
        );

        // ---- Icônes ----
        let dot_u = self.geo.u_indicator - shift;
        for i in 0..n {
            let sc = self.scales.get(i).copied().unwrap_or(1.0);
            let w_l = icon_l * sc;
            let center_a = slots[i].center_x;
            let is_hover = self.hover == Some(i) && !active_drag && reveal > 0.9;
            let is_drag = active_drag && drag_index == Some(i);
            let drag_lift = if is_drag { 7.0 * s } else { 0.0 };
            let u_low = u_icon_base + bounce_off[i] - shift;
            let (ix, iy0, iw, _ih) = map_rect(center_a - w_l * 0.5, u_low, w_l, w_l);
            let iy = iy0 - drag_lift;

            if empty {
                // Bouton "+" (dock vide)
                let hov = if is_hover { 1.0 } else { 0.0 };
                let mut bg = Paint::default();
                bg.set_color(render::rgba(255, 255, 255, (22.0 + 26.0 * hov) as u8));
                render::fill_round_rect(canvas, ix, iy, iw, iw, iw * 0.22, &bg);
                render::stroke_round_rect(
                    canvas,
                    ix + 1.0 * s,
                    iy + 1.0 * s,
                    iw - 2.0 * s,
                    iw - 2.0 * s,
                    iw * 0.22,
                    render::rgba(255, 255, 255, (110.0 + 80.0 * hov) as u8),
                    1.4 * s,
                );
                let bar = iw * 0.34;
                let thick = (iw * 0.075).max(3.0);
                let cx = ix + iw * 0.5;
                let cy = iy + iw * 0.5;
                let mut plus = Paint::default();
                plus.set_color(render::rgba(255, 255, 255, 235));
                render::fill_round_rect(canvas, cx - bar * 0.5, cy - thick * 0.5, bar, thick, thick * 0.5, &plus);
                render::fill_round_rect(canvas, cx - thick * 0.5, cy - bar * 0.5, thick, bar, thick * 0.5, &plus);
                continue;
            }

            let Some(entry) = self.entries.get(i) else {
                continue;
            };

            // Séparateur visuel entre deux groupes d'icônes : simple trait (vertical pour
            // un dock horizontal, horizontal pour un dock vertical), jamais cliquable pour lancer.
            if entry.separator {
                let hot = !active_drag && self.hover == Some(i);
                let dragging_this = active_drag && drag_index == Some(i);
                let sep_len = (icon_l * 0.62).max(14.0);
                let line_th = 2.0f32;
                let u_lo = u_icon_base + (icon_l - sep_len) * 0.5 - shift;
                let (sx, sy, sw, sh) = map_rect(center_a - line_th * 0.5, u_lo, line_th, sep_len);
                if hot || dragging_this {
                    let (gx, gy, gw, gh) =
                        map_rect(center_a - line_th * 2.2, u_lo, line_th * 4.4, sep_len);
                    render::fill_round_rect_color(
                        canvas,
                        gx,
                        gy,
                        gw,
                        gh,
                        (line_th * 2.2 * s).min(gw.min(gh) * 0.5),
                        render::rgba(
                            sep_rgb.0,
                            sep_rgb.1,
                            sep_rgb.2,
                            if dragging_this { 46 } else { 26 },
                        ),
                    );
                }
                let alpha = if dragging_this {
                    235
                } else if hot {
                    155
                } else {
                    82
                };
                render::fill_round_rect_color(
                    canvas,
                    sx,
                    sy,
                    sw,
                    sh,
                    (line_th * 0.5 * s).min(sw.min(sh) * 0.5),
                    render::rgba(sep_rgb.0, sep_rgb.1, sep_rgb.2, alpha),
                );
                continue;
            }

            // Horloge : tuile arrondie affichant l'heure (HH:MM) et le jour + quantième.
            if entry.clock {
                let now = crate::platform::local_time();
                let light_bg = pal_lum > 150.0;
                let rad = iw * 0.22;
                let (fill, border, txt_col, dim_col) = if light_bg {
                    (
                        render::rgba(0, 0, 0, 16),
                        render::rgba(0, 0, 0, 44),
                        render::rgba(24, 26, 32, 248),
                        render::rgba(64, 70, 84, 235),
                    )
                } else {
                    (
                        render::rgba(255, 255, 255, 18),
                        render::rgba(255, 255, 255, 46),
                        render::rgba(246, 248, 252, 250),
                        render::rgba(196, 202, 216, 235),
                    )
                };
                render::fill_round_rect_color(canvas, ix, iy, iw, iw, rad, fill);
                render::stroke_round_rect(
                    canvas,
                    ix + 0.8 * s,
                    iy + 0.8 * s,
                    iw - 1.6 * s,
                    iw - 1.6 * s,
                    (rad - 0.8 * s).max(0.0),
                    border,
                    1.0 * s,
                );
                let time = format!("{:02}:{:02}", now.hour, now.minute);
                let date = clock_date_label(cfg.language, now.weekday, now.day);
                let max_w = iw - 9.0 * s;
                let mut tf = iw * 0.32;
                while tf > iw * 0.16 && r.text_width(true, tf, &time) > max_w {
                    tf *= 0.93;
                }
                let tw = r.text_width(true, tf, &time);
                let (asc, desc) = r.line_metrics(true, tf);
                let cy_t = iy + iw * 0.42;
                r.draw_text(
                    canvas,
                    true,
                    tf,
                    txt_col,
                    ix + (iw - tw) * 0.5,
                    cy_t + (asc + desc) * 0.5,
                    Align::Left,
                    &time,
                    1.0,
                );
                let mut df = (iw * 0.20).min(tf * 0.68).max(7.0 * s);
                while df > iw * 0.10 && r.text_width(true, df, &date) > max_w {
                    df *= 0.93;
                }
                let dw = r.text_width(true, df, &date);
                let (dasc, ddesc) = r.line_metrics(true, df);
                let cy_d = iy + iw * 0.76;
                r.draw_text(
                    canvas,
                    true,
                    df,
                    dim_col,
                    ix + (iw - dw) * 0.5,
                    cy_d + (dasc + ddesc) * 0.5,
                    Align::Left,
                    &date,
                    0.95,
                );
                continue;
            }

            // Plaque arrondie derrière l'icône (option, désactivée par défaut) ;
            // sa couleur est réglable dans l'onglet Style.
            if cfg.icon_plates {
                let pr = crate::config::parse_hex_color(&cfg.plate_color).unwrap_or([31, 34, 41]);
                render::soft_shadow(
                    canvas,
                    ix + 1.5 * s,
                    iy + 3.0 * s,
                    (iw - 3.0 * s).max(1.0),
                    (iw - 3.0 * s).max(1.0),
                    iw * 0.2,
                    if is_drag { 0.42 } else { 0.30 },
                    3,
                    1.5 * s,
                );
                render::fill_round_rect_color(
                    canvas,
                    ix,
                    iy,
                    iw,
                    iw,
                    iw * 0.22,
                    render::rgba(pr[0], pr[1], pr[2], if is_hover || is_drag { 245 } else { 228 }),
                );
                render::stroke_round_rect(
                    canvas,
                    ix + 0.8 * s,
                    iy + 0.8 * s,
                    iw - 1.6 * s,
                    iw - 1.6 * s,
                    iw * 0.22,
                    render::rgba(255, 255, 255, if is_hover { 70 } else { 34 }),
                    1.1 * s,
                );
            }
            render::blit_scaled(canvas, &entry.icon, ix, iy, iw, iw, 1.0, iw * 0.18);

            // Indicateur d'application en cours : aucun (défaut), rond ou barre.
            if entry.run.count > 0 && cfg.indicator_style != IndicatorStyle::None {
                let active = entry.run.active;
                let col = if active { pal.dot_active } else { pal.dot };
                match cfg.indicator_style {
                    IndicatorStyle::None => {}
                    IndicatorStyle::Dot => {
                        let dot_r = (if active { 2.2 } else { 1.75 }) * s * (0.85 + 0.15 * sc);
                        let (cx, cy) = map_point(center_a, dot_u);
                        if active {
                            let mut glow = Paint::default();
                            glow.set_color(render::with_alpha(pal.dot_active, 0.22));
                            render::fill_round_rect(
                                canvas,
                                cx - dot_r * 2.3,
                                cy - dot_r * 2.3,
                                dot_r * 4.6,
                                dot_r * 4.6,
                                dot_r * 2.3,
                                &glow,
                            );
                        }
                        let mut dot = Paint::default();
                        dot.set_color(render::with_alpha(col, 0.96));
                        render::fill_round_rect(
                            canvas,
                            cx - dot_r,
                            cy - dot_r,
                            dot_r * 2.0,
                            dot_r * 2.0,
                            dot_r,
                            &dot,
                        );
                    }
                    IndicatorStyle::Bar => {
                        let bar_len =
                            (if active { 18.0 } else { 12.0 }) * (0.85 + 0.15 * sc);
                        let bar_th = if active { 3.6 } else { 3.0 };
                        if active {
                            let gpad = 2.4;
                            let (gx, gy, gw, gh) = map_rect(
                                center_a - bar_len * 0.5 - gpad,
                                dot_u - bar_th * 0.5 - gpad,
                                bar_len + 2.0 * gpad,
                                bar_th + 2.0 * gpad,
                            );
                            let mut glow = Paint::default();
                            glow.set_color(render::with_alpha(pal.dot_active, 0.22));
                            render::fill_round_rect(
                                canvas,
                                gx,
                                gy,
                                gw,
                                gh,
                                gw.min(gh) * 0.5,
                                &glow,
                            );
                        }
                        let (bx, by, bw, bh) = map_rect(
                            center_a - bar_len * 0.5,
                            dot_u - bar_th * 0.5,
                            bar_len,
                            bar_th,
                        );
                        let mut bar = Paint::default();
                        bar.set_color(render::with_alpha(col, 0.96));
                        render::fill_round_rect(
                            canvas,
                            bx,
                            by,
                            bw,
                            bh,
                            bw.min(bh) * 0.5,
                            &bar,
                        );
                    }
                }
            }
        }

        // ---- Étiquette (tooltip) ----
        if cfg.show_labels && self.hover_t > 0.01 && !active_drag && reveal > 0.9 {
            if let Some(hi) = self.hover {
                if hi < n {
                    let name = if empty {
                        crate::util::pick(cfg.language, "Ajouter une application", "Add an application")
                            .to_string()
                    } else {
                        self.entries
                            .get(hi)
                            .map(|e| e.name.clone())
                            .unwrap_or_default()
                    };
                    if !name.is_empty() {
                        let alpha = ease_out_cubic(self.hover_t.clamp(0.0, 1.0));
                        let fs = 12.5 * s;
                        let tw = r.text_width(true, fs, &name);
                        let box_w = tw + 22.0 * s;
                        let box_h = LABEL_H * s;
                        let hover_sc = self.scales.get(hi).copied().unwrap_or(1.0);
                        let icon_top_u = u_icon_base + icon_l * hover_sc + bounce_off[hi] + PAD_TOP;
                        let anchor_u = if cfg.expand_dock { u_high } else { u_high.max(icon_top_u) };
                        let u_label = anchor_u + LABEL_GAP + (1.0 - alpha) * 3.0 - shift;
                        let (bx, by) = if !is_vert {
                            let center_px = slots[hi].center_x * s;
                            let bx = (center_px - box_w * 0.5)
                                .clamp(8.0 * s, (w_px - box_w - 8.0 * s).max(8.0 * s));
                            let by = match edge {
                                DockPosition::Top => u_label * s,
                                _ => h_px - (u_label + LABEL_H) * s,
                            };
                            (bx, by)
                        } else {
                            let center_py = slots[hi].center_x * s;
                            let box_w_l = box_w / s;
                            let bx = match edge {
                                DockPosition::Left => u_label * s,
                                _ => w_px - (u_label + box_w_l) * s,
                            };
                            let by = (center_py - box_h * 0.5)
                                .clamp(8.0 * s, (h_px - box_h - 8.0 * s).max(8.0 * s));
                            (bx, by)
                        };
                        let br = box_h * 0.42;
                        render::soft_shadow(canvas, bx, by, box_w, box_h, br, 0.34 * alpha, 4, 1.8 * s);
                        let mut bgp = Paint::default();
                        bgp.set_color(render::rgba(15, 17, 25, (234.0 * alpha) as u8));
                        render::fill_round_rect(canvas, bx, by, box_w, box_h, br, &bgp);
                        render::stroke_round_rect(
                            canvas,
                            bx + 0.5 * s,
                            by + 0.5 * s,
                            box_w - 1.0 * s,
                            box_h - 1.0 * s,
                            br,
                            render::rgba(255, 255, 255, (40.0 * alpha) as u8),
                            1.0 * s,
                        );
                        let (asc, desc) = r.line_metrics(true, fs);
                        let baseline = by + box_h * 0.5 + (asc + desc) * 0.5;
                        r.draw_text(
                            canvas,
                            true,
                            fs,
                            render::rgba(255, 255, 255, (246.0 * alpha) as u8),
                            bx + box_w * 0.5,
                            baseline,
                            Align::Center,
                            &name,
                            1.0,
                        );
                    }
                }
            }
        }

        if let Some(surface) = self.surface.as_mut() {
            if !surface.update(self.hwnd, canvas, self.win_x, self.win_y) {
                crate::util::log("UpdateLayeredWindow a échoué");
            }
        }
    }
}

#[allow(dead_code)]
pub fn compute_slots(geo: &Geometry, scales: &[f32], spacing: f32) -> Vec<Slot> {
    compute_slots_for(geo, scales, spacing, &[])
}

/// Comme `compute_slots`, avec la possibilité de séparateurs (largeur fixe `SEPARATOR_W`,
/// insensibles au zoom).
pub fn compute_slots_for(
    geo: &Geometry,
    scales: &[f32],
    spacing: f32,
    separators: &[bool],
) -> Vec<Slot> {
    let n = scales.len();
    if n == 0 {
        return Vec::new();
    }
    let widths: Vec<f32> = (0..n)
        .map(|i| {
            if separators.get(i).copied().unwrap_or(false) {
                SEPARATOR_W
            } else {
                geo.icon_size * scales[i]
            }
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + spacing * (n as f32 - 1.0);
    let mut x = (geo.across - total) * 0.5;
    let mut out = Vec::with_capacity(n);
    for w in &widths {
        out.push(Slot {
            center_x: x + w * 0.5,
            width: *w,
        });
        x += w + spacing;
    }
    out
}

/// Index de l'icône sous la position `a` (ou None si dans un espace vide).
pub fn slot_at(slots: &[Slot], a: f32, spacing: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, sl) in slots.iter().enumerate() {
        let d = (a - sl.center_x).abs();
        let reach = sl.width * 0.5 + spacing * 0.75;
        if d <= reach {
            if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((i, d));
            }
        }
    }
    best.map(|(i, _)| i)
}

/// Calcule la géométrie logique d'une fenêtre de dock.
/// `work_across_logical` = largeur (dock bas/haut) ou hauteur (dock gauche/droite)
/// de la zone de travail de l'écran ciblé, en pixels logiques.
#[allow(dead_code)]
pub fn compute_geometry(cfg: &Config, work_across_logical: f32, edge: DockPosition) -> Geometry {
    let icons = cfg.icons_global();
    compute_geometry_for(cfg, &icons, cfg.items.len(), work_across_logical, edge)
}

/// Géométrie d'un dock avec les réglages d'icônes (taille, zoom, rayon, espacement)
/// effectifs de son écran et le nombre réel d'éléments qu'il contient.
pub fn compute_geometry_for(
    cfg: &Config,
    icons: &crate::config::IconSettings,
    n_items: usize,
    work_across_logical: f32,
    edge: DockPosition,
) -> Geometry {
    let icon = icons.effective_icon_size(work_across_logical, n_items);
    let n = n_items.max(1) as f32;
    let reserve = n * icon * icons.zoom
        + (n - 1.0) * icons.spacing
        + 2.0 * PAD_X
        + 2.0 * DOCK_EDGE_MARGIN
        + 20.0;
    let across = reserve.min(work_across_logical).max(380.0);
    let zoom_extra = icon * (icons.zoom - 1.0) + BOUNCE_LIFT;
    let label_block = LABEL_GAP + LABEL_H + TOP_MARGIN;
    // Bande réservée à l'indicateur d'application en cours (aucune si style = None).
    let has_ind = cfg.indicator_style != IndicatorStyle::None;
    let band = if has_ind { IND_H } else { 0.0 };
    let inner = cfg.indicator_side == IndicatorSide::Inner;
    let (u_icon_base, u_indicator, band_before, band_after) = if !has_ind {
        (SHADOW_BOTTOM + PAD_BOTTOM, SHADOW_BOTTOM + PAD_BOTTOM, 0.0, 0.0)
    } else if inner {
        // De l'autre côté des icônes : au-dessus pour un dock en bas (sous les icônes
        // pour un dock en haut, etc.).
        let base = SHADOW_BOTTOM + PAD_BOTTOM;
        (base, base + icon + band * 0.5, 0.0, band)
    } else {
        // Côté bord de l'écran : bande entre le bord et les icônes.
        let base = SHADOW_BOTTOM + PAD_BOTTOM + band;
        (base, SHADOW_BOTTOM + PAD_BOTTOM + band * 0.5, band, 0.0)
    };
    let depth = SHADOW_BOTTOM
        + PAD_BOTTOM
        + band_before
        + icon
        + band_after
        + PAD_TOP
        + zoom_extra
        + label_block;
    Geometry {
        across,
        depth,
        icon_size: icon,
        u_icon_base,
        u_indicator,
        indicator_inner: has_ind && inner,
        indicator_band: band,
        spacing: icons.spacing,
        zoom: icons.zoom,
        zoom_radius: icons.zoom_radius,
        edge,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn geo(icon: f32, _n: usize) -> Geometry {
        Geometry {
            across: 600.0,
            depth: 200.0,
            icon_size: icon,
            u_icon_base: SHADOW_BOTTOM + PAD_BOTTOM + IND_H,
            u_indicator: SHADOW_BOTTOM + PAD_BOTTOM + IND_H * 0.5,
            indicator_inner: false,
            indicator_band: IND_H,
            spacing: 10.0,
            zoom: 1.85,
            zoom_radius: 2.5,
            edge: DockPosition::Bottom,
        }
    }

    #[test]
    fn slots_are_centered_and_contiguous() {
        let g = geo(50.0, 4);
        let slots = compute_slots(&g, &[1.0, 1.0, 1.0, 1.0], 10.0);
        assert_eq!(slots.len(), 4);
        // total = 4*50 + 3*10 = 230 -> départ à (600-230)/2 = 185
        assert!((slots[0].center_x - 210.0).abs() < 0.01);
        assert!((slots[3].center_x - 390.0).abs() < 0.01);
        assert!((slots[1].center_x - slots[0].center_x - 60.0).abs() < 0.01);
        assert!(((slots[0].center_x + slots[3].center_x) * 0.5 - g.across * 0.5).abs() < 0.01);
    }

    #[test]
    fn slot_at_finds_icons_and_ignores_empty_space() {
        let g = geo(50.0, 3);
        let slots = compute_slots(&g, &[1.0, 1.0, 1.0], 10.0);
        assert_eq!(slot_at(&slots, slots[0].center_x, 10.0), Some(0));
        assert_eq!(slot_at(&slots, slots[1].center_x + 5.0, 10.0), Some(1));
        assert_eq!(slot_at(&slots, slots[2].center_x - 5.0, 10.0), Some(2));
        assert_eq!(slot_at(&slots, 0.0, 10.0), None);
        assert_eq!(slot_at(&slots, 900.0, 10.0), None);
    }

    #[test]
    fn auto_hide_slides_out_after_deadline() {
        let mut cfg = Config::default();
        cfg.auto_hide = true;
        let g = geo(54.0, 3);
        let mut dock = Dock::new();
        dock.geo = g;
        dock.scales = vec![1.0, 1.0, 1.0];
        dock.inside = false;
        dock.reveal = 1.0;
        let now = Instant::now();
        let mut animating = false;
        for _ in 0..10 {
            animating |= dock.animate(&cfg, 0.016, now, None, false);
        }
        assert!(dock.hide_at.is_some());
        let later = now + Duration::from_millis(900);
        for _ in 0..60 {
            animating |= dock.animate(&cfg, 0.016, later, None, false);
            if !animating {
                break;
            }
        }
        assert!(dock.reveal < 0.02, "reveal = {}", dock.reveal);
    }

    #[test]
    fn hold_open_prevents_auto_hide() {
        let mut cfg = Config::default();
        cfg.auto_hide = true;
        let mut dock = Dock::new();
        dock.geo = geo(54.0, 1);
        dock.scales = vec![1.0];
        dock.reveal = 0.0;
        let now = Instant::now();
        let later = now + Duration::from_secs(2);
        for _ in 0..30 {
            dock.animate(&cfg, 0.016, later, None, true);
        }
        assert!(dock.reveal > 0.98);
    }

    #[test]
    fn geometry_grows_with_zoom_and_icon_size() {
        let mut cfg = Config::default();
        cfg.items = vec![crate::config::DockItem::new("a.exe", None)];
        let g1 = compute_geometry(&cfg, 1400.0, DockPosition::Bottom);
        cfg.zoom = 2.4;
        let g2 = compute_geometry(&cfg, 1400.0, DockPosition::Bottom);
        assert!(g2.depth > g1.depth);
        assert!(g1.across >= 380.0);
    }

    #[test]
    fn zero_margin_means_flush_to_edge() {
        // La réserve côté bord est nulle : le fond du dock touche le bord de la fenêtre,
        // elle-même posée sur le bord de la zone de travail quand la marge vaut 0.
        let cfg = Config::default();
        let g = compute_geometry(&cfg, 1400.0, DockPosition::Bottom);
        assert_eq!(SHADOW_BOTTOM, 0.0);
        // Par défaut (indicateur « aucun »), aucune bande d'indicateur n'est réservée.
        assert_eq!(cfg.indicator_style, IndicatorStyle::None);
        assert_eq!(g.u_icon_base, PAD_BOTTOM);
        assert_eq!(g.indicator_band, 0.0);
        // profondeur = bas d'icône + icône + marge haute + place zoom/rebond + étiquette
        let expected = PAD_BOTTOM
            + g.icon_size
            + PAD_TOP
            + g.icon_size * (cfg.zoom - 1.0)
            + BOUNCE_LIFT
            + LABEL_GAP
            + LABEL_H
            + TOP_MARGIN;
        assert!((g.depth - expected).abs() < 0.01, "depth={} attendu={}", g.depth, expected);
    }

    #[test]
    fn indicator_geometry_follows_style_and_side() {
        let make = |style: IndicatorStyle, side: IndicatorSide| {
            let mut cfg = Config::default();
            cfg.indicator_style = style;
            cfg.indicator_side = side;
            (cfg.clone(), compute_geometry(&cfg, 1400.0, DockPosition::Top))
        };
        // Aucun indicateur : pas de bande, icônes contre le bord (padding).
        let (_, g_none) = make(IndicatorStyle::None, IndicatorSide::Inner);
        assert_eq!(g_none.indicator_band, 0.0);
        assert_eq!(g_none.u_icon_base, PAD_BOTTOM);
        // Côté intérieur (défaut) : bande APRÈS les icônes (au-dessus pour un dock en bas,
        // donc sous les icônes pour un dock en haut).
        let (_, g_inner) = make(IndicatorStyle::Dot, IndicatorSide::Inner);
        assert!(g_inner.indicator_inner);
        assert_eq!(g_inner.indicator_band, IND_H);
        assert_eq!(g_inner.u_icon_base, PAD_BOTTOM);
        assert!((g_inner.u_indicator - (PAD_BOTTOM + g_inner.icon_size + IND_H * 0.5)).abs() < 0.01);
        // Côté bord : bande AVANT les icônes (entre le bord et les icônes).
        let (_, g_edge) = make(IndicatorStyle::Bar, IndicatorSide::Edge);
        assert!(!g_edge.indicator_inner);
        assert_eq!(g_edge.u_icon_base, PAD_BOTTOM + IND_H);
        assert!((g_edge.u_indicator - (PAD_BOTTOM + IND_H * 0.5)).abs() < 0.01);
        // Même profondeur totale pour les deux côtés ; plus grand qu'avec « aucun ».
        assert!((g_inner.depth - g_edge.depth).abs() < 0.01);
        assert!(g_inner.depth > g_none.depth + IND_H - 0.01);
    }

    #[test]
    fn cursor_conversion_for_the_four_edges() {
        let mut dock = Dock::new();
        dock.geo = Geometry {
            across: 600.0,
            depth: 200.0,
            icon_size: 54.0,
            u_icon_base: SHADOW_BOTTOM + PAD_BOTTOM,
            u_indicator: SHADOW_BOTTOM + PAD_BOTTOM + 30.0,
            indicator_inner: true,
            indicator_band: IND_H,
            spacing: 10.0,
            zoom: 1.85,
            zoom_radius: 2.5,
            edge: DockPosition::Bottom,
        };
        // Bas : u compte depuis le bas de la fenêtre
        assert_eq!(dock.to_au(100.0, 190.0), (100.0, 10.0));
        dock.geo.edge = DockPosition::Top;
        assert_eq!(dock.to_au(100.0, 10.0), (100.0, 10.0));
        // Gauche / droite : a = y (le long du bord), u = profondeur horizontale
        dock.geo.edge = DockPosition::Left;
        assert_eq!(dock.to_au(10.0, 100.0), (100.0, 10.0));
        dock.geo.edge = DockPosition::Right;
        assert_eq!(dock.to_au(190.0, 100.0), (100.0, 10.0));
    }

    #[test]
    fn vertical_dock_layout_stacks_along_y() {
        // En géométrie verticale, `across` représente la hauteur de la fenêtre ;
        // les emplacements sont centrés sur cette hauteur.
        let g = Geometry {
            across: 800.0,
            depth: 200.0,
            icon_size: 50.0,
            u_icon_base: 17.0,
            u_indicator: 64.0,
            indicator_inner: true,
            indicator_band: IND_H,
            spacing: 10.0,
            zoom: 1.85,
            zoom_radius: 2.5,
            edge: DockPosition::Left,
        };
        let slots = compute_slots(&g, &[1.0, 1.0, 1.0, 1.0], 10.0);
        assert!((slots[0].center_x - 310.0).abs() < 0.01);
        assert!((slots[3].center_x - 490.0).abs() < 0.01);
    }

    #[test]
    fn geometry_uses_scoped_icons_and_actual_item_count() {
        let mut cfg = Config::default();
        cfg.items = vec![
            crate::config::DockItem::new("a.exe", None),
            crate::config::DockItem::new("b.exe", None),
        ];
        let d1 = r"\\.\DISPLAY1".to_string();
        let d2 = r"\\.\DISPLAY2".to_string();
        cfg.enable_independent_icons(&[d1.clone(), d2.clone()]);
        cfg.set_icons_scoped(
            &d2,
            crate::config::IconSettings {
                icon_size: 90.0,
                zoom: 2.4,
                zoom_radius: 3.5,
                spacing: 30.0,
            },
        );
        let i1 = cfg.icons_scoped(&d1);
        let i2 = cfg.icons_scoped(&d2);
        let g1 = compute_geometry_for(&cfg, &i1, 2, 1920.0, DockPosition::Bottom);
        let g2 = compute_geometry_for(&cfg, &i2, 2, 1920.0, DockPosition::Bottom);
        assert_eq!(g1.spacing, i1.spacing);
        assert_eq!(g1.zoom, i1.zoom);
        assert_eq!(g1.zoom_radius, i1.zoom_radius);
        assert_eq!(g2.spacing, 30.0);
        assert_eq!(g2.zoom, 2.4);
        assert_eq!(g2.zoom_radius, 3.5);
        assert!(g2.icon_size > g1.icon_size);
        assert!(g2.depth > g1.depth);
        assert!(g2.across > g1.across);
        // Le nombre réel d'éléments du dock de l'écran compte (pas la liste globale).
        let g_few = compute_geometry_for(&cfg, &i1, 2, 1920.0, DockPosition::Bottom);
        let g_many = compute_geometry_for(&cfg, &i1, 12, 1920.0, DockPosition::Bottom);
        assert!(g_many.across > g_few.across);
        // Le dock s'adapte à un écran étroit avec les réglages de son écran.
        let g_narrow = compute_geometry_for(&cfg, &i2, 2, 240.0, DockPosition::Bottom);
        assert!(g_narrow.icon_size < i2.icon_size);
        assert!(g_narrow.across <= 380.0 + 0.01);
    }

    #[test]
    fn full_hide_removes_edge_reveal_but_keeps_visible_dock_interactive() {
        let mut cfg = Config::default();
        cfg.auto_hide = true;
        let mut dock = Dock::new();
        dock.geo = geo(54.0, 1);
        dock.dock_rect = (0.0, 0.0, dock.geo.across, dock.geo.depth);
        let ha = dock.geo.across * 0.5 - HANDLE_W * 0.5;
        dock.handle_rect = (ha, 1.2, HANDLE_W, HANDLE_H);
        let d = dock.geo.depth;
        // Zone de la poignée (u = 6) au bord bas.
        let (hx, hy) = (ha + HANDLE_W * 0.5, d - 6.0);
        // Auto-hide normal : la poignée révèle le dock même caché.
        dock.reveal = 0.0;
        assert!(dock.is_interactive_at(&cfg, hx, hy));
        // Masquage complet : plus aucune zone de révélation au bord.
        cfg.auto_hide_full = true;
        assert!(!dock.is_interactive_at(&cfg, hx, hy));
        assert!(!dock.is_interactive_at(&cfg, dock.geo.across * 0.5, d * 0.5));
        // Une fois affiché (raccourci clavier), le dock reste interactif.
        dock.reveal = 1.0;
        assert!(dock.is_interactive_at(&cfg, dock.geo.across * 0.5, d * 0.5));
        // Hors du dock : non interactif.
        assert!(!dock.is_interactive_at(&cfg, dock.geo.across * 0.5, -40.0));
        // Sans masquage automatique, la poignée n'existe pas mais le dock est interactif.
        cfg.auto_hide = false;
        dock.reveal = 1.0;
        assert!(dock.is_interactive_at(&cfg, dock.geo.across * 0.5, d * 0.5));
    }

    #[test]
    fn hotkey_revealed_dock_stays_until_visited_then_auto_hides() {
        let mut cfg = Config::default();
        cfg.auto_hide = true;
        cfg.auto_hide_full = true;
        cfg.auto_hide_delay_ms = 500;
        let mut dock = Dock::new();
        dock.geo = geo(54.0, 1);
        dock.reveal = 0.0;
        // Révélé par le raccourci clavier (comme `toggle_full_hide_docks`) : reste affiché
        // même sans curseur dessus.
        dock.hotkey_revealed = true;
        dock.hide_at = None;
        let t0 = Instant::now();
        for step in 0..80 {
            dock.animate(&cfg, 0.05, t0 + Duration::from_millis(step * 50), None, false);
        }
        assert!(dock.reveal > 0.99, "reveal={}", dock.reveal);
        assert!(dock.hide_at.is_none());
        // Le curseur l'a survolé puis a quitté : le délai d'auto-masquage s'applique à nouveau.
        dock.hotkey_revealed = false;
        let t1 = t0 + Duration::from_secs(10);
        dock.animate(&cfg, 0.05, t1, None, false);
        let deadline = dock.hide_at.expect("compte à rebours relancé");
        assert!(deadline >= t1 + Duration::from_millis(400));
        for step in 0..40 {
            dock.animate(&cfg, 0.05, deadline + Duration::from_millis(step * 50), None, false);
        }
        assert!(dock.reveal < 0.01, "reveal={}", dock.reveal);
    }
}
