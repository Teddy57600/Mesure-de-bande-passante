//! Image hors écran : section DIB 32 bits dans un contexte mémoire, dessinée par GDI+.

use crate::gdip;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP,
    HDC, HGDIOBJ, SRCCOPY, SelectObject,
};
/// Image de la fenêtre : section DIB 32 bits dans un contexte mémoire.
pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pub pixels: *mut u8,
    pub width: i32,
    pub height: i32,
}

impl Surface {
    pub fn new(width: i32, height: i32) -> Option<Surface> {
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // Hauteur négative : première ligne en haut.
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut pixels = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let previous = SelectObject(dc, bitmap.into());
            Some(Surface { dc, bitmap, previous, pixels: pixels as *mut u8, width, height })
        }
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.pixels, self.width as usize * self.height as usize * 4) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Surface {
    /// Dessine avec GDI+, en pixels logiques mis à l'échelle de l'écran.
    pub fn paint(&mut self, scale: f32, draw: impl FnOnce(&gdip::Graphics)) -> bool {
        let Some(bitmap) = (unsafe { gdip::Bitmap::over_pixels(self.width, self.height, self.pixels) }) else { return false };
        let Some(graphics) = gdip::Graphics::on(&bitmap) else { return false };
        graphics.scale(scale);
        draw(&graphics);
        true
    }

    /// Recopie l'image dans un contexte d'affichage.
    pub fn blit(&self, target: HDC, x: i32, y: i32) {
        unsafe {
            let _ = BitBlt(target, x, y, self.width, self.height, Some(self.dc), 0, 0, SRCCOPY);
        }
    }

    /// Rend l'image entièrement opaque (une copie d'écran GDI laisse l'alpha à zéro).
    pub fn make_opaque(&mut self) {
        for pixel in self.bytes().chunks_exact_mut(4) {
            pixel[3] = 255;
        }
    }

    pub fn save_png(&self, path: &std::path::Path) -> bool {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        unsafe { gdip::Bitmap::over_pixels(self.width, self.height, self.pixels) }.is_some_and(|bitmap| bitmap.save_png(path))
    }
}