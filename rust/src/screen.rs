//! Écrans, zones utilisables et mise à l'échelle.

use crate::placement::Bounds;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};
use windows::core::BOOL;
pub fn cursor_position() -> POINT {
    let mut point = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    point
}

pub fn window_bounds(hwnd: HWND) -> Bounds {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut rect);
    }
    Bounds { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
}

/// Zone utilisable (hors barre des tâches) de l'écran sous un point, ou de l'écran principal.
pub fn working_area(point: Option<POINT>) -> Bounds {
    let monitor = match point {
        Some(point) => unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) },
        None => unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) },
    };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    Bounds { left: info.rcWork.left, top: info.rcWork.top, right: info.rcWork.right, bottom: info.rcWork.bottom }
}

pub fn dpi_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

/// Vrai si une autre application occupe en plein écran l'écran où se trouve `hwnd` (jeu, vidéo,
/// présentation) : la fenêtre au premier plan recouvre tout cet écran, barre des tâches comprise.
/// Le bureau ne compte pas, ni une fenêtre simplement agrandie. `SHQueryUserNotificationState`
/// n'est pas utilisé : essayé sous Windows 11, il ne signale pas une fenêtre sans bordure qui
/// couvre l'écran.
pub fn fullscreen_over(hwnd: HWND) -> bool {
    use windows::Win32::Graphics::Gdi::MonitorFromWindow;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId, IsZoomed};
    unsafe {
        let foreground = GetForegroundWindow();
        let mut process = 0;
        GetWindowThreadProcessId(foreground, Some(&mut process));
        if foreground.is_invalid() || process == 0 || process == GetCurrentProcessId() || foreground == GetShellWindow() {
            return false;
        }
        // Le bureau, quand on clique dessus, est une fenêtre de l'Explorateur de la taille de l'écran.
        let mut class = [0u16; 64];
        let length = GetClassNameW(foreground, &mut class).max(0) as usize;
        if matches!(String::from_utf16_lossy(&class[..length]).as_str(), "Progman" | "WorkerW") {
            return false;
        }
        let monitor = MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST);
        if monitor != MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) {
            return false;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let (window, screen) = (window_bounds(foreground), info.rcMonitor);
        let exact = window.left == screen.left && window.top == screen.top && window.right == screen.right && window.bottom == screen.bottom;
        let covers = window.left <= screen.left && window.top <= screen.top && window.right >= screen.right && window.bottom >= screen.bottom;
        // Une fenêtre agrandie déborde de l'écran par ses bordures ; avec une barre des tâches
        // masquée automatiquement, elle le recouvre sans être en plein écran.
        exact || (covers && !IsZoomed(foreground).as_bool())
    }
}

unsafe extern "system" fn collect_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let areas = unsafe { &mut *(data.0 as *mut Vec<Bounds>) };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        areas.push(Bounds { left: info.rcWork.left, top: info.rcWork.top, right: info.rcWork.right, bottom: info.rcWork.bottom });
    }
    BOOL(1)
}

/// Zones utilisables de tous les écrans, celle qui contient `near` en premier.
pub fn working_areas(near: Bounds) -> Vec<Bounds> {
    let mut areas: Vec<Bounds> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect_monitor), LPARAM(&mut areas as *mut _ as isize));
    }
    let current = working_area(Some(POINT { x: (near.left + near.right) / 2, y: (near.top + near.bottom) / 2 }));
    areas.sort_by_key(|area| *area != current);
    if areas.is_empty() {
        areas.push(current);
    }
    areas
}