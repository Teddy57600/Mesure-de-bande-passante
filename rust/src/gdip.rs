//! Enveloppe minimale autour de GDI+ (API « plate » de gdiplus.dll) : seuls les appels
//! dont le widget a besoin, avec libération automatique des objets.

use std::ptr::null_mut;
use windows::Win32::Graphics::GdiPlus::*;
use windows::core::{GUID, PCWSTR};

pub use windows::Win32::Graphics::GdiPlus::{PointF, RectF};

pub const STYLE_BOLD: i32 = 1;
pub const STYLE_REGULAR: i32 = 0;

pub const DASH_SOLID: i32 = 0;
pub const DASH_DASH: i32 = 1;
pub const DASH_DOT: i32 = 2;

pub const ALIGN_NEAR: i32 = 0;
pub const ALIGN_CENTER: i32 = 1;
pub const ALIGN_FAR: i32 = 2;

/// Format 32 bits avec alpha prémultiplié, celui qu'attend une fenêtre à transparence par pixel.
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;

pub fn rect(x: f32, y: f32, width: f32, height: f32) -> RectF {
    RectF { X: x, Y: y, Width: width, Height: height }
}

pub fn point(x: f32, y: f32) -> PointF {
    PointF { X: x, Y: y }
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Démarre GDI+ pour la durée de vie du jeton.
pub struct Session(usize);

impl Session {
    pub fn start() -> Option<Session> {
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        let mut token = 0usize;
        (unsafe { GdiplusStartup(&mut token, &input, null_mut()) } == Ok).then_some(Session(token))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) };
    }
}

/// Image posée sur une mémoire fournie par l'appelant (les pixels d'une section DIB).
pub struct Bitmap(*mut GpBitmap);

impl Bitmap {
    /// # Safety
    /// `pixels` doit rester valide, avec `width * height * 4` octets, tant que l'image existe.
    pub unsafe fn over_pixels(width: i32, height: i32, pixels: *mut u8) -> Option<Bitmap> {
        let mut bitmap = null_mut();
        let status = unsafe { GdipCreateBitmapFromScan0(width, height, width * 4, PIXEL_FORMAT_32BPP_PARGB, Some(pixels), &mut bitmap) };
        (status == Ok && !bitmap.is_null()).then_some(Bitmap(bitmap))
    }

    pub fn save_png(&self, path: &std::path::Path) -> bool {
        // Identifiant de l'encodeur PNG intégré à GDI+.
        const PNG_ENCODER: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        let name = wide(&path.to_string_lossy());
        unsafe { GdipSaveImageToFile(self.0 as *mut GpImage, PCWSTR(name.as_ptr()), &PNG_ENCODER, std::ptr::null()) == Ok }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe { GdipDisposeImage(self.0 as *mut GpImage) };
    }
}

pub struct Font {
    font: *mut GpFont,
    family: *mut GpFontFamily,
}

impl Font {
    /// Taille en pixels logiques. Une police absente est remplacée par Segoe UI ; un style
    /// de graisse indisponible est abandonné en gardant souligné et barré, comme en C#.
    pub fn new(family_name: &str, size: f32, style: i32, fallback_style: i32) -> Font {
        Self::create(family_name, size, style).or_else(|| Self::create("Segoe UI", size, fallback_style)).unwrap_or(Font {
            font: null_mut(),
            family: null_mut(),
        })
    }

    fn create(family_name: &str, size: f32, style: i32) -> Option<Font> {
        let name = wide(family_name);
        let mut family = null_mut();
        if unsafe { GdipCreateFontFamilyFromName(PCWSTR(name.as_ptr()), null_mut(), &mut family) } != Ok || family.is_null() {
            return None;
        }
        let mut available = windows::core::BOOL(0);
        unsafe { GdipIsStyleAvailable(family, style & 3, &mut available) };
        let style = if available.as_bool() { style } else { style & 12 };
        let mut font = null_mut();
        if unsafe { GdipCreateFont(family, size, style, UnitPixel, &mut font) } != Ok || font.is_null() {
            unsafe { GdipDeleteFontFamily(family) };
            return None;
        }
        Some(Font { font, family })
    }

    /// Hauteur de ligne à 96 ppp : la surface de dessin met elle-même ces pixels logiques à l'échelle.
    pub fn height(&self) -> f32 {
        let mut height = 0.0;
        unsafe { GdipGetFontHeightGivenDPI(self.font, 96.0, &mut height) };
        height
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            if !self.font.is_null() {
                GdipDeleteFont(self.font);
            }
            if !self.family.is_null() {
                GdipDeleteFontFamily(self.family);
            }
        }
    }
}

