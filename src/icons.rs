//! Chargement des icônes : fichiers image, icônes shell (JUMBO 256 px), HICON -> Pixmap.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

use tiny_skia::{IntSize, Pixmap};
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Controls::IImageList;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::util::wide;

/// Convertit un buffer RGBA (alpha droit) en Pixmap tiny-skia (alpha prémultiplié).
pub fn pixmap_from_straight_rgba(width: u32, height: u32, mut data: Vec<u8>) -> Option<Pixmap> {
    if width == 0 || height == 0 || data.len() < (width * height * 4) as usize {
        return None;
    }
    data.truncate((width * height * 4) as usize);
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u32;
        px[0] = (px[0] as u32 * a / 255) as u8;
        px[1] = (px[1] as u32 * a / 255) as u8;
        px[2] = (px[2] as u32 * a / 255) as u8;
    }
    Pixmap::from_vec(data, IntSize::from_wh(width, height)?)
}

/// Charge png / ico / jpeg / bmp / webp depuis le disque.
pub fn load_image_file(path: &str) -> Option<Pixmap> {
    let img = image::open(path).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    pixmap_from_straight_rgba(w, h, rgba.into_raw())
}

/// Convertit un HICON en Pixmap (rendu dans un DIB 32 bits via DrawIconEx).
/// Le résultat de DrawIconEx sur un DIB transparent est déjà prémultiplié.
pub unsafe fn hicon_to_pixmap(hicon: HICON) -> Option<Pixmap> {
    if hicon.0.is_null() {
        return None;
    }
    let mut info = ICONINFO::default();
    if GetIconInfo(hicon, &mut info).is_err() {
        return None;
    }
    let mut bmp = BITMAP::default();
    let mut w = 0i32;
    let mut h = 0i32;
    if !info.hbmColor.0.is_null() {
        let got = GetObjectW(
            HGDIOBJ(info.hbmColor.0),
            size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut c_void),
        );
        if got != 0 {
            w = bmp.bmWidth;
            h = bmp.bmHeight;
        }
    }
    if w <= 0 || h <= 0 {
        // Icône monochrome ou info incomplète : taille par défaut.
        w = 48;
        h = 48;
    }

    let result = (|| -> Option<Pixmap> {
        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;
        let mut bits: *mut c_void = ptr::null_mut();
        let hbmp = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) => b,
            Err(_) => {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return None;
            }
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return None;
        }
        let old = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
        let byte_len = (w as usize) * (h as usize) * 4;
        ptr::write_bytes(bits as *mut u8, 0, byte_len);
        let drawn = DrawIconEx(mem_dc, 0, 0, hicon, w, h, 0, None, DI_NORMAL).is_ok();
        let mut out = vec![0u8; byte_len];
        if drawn {
            let slice = std::slice::from_raw_parts(bits as *const u8, byte_len);
            // BGRA (prémultiplié) -> RGBA (prémultiplié)
            for i in (0..byte_len).step_by(4) {
                out[i] = slice[i + 2];
                out[i + 1] = slice[i + 1];
                out[i + 2] = slice[i];
                out[i + 3] = slice[i + 3];
            }
        }
        SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        if !drawn {
            return None;
        }
        // Sécurité : tiny-skia attend des composantes <= alpha.
        for px in out.chunks_exact_mut(4) {
            let a = px[3];
            for c in 0..3 {
                if px[c] > a {
                    px[c] = a;
                }
            }
        }
        Pixmap::from_vec(out, IntSize::from_wh(w as u32, h as u32)?)
    })();

    if !info.hbmColor.0.is_null() {
        let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
    }
    if !info.hbmMask.0.is_null() {
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
    }
    result
}

