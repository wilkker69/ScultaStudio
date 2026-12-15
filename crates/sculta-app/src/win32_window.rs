use sculta_bridge::WindowStateInfo;

#[cfg(windows)]
mod imp {
    use super::WindowStateInfo;
    use core::ffi::c_void;

    #[repr(C)]
    #[derive(Default)]
    struct RectW {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
        fn GetCurrentThreadId() -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn IsWindow(hwnd: *mut c_void) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn IsIconic(hwnd: *mut c_void) -> i32;
        fn IsZoomed(hwnd: *mut c_void) -> i32;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn BringWindowToTop(hwnd: *mut c_void) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn SetActiveWindow(hwnd: *mut c_void) -> *mut c_void;
        fn SetFocus(hwnd: *mut c_void) -> *mut c_void;
        fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            hwnd_insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        fn GetWindowRect(hwnd: *mut c_void, rect: *mut RectW) -> i32;
        fn GetClientRect(hwnd: *mut c_void, rect: *mut RectW) -> i32;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetWindow(hwnd: *mut c_void, u_cmd: u32) -> *mut c_void;
        fn EnumWindows(
            lp_enum_func: extern "system" fn(*mut c_void, isize) -> i32,
            l_param: isize,
        ) -> i32;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
        fn PrintWindow(hwnd: *mut c_void, hdc_blt: *mut c_void, flags: u32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn DeleteDC(hdc: *mut c_void) -> i32;
        fn CreateCompatibleBitmap(hdc: *mut c_void, cx: i32, cy: i32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
        fn DeleteObject(ho: *mut c_void) -> i32;
        fn GetDIBits(
            hdc: *mut c_void,
            hbm: *mut c_void,
            start: u32,
            c_lines: u32,
            bits: *mut u8,
            bmi: *mut BitmapInfoHeader,
            usage: u32,
        ) -> i32;
    }

    const SW_HIDE: i32 = 0;
    const SW_SHOWNORMAL: i32 = 1;
    const SW_MAXIMIZE: i32 = 3;
    const SW_SHOW: i32 = 5;
    const SW_MINIMIZE: i32 = 6;
    const SW_RESTORE: i32 = 9;
    const GW_OWNER: u32 = 4;
    const WM_NULL: u32 = 0x0000;
    const ASFW_ANY: u32 = u32::MAX;
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_SHOWWINDOW: u32 = 0x0040;

    pub fn extract_hwnd_from_cc(cc: &eframe::CreationContext<'_>) -> isize {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = cc.window_handle() {
            if let RawWindowHandle::Win32(w) = handle.as_raw() {
                return w.hwnd.get();
            }
        }
        find_own_hwnd_by_pid()
    }

    struct EnumSearch {
        target_pid: u32,
        found_visible: isize,
        found_any: isize,
    }

    extern "system" fn enum_proc(hwnd: *mut c_void, lparam: isize) -> i32 {
        unsafe {
            let state = &mut *(lparam as *mut EnumSearch);
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == state.target_pid && GetWindow(hwnd, GW_OWNER).is_null() {
                let mut buf = [0u16; 128];
                let tlen = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
                if tlen > 0 || state.found_any == 0 {
                    if state.found_any == 0 {
                        state.found_any = hwnd as isize;
                    }
                    if IsWindowVisible(hwnd) != 0 && tlen > 0 {
                        state.found_visible = hwnd as isize;
                        return 0;
                    }
                }
            }
        }
        1
    }

    pub fn find_own_hwnd_by_pid() -> isize {
        let mut search = EnumSearch {
            target_pid: unsafe { GetCurrentProcessId() },
            found_visible: 0,
            found_any: 0,
        };
        unsafe {
            EnumWindows(enum_proc, (&mut search as *mut EnumSearch) as isize);
        }
        if search.found_visible != 0 {
            search.found_visible
        } else {
            search.found_any
        }
    }

    pub fn nudge_window_loop(hwnd: isize) {
        if hwnd != 0 {
            unsafe {
                let ptr = hwnd as *mut c_void;
                if IsWindow(ptr) != 0 {
                    PostMessageW(ptr, WM_NULL, 0, 0);
                }
            }
        }
    }