pub struct Format(*mut GpStringFormat);

impl Format {
    /// Format ordinaire de .NET (`new StringFormat()`).
    pub fn new() -> Format {
        let mut format = null_mut();
        unsafe { GdipCreateStringFormat(0, 0, &mut format) };
        Format(format)
    }

    /// Format typographique : sans marge autour du texte, pour des mesures exactes.
    pub fn typographic() -> Format {
        let (mut generic, mut format) = (null_mut(), null_mut());
        unsafe {
            GdipStringFormatGetGenericTypographic(&mut generic);
            GdipCloneStringFormat(generic, &mut format);
        }
        Format(format)
    }

    pub fn align(self, horizontal: i32, vertical: i32) -> Format {
        unsafe {
            GdipSetStringFormatAlign(self.0, StringAlignment(horizontal));
            GdipSetStringFormatLineAlign(self.0, StringAlignment(vertical));
        }
        self
    }

    /// Une seule ligne, coupée par « … » si elle dépasse.
    pub fn single_line_ellipsis(self) -> Format {
        unsafe {
            GdipSetStringFormatTrimming(self.0, StringTrimmingEllipsisCharacter);
            GdipSetStringFormatFlags(self.0, StringFormatFlagsNoWrap.0);
        }
        self
    }

    /// Une seule ligne dont les espaces de fin comptent dans la mesure.
    pub fn single_line_with_trailing_spaces(self) -> Format {
        unsafe { GdipSetStringFormatFlags(self.0, StringFormatFlagsNoWrap.0 | StringFormatFlagsMeasureTrailingSpaces.0) };
        self
    }
}

impl Drop for Format {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { GdipDeleteStringFormat(self.0) };
        }
    }
}

pub struct Pen(*mut GpPen);

impl Pen {
    pub fn new(argb: u32, width: f32) -> Pen {
        let mut pen = null_mut();
        unsafe { GdipCreatePen1(argb, width, UnitWorld, &mut pen) };
        Pen(pen)
    }

    pub fn dash(self, style: i32) -> Pen {
        unsafe { GdipSetPenDashStyle(self.0, DashStyle(style)) };
        self
    }

    pub fn dash_pattern(self, pattern: &[f32]) -> Pen {
        unsafe { GdipSetPenDashArray(self.0, pattern.as_ptr(), pattern.len() as i32) };
        self
    }

    pub fn round_join(self) -> Pen {
        unsafe { GdipSetPenLineJoin(self.0, LineJoinRound) };
        self
    }

    pub fn round_caps(self) -> Pen {
        unsafe {
            GdipSetPenStartCap(self.0, LineCapRound);
            GdipSetPenEndCap(self.0, LineCapRound);
        }
        self
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { GdipDeletePen(self.0) };
        }
    }
}

pub struct Path(*mut GpPath);

impl Path {
    pub fn new() -> Path {
        let mut path = null_mut();
        unsafe { GdipCreatePath(FillModeAlternate, &mut path) };
        Path(path)
    }

    /// Rectangle aux angles arrondis.
    pub fn round(bounds: RectF, radius: f32) -> Path {
        let path = Path::new();
        let d = (radius * 2.0).min(bounds.Width.min(bounds.Height));
        let (right, bottom) = (bounds.X + bounds.Width, bounds.Y + bounds.Height);
        unsafe {
            GdipAddPathArc(path.0, bounds.X, bounds.Y, d, d, 180.0, 90.0);
            GdipAddPathArc(path.0, right - d, bounds.Y, d, d, 270.0, 90.0);
            GdipAddPathArc(path.0, right - d, bottom - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path.0, bounds.X, bottom - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path.0);
        }
        path
    }

    pub fn add_lines(&self, points: &[PointF]) {
        unsafe { GdipAddPathLine2(self.0, points.as_ptr(), points.len() as i32) };
    }

    pub fn add_line(&self, from: PointF, to: PointF) {
        unsafe { GdipAddPathLine(self.0, from.X, from.Y, to.X, to.Y) };
    }

    pub fn close(&self) {
        unsafe { GdipClosePathFigure(self.0) };
    }
}

impl Drop for Path {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { GdipDeletePath(self.0) };
        }
    }
}

struct Brush(*mut GpSolidFill);

impl Brush {
    fn new(argb: u32) -> Brush {
        let mut brush = null_mut();
        unsafe { GdipCreateSolidFill(argb, &mut brush) };
        Brush(brush)
    }

    fn raw(&self) -> *mut GpBrush {
        self.0 as *mut GpBrush
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { GdipDeleteBrush(self.raw()) };
        }
    }
}