/// Icône "shell" haute résolution (liste JUMBO 256 px) pour un chemin quelconque
/// (exe, .lnk, dossier, .url, lecteur...).
pub fn shell_icon(path: &str) -> Option<Pixmap> {
    unsafe {
        let wpath = wide(path);
        let mut sfi = SHFILEINFOW::default();
        let res = SHGetFileInfoW(
            PCWSTR(wpath.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut sfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX,
        );
        if res == 0 || sfi.iIcon < 0 {
            return None;
        }
        let list: IImageList = match SHGetImageList(SHIL_JUMBO as i32) {
            Ok(l) => l,
            Err(_) => return None,
        };
        if let Ok(hicon) = list.GetIcon(sfi.iIcon, 1 /* ILD_TRANSPARENT */) {
            let pix = hicon_to_pixmap(hicon);
            let _ = DestroyIcon(hicon);
            if pix.is_some() {
                return pix;
            }
        }
        // Repli : icône 48 px
        if let Ok(list) = SHGetImageList::<IImageList>(SHIL_EXTRALARGE as i32) {
            if let Ok(hicon) = list.GetIcon(sfi.iIcon, 1) {
                let pix = hicon_to_pixmap(hicon);
                let _ = DestroyIcon(hicon);
                return pix;
            }
        }
        None
    }
}

/// Convertit un HBITMAP 32 bits (souvent avec alpha prémultiplié) en Pixmap tiny-skia.
unsafe fn pixmap_from_hbitmap(hbmp: HBITMAP) -> Option<Pixmap> {
    if hbmp.0.is_null() {
        return None;
    }
    let mut bm = BITMAP::default();
    let got = GetObjectW(
        HGDIOBJ(hbmp.0),
        size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut _ as *mut c_void),
    );
    if got == 0 {
        return None;
    }
    let w = bm.bmWidth;
    let h = bm.bmHeight.abs();
    if w <= 0 || h <= 0 || w > 1024 || h > 1024 {
        return None;
    }
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let hdc = GetDC(None);
    let lines = GetDIBits(
        hdc,
        hbmp,
        0,
        h as u32,
        Some(buf.as_mut_ptr() as *mut c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, hdc);
    if lines == 0 {
        return None;
    }
    let has_alpha = buf.chunks_exact(4).any(|px| px[3] != 0);
    for px in buf.chunks_exact_mut(4) {
        px.swap(0, 2);
        if !has_alpha {
            px[3] = 255;
        }
        let a = px[3];
        for c in 0..3 {
            if px[c] > a {
                px[c] = a;
            }
        }
    }
    Pixmap::from_vec(buf, IntSize::from_wh(w as u32, h as u32)?)
}

unsafe fn icon_from_shell_item(item: &IShellItem) -> Option<Pixmap> {
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let hbmp = factory
        .GetImage(
            SIZE { cx: 256, cy: 256 },
            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
        )
        .ok()?;
    let pix = pixmap_from_hbitmap(hbmp);
    let _ = DeleteObject(HGDIOBJ(hbmp.0));
    pix
}

/// Icône 256 px d'un élément shell par son nom analysable : chemin de fichier / dossier,
/// dossier virtuel (`shell:RecycleBinFolder`), application du Store (`shell:AppsFolder\…`).
pub fn shell_item_icon(path: &str) -> Option<Pixmap> {
    let wp = wide(path);
    unsafe {
        let item =
            SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wp.as_ptr()), None).ok()?;
        icon_from_shell_item(&item)
    }
}

/// Icône haute résolution (256 px) d'une application du Microsoft Store / UWP à partir de
/// son AppUserModelID (dossier virtuel `shell:AppsFolder`).
pub fn store_app_icon(aumid: &str) -> Option<Pixmap> {
    let shell_path = format!("shell:AppsFolder\\{aumid}");
    let wp = wide(&shell_path);
    unsafe {
        if let Ok(item) =
            SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wp.as_ptr()), None)
        {
            if let Some(p) = icon_from_shell_item(&item) {
                return Some(p);
            }
        }
        if let Some(item) = crate::platform::find_store_item(aumid) {
            if let Some(p) = icon_from_shell_item(&item) {
                return Some(p);
            }
        }
    }
    if let Some(p) = shell_icon(&shell_path) {
        return Some(p);
    }
    None
}