    pub fn query_window_state(
        hwnd: isize,
        fullscreen: bool,
        render_ready: bool,
        rendered_frame_count: u64,
    ) -> WindowStateInfo {
        let mut info = WindowStateInfo {
            hwnd: hwnd.max(0) as u64,
            fullscreen,
            render_ready,
            rendered_frame_count,
            ..Default::default()
        };
        if hwnd == 0 {
            return info;
        }
        let ptr = hwnd as *mut c_void;
        unsafe {
            if IsWindow(ptr) == 0 {
                return info;
            }
            info.visible = IsWindowVisible(ptr) != 0;
            info.minimized = IsIconic(ptr) != 0;
            info.maximized = IsZoomed(ptr) != 0;
            let fg = GetForegroundWindow();
            info.foreground_hwnd = fg as usize as u64;
            let mut fg_pid = 0u32;
            if !fg.is_null() {
                GetWindowThreadProcessId(fg, &mut fg_pid);
            }
            info.foreground_pid = fg_pid;
            info.focused = fg == ptr && info.visible && !info.minimized;

            let mut wrc = RectW::default();
            if GetWindowRect(ptr, &mut wrc) != 0 {
                info.window_rect = [wrc.left, wrc.top, wrc.right, wrc.bottom];
            }
            let mut crc = RectW::default();
            if GetClientRect(ptr, &mut crc) != 0 {
                info.client_size = [
                    (crc.right - crc.left).max(0) as u32,
                    (crc.bottom - crc.top).max(0) as u32,
                ];
            }
            let mut title_buf = [0u16; 256];
            let n = GetWindowTextW(ptr, title_buf.as_mut_ptr(), title_buf.len() as i32);
            if n > 0 {
                info.title = String::from_utf16_lossy(&title_buf[..n as usize]);
            }
        }
        info
    }

