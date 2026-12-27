//! Surface layered : DIB 32 bits persistant + UpdateLayeredWindow.
//! La transparence par pixel est gérée par Windows (les zones alpha=0 sont cliquables à travers).

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

use tiny_skia::Pixmap;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

pub struct LayeredSurface {
    pub width: i32,
    pub height: i32,
    mem_dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
}

impl LayeredSurface {
    pub fn new(width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        unsafe {
            let mem_dc = CreateCompatibleDC(None);
            if mem_dc.0.is_null() {
                return None;
            }
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = width;
            bmi.bmiHeader.biHeight = -height; // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;
            let mut bits: *mut c_void = ptr::null_mut();
            let bitmap = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) => b,
                Err(_) => {
                    let _ = DeleteDC(mem_dc);
                    return None;
                }
            };
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                let _ = DeleteDC(mem_dc);
                return None;
            }
            let old = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
            Some(Self {
                width,
                height,
                mem_dc,
                bitmap,
                old,
                bits: bits as *mut u8,
            })
        }
    }

    /// Copie le pixmap (RGBA prémultiplié) dans le DIB (BGRA prémultiplié) et pousse la fenêtre.
    pub fn update(&mut self, hwnd: HWND, pix: &Pixmap, x: i32, y: i32) -> bool {
        if pix.width() as i32 != self.width || pix.height() as i32 != self.height {
            return false;
        }
        let src = pix.data();
        let len = (self.width as usize) * (self.height as usize) * 4;
        if src.len() < len {
            return false;
        }
        unsafe {
            let dst = std::slice::from_raw_parts_mut(self.bits, len);
            for i in (0..len).step_by(4) {
                dst[i] = src[i + 2];
                dst[i + 1] = src[i + 1];
                dst[i + 2] = src[i];
                dst[i + 3] = src[i + 3];
            }
            let dst_pt = POINT { x, y };
            let size = SIZE {
                cx: self.width,
                cy: self.height,
            };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let screen_dc = GetDC(None);
            let ok = UpdateLayeredWindow(
                hwnd,
                screen_dc,
                Some(&dst_pt),
                Some(&size),
                self.mem_dc,
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .is_ok();
            ReleaseDC(None, screen_dc);
            ok
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.mem_dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