/// Icône haute résolution « propre » (sans badge de raccourci) depuis un exe / dll / ico.
/// SHGetFileInfo renvoie en effet les exécutables avec la flèche de raccourci sur Windows 11 ;
/// on passe donc par l'extraction directe des ressources d'icône.
pub fn file_icon_clean(path: &str, icon_index: i32) -> Option<Pixmap> {
    unsafe {
        let wpath = wide(path);
        let mut large = HICON::default();
        let hr = SHDefExtractIconW(
            PCWSTR(wpath.as_ptr()),
            icon_index,
            0,
            Some(&mut large),
            None,
            256,
        );
        if hr.is_ok() && !large.0.is_null() {
            let pix = hicon_to_pixmap(large);
            let _ = DestroyIcon(large);
            if pix.is_some() {
                return pix;
            }
        }
        let mut big = HICON::default();
        let n = ExtractIconExW(PCWSTR(wpath.as_ptr()), icon_index, Some(&mut big), None, 1);
        if n > 0 && !big.0.is_null() {
            let pix = hicon_to_pixmap(big);
            let _ = DestroyIcon(big);
            return pix;
        }
        None
    }
}

/// Force le chargement du module shell32/comctl32 utilisés par les icônes.
pub fn warmup() {
    unsafe {
        let mut sfi = SHFILEINFOW::default();
        let w = wide("C:\\Windows");
        let _ = SHGetFileInfoW(
            PCWSTR(w.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut sfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX,
        );
        let _: Result<IImageList, _> = SHGetImageList(SHIL_JUMBO as i32);
    }
}

/// Outil de diagnostic : exporte les icônes de quelques exécutifs via plusieurs méthodes.
pub fn debug_dump(dir: &str) {
    let _ = std::fs::create_dir_all(dir);
    let com = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED
                | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE,
        )
    }
    .is_ok();
    let mut paths = vec![
        r"C:\Windows\System32\cmd.exe".to_string(),
        r"C:\Windows\System32\notepad.exe".to_string(),
        r"C:\Windows\explorer.exe".to_string(),
        r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".to_string(),
        r"C:\Windows".to_string(),
        r"shell:RecycleBinFolder".to_string(),
    ];
    if let Some(up) = std::env::var_os("USERPROFILE") {
        let p = std::path::PathBuf::from(up);
        for d in ["Documents", "Downloads", "Pictures", "Desktop"] {
            paths.push(p.join(d).to_string_lossy().to_string());
        }
    }
    unsafe {
        let list: Option<IImageList> = SHGetImageList(SHIL_JUMBO as i32).ok();
        for (k, p) in paths.iter().enumerate() {
            if let Some(pix) = shell_item_icon(p) {
                let _ = pix.save_png(format!("{dir}\\item_{k}.png"));
            }
            if !std::path::Path::new(p).exists() {
                continue;
            }
            if let Some(pix) = shell_icon(p) {
                let _ = pix.save_png(format!("{dir}\\jumbo_{k}.png"));
            }
            if let Some(pix) = file_icon_clean(p, 0) {
                let _ = pix.save_png(format!("{dir}\\clean_{k}.png"));
            }
            let w = wide(p);
            let mut sfi = SHFILEINFOW::default();
            let res = SHGetFileInfoW(
                PCWSTR(w.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut sfi),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_SYSICONINDEX,
            );
            eprintln!("{p}: iIcon={} ret={res}", sfi.iIcon);
            if let Some(list) = &list {
                if let Ok(h) = list.GetIcon(sfi.iIcon, 1) {
                    if let Some(pix) = hicon_to_pixmap(h) {
                        let _ = pix.save_png(format!("{dir}\\jumbolist_{k}.png"));
                    }
                    let _ = DestroyIcon(h);
                }
            }
            let mut sfi2 = SHFILEINFOW::default();
            let res2 = SHGetFileInfoW(
                PCWSTR(w.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut sfi2),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            eprintln!("  large: res2={res2}");
            if res2 != 0 {
                if let Some(pix) = hicon_to_pixmap(sfi2.hIcon) {
                    let _ = pix.save_png(format!("{dir}\\large_{k}.png"));
                }
                let _ = DestroyIcon(sfi2.hIcon);
            }
            let mut big = HICON::default();
            let n = ExtractIconExW(PCWSTR(w.as_ptr()), 0, Some(&mut big), None, 1);
            eprintln!("  extract: n={n}");
            if n > 0 && !big.0.is_null() {
                if let Some(pix) = hicon_to_pixmap(big) {
                    let _ = pix.save_png(format!("{dir}\\extract_{k}.png"));
                }
                let _ = DestroyIcon(big);
            }
        }
    }
    if com {
        unsafe {
            windows::Win32::System::Com::CoUninitialize();
        }
    }
}