    pub fn focus_window(
        hwnd: isize,
        fullscreen: bool,
        render_ready: bool,
        rendered_frame_count: u64,
    ) -> (bool, WindowStateInfo) {
        if hwnd == 0 {
            return (
                false,
                query_window_state(hwnd, fullscreen, render_ready, rendered_frame_count),
            );
        }
        let ptr = hwnd as *mut c_void;
        unsafe {
            if IsWindow(ptr) == 0 {
                return (
                    false,
                    query_window_state(hwnd, fullscreen, render_ready, rendered_frame_count),
                );
            }
            if IsWindowVisible(ptr) == 0 {
                ShowWindow(ptr, SW_SHOW);
            }
            if IsIconic(ptr) != 0 {
                ShowWindow(ptr, SW_RESTORE);
            }
            AllowSetForegroundWindow(ASFW_ANY);
            BringWindowToTop(ptr);
            SetForegroundWindow(ptr);

            if GetForegroundWindow() != ptr {
                let fg = GetForegroundWindow();
                let mut _fg_pid = 0u32;
                let fg_tid = if !fg.is_null() {
                    GetWindowThreadProcessId(fg, &mut _fg_pid)
                } else {
                    0
                };
                let cur_tid = GetCurrentThreadId();
                let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(fg_tid, cur_tid, 1) != 0;
                SetWindowPos(ptr, HWND_TOPMOST as *mut c_void, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
                SetWindowPos(ptr, HWND_NOTOPMOST as *mut c_void, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
                BringWindowToTop(ptr);
                SetForegroundWindow(ptr);
                SetActiveWindow(ptr);
                SetFocus(ptr);
                if attached {
                    AttachThreadInput(fg_tid, cur_tid, 0);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        let st = query_window_state(hwnd, fullscreen, render_ready, rendered_frame_count);
        (st.focused, st)
    }

    pub fn show_window_normal(
        hwnd: isize,
        fullscreen: bool,
        render_ready: bool,
        rendered_frame_count: u64,
    ) -> WindowStateInfo {
        if hwnd != 0 {
            unsafe {
                let ptr = hwnd as *mut c_void;
                if IsWindow(ptr) != 0 {
                    ShowWindow(ptr, SW_SHOWNORMAL);
                }
            }
        }
        query_window_state(hwnd, fullscreen, render_ready, rendered_frame_count)
    }

    pub fn hide_window(
        hwnd: isize,
        fullscreen: bool,
        render_ready: bool,
        rendered_frame_count: u64,
    ) -> WindowStateInfo {
        if hwnd != 0 {
            unsafe {
                let ptr = hwnd as *mut c_void;
                if IsWindow(ptr) != 0 {
                    ShowWindow(ptr, SW_HIDE);
                }
            }
        }
        query_window_state(hwnd, fullscreen, render_ready, rendered_frame_count)
    }

    pub fn maximize_window(
        hwnd: isize,
        fullscreen: bool,
        render_ready: bool,
        rendered_frame_count: u64,
    ) -> WindowStateInfo {
        if hwnd != 0 {
            unsafe {
                let ptr = hwnd as *mut c_void;
                if IsWindow(ptr) != 0 {
                    ShowWindow(ptr, SW_MAXIMIZE);
                }
            }
        }
        query_window_state(hwnd, fullscreen, render_ready, rendered_frame_count)
    }

    pub fn minimize_window(
        hwnd: isize,
        fullscreen: bool,
        render_ready: bool,
        rendered_frame_count: u64,
    ) -> WindowStateInfo {
        if hwnd != 0 {
            unsafe {
                let ptr = hwnd as *mut c_void;
                if IsWindow(ptr) != 0 {
                    ShowWindow(ptr, SW_MINIMIZE);
                }
            }
        }
        query_window_state(hwnd, fullscreen, render_ready, rendered_frame_count)
    }

    pub fn restore_window(
        hwnd: isize,
        fullscreen: bool,
        render_ready: bool,
        rendered_frame_count: u64,
    ) -> WindowStateInfo {
        if hwnd != 0 {
            unsafe {
                let ptr = hwnd as *mut c_void;
                if IsWindow(ptr) != 0 {
                    ShowWindow(ptr, SW_RESTORE);
                }
            }
        }
        query_window_state(hwnd, fullscreen, render_ready, rendered_frame_count)
    }

    pub fn capture_window_rgba(hwnd: isize) -> Option<(u32, u32, Vec<u8>)> {
        if hwnd == 0 {
            return None;
        }
        let ptr = hwnd as *mut c_void;
        unsafe {
            if IsWindow(ptr) == 0 || IsWindowVisible(ptr) == 0 || IsIconic(ptr) != 0 {
                return None;
            }
            let mut rc = RectW::default();
            if GetClientRect(ptr, &mut rc) == 0 {
                return None;
            }
            let w = (rc.right - rc.left).max(1) as u32;
            let h = (rc.bottom - rc.top).max(1) as u32;
            let hdc_screen = GetDC(ptr);
            if hdc_screen.is_null() {
                return None;
            }
            let hdc_mem = CreateCompatibleDC(hdc_screen);
            let hbm = CreateCompatibleBitmap(hdc_screen, w as i32, h as i32);
            let old = SelectObject(hdc_mem, hbm);
            let ok = PrintWindow(ptr, hdc_mem, 3) != 0 || PrintWindow(ptr, hdc_mem, 2) != 0;
            let mut out = None;
            if ok {
                let mut bi = BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: w as i32,
                    bi_height: -(h as i32),
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0,
                    ..Default::default()
                };
                let mut buf = vec![0u8; (w * h * 4) as usize];
                if GetDIBits(hdc_mem, hbm, 0, h, buf.as_mut_ptr(), &mut bi, 0) != 0 {
                    for px in buf.chunks_exact_mut(4) {
                        px.swap(0, 2);
                        px[3] = 255;
                    }
                    out = Some((w, h, buf));
                }
            }
            SelectObject(hdc_mem, old);
            DeleteObject(hbm);
            DeleteDC(hdc_mem);
            ReleaseDC(ptr, hdc_screen);
            out
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::WindowStateInfo;

    pub fn extract_hwnd_from_cc(_cc: &eframe::CreationContext<'_>) -> isize { 0 }
    pub fn find_own_hwnd_by_pid() -> isize { 0 }
    pub fn nudge_window_loop(_hwnd: isize) {}
    pub fn query_window_state(
        _hwnd: isize,
        fullscreen: bool,
        render_ready: bool,
        rendered_frame_count: u64,
    ) -> WindowStateInfo {
        WindowStateInfo {
            visible: true,
            fullscreen,
            render_ready,
            rendered_frame_count,
            ..Default::default()
        }
    }
    pub fn focus_window(
        hwnd: isize,
        fullscreen: bool,
        render_ready: bool,
        rendered_frame_count: u64,
    ) -> (bool, WindowStateInfo) {
        (true, query_window_state(hwnd, fullscreen, render_ready, rendered_frame_count))
    }
    pub fn show_window_normal(hwnd: isize, f: bool, r: bool, c: u64) -> WindowStateInfo {
        query_window_state(hwnd, f, r, c)
    }
    pub fn hide_window(hwnd: isize, f: bool, r: bool, c: u64) -> WindowStateInfo {
        query_window_state(hwnd, f, r, c)
    }
    pub fn maximize_window(hwnd: isize, f: bool, r: bool, c: u64) -> WindowStateInfo {
        query_window_state(hwnd, f, r, c)
    }
    pub fn minimize_window(hwnd: isize, f: bool, r: bool, c: u64) -> WindowStateInfo {
        query_window_state(hwnd, f, r, c)
    }
    pub fn restore_window(hwnd: isize, f: bool, r: bool, c: u64) -> WindowStateInfo {
        query_window_state(hwnd, f, r, c)
    }
    pub fn capture_window_rgba(_hwnd: isize) -> Option<(u32, u32, Vec<u8>)> { None }
}

pub use imp::*;