/// Surface de dessin d'une image.
pub struct Graphics(*mut GpGraphics);

impl Graphics {
    pub fn on(bitmap: &Bitmap) -> Option<Graphics> {
        let mut graphics = null_mut();
        let status = unsafe { GdipGetImageGraphicsContext(bitmap.0 as *mut GpImage, &mut graphics) };
        if status != Ok || graphics.is_null() {
            return None;
        }
        unsafe {
            GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
            // Le texte est toujours posé sur un fond opaque : le rendu ClearType reste net.
            GdipSetTextRenderingHint(graphics, TextRenderingHintClearTypeGridFit);
        }
        Some(Graphics(graphics))
    }


    pub fn clear(&self, argb: u32) {
        unsafe { GdipGraphicsClear(self.0, argb) };
    }

    pub fn scale(&self, factor: f32) {
        unsafe { GdipScaleWorldTransform(self.0, factor, factor, MatrixOrderPrepend) };
    }

    pub fn translate(&self, dx: f32, dy: f32) {
        unsafe { GdipTranslateWorldTransform(self.0, dx, dy, MatrixOrderPrepend) };
    }

    /// Mémorise transformation et découpe ; à rendre à `restore`.
    pub fn save(&self) -> u32 {
        let mut state = 0;
        unsafe { GdipSaveGraphics(self.0, &mut state) };
        state
    }

    pub fn restore(&self, state: u32) {
        unsafe { GdipRestoreGraphics(self.0, state) };
    }

    pub fn clip(&self, bounds: RectF) {
        unsafe { GdipSetClipRect(self.0, bounds.X, bounds.Y, bounds.Width, bounds.Height, CombineModeIntersect) };
    }

    pub fn fill_rect(&self, argb: u32, bounds: RectF) {
        let brush = Brush::new(argb);
        unsafe { GdipFillRectangle(self.0, brush.raw(), bounds.X, bounds.Y, bounds.Width, bounds.Height) };
    }

    pub fn fill_ellipse(&self, argb: u32, bounds: RectF) {
        let brush = Brush::new(argb);
        unsafe { GdipFillEllipse(self.0, brush.raw(), bounds.X, bounds.Y, bounds.Width, bounds.Height) };
    }

    pub fn fill_path(&self, argb: u32, path: &Path) {
        let brush = Brush::new(argb);
        unsafe { GdipFillPath(self.0, brush.raw(), path.0) };
    }

    pub fn draw_line(&self, pen: &Pen, x1: f32, y1: f32, x2: f32, y2: f32) {
        unsafe { GdipDrawLine(self.0, pen.0, x1, y1, x2, y2) };
    }

    pub fn draw_lines(&self, pen: &Pen, points: &[PointF]) {
        unsafe { GdipDrawLines(self.0, pen.0, points.as_ptr(), points.len() as i32) };
    }

    pub fn draw_path(&self, pen: &Pen, path: &Path) {
        unsafe { GdipDrawPath(self.0, pen.0, path.0) };
    }

    /// Largeur et hauteur du texte. `format` absent : format par défaut de GDI+.
    pub fn measure(&self, text: &str, font: &Font, format: Option<&Format>) -> (f32, f32) {
        let text = wide(text);
        // Avec un format, la largeur de mise en page est sans limite, comme `int.MaxValue` en C#.
        let layout = if format.is_some() { rect(0.0, 0.0, i32::MAX as f32, 999_999.0) } else { rect(0.0, 0.0, 0.0, 0.0) };
        let mut bounds = RectF::default();
        unsafe {
            GdipMeasureString(
                self.0,
                PCWSTR(text.as_ptr()),
                -1,
                font.font,
                &layout,
                format.map_or(std::ptr::null(), |f| f.0 as *const _),
                &mut bounds,
                null_mut(),
                null_mut(),
            )
        };
        (bounds.Width, bounds.Height)
    }

    pub fn draw_text(&self, text: &str, font: &Font, argb: u32, bounds: RectF, format: &Format) {
        let text = wide(text);
        let brush = Brush::new(argb);
        unsafe { GdipDrawString(self.0, PCWSTR(text.as_ptr()), -1, font.font, &bounds, format.0, brush.raw()) };
    }

    /// Texte posé à partir d'un point, sans rectangle de mise en page.
    pub fn draw_text_at(&self, text: &str, font: &Font, argb: u32, x: f32, y: f32, format: &Format) {
        self.draw_text(text, font, argb, rect(x, y, 0.0, 0.0), format);
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.0) };
    }
}
