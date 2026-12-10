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