//! Glassmorphic click-through desktop OSD toast overlay (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`).
//! Displays profile switches, Fn Lock / OSL, and Tachyon Mode changes for 1.5 seconds in the corner
//! of the screen without stealing focus or blocking mouse clicks.

use std::sync::mpsc::{self, Sender};

#[derive(Clone, Debug)]
pub struct OsdMessage {
    pub title: String,
    pub subtitle: String,
    pub accent: [u8; 3],
    pub top_right: bool,
}

pub struct OsdOverlay {
    tx: Option<Sender<OsdMessage>>,
}

impl OsdOverlay {
    pub fn spawn() -> Self {
        #[cfg(windows)]
        {
            let (tx, rx) = mpsc::channel::<OsdMessage>();
            std::thread::Builder::new()
                .name("tahakey-osd".into())
                .spawn(move || osd_worker(rx))
                .ok();
            Self { tx: Some(tx) }
        }
        #[cfg(not(windows))]
        {
            Self { tx: None }
        }
    }

    pub fn show(
        &self,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        accent: [u8; 3],
        top_right: bool,
    ) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(OsdMessage {
                title: title.into(),
                subtitle: subtitle.into(),
                accent,
                top_right,
            });
        }
    }
}

#[cfg(windows)]
fn osd_worker(rx: mpsc::Receiver<OsdMessage>) {
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    const W: i32 = 336;
    const H: i32 = 74;
    const MARGIN: i32 = 22;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SW_HIDE: i32 = 0;
    const ULW_ALPHA: u32 = 2;
    const PM_REMOVE: u32 = 1;

    #[repr(C)]
    #[derive(Default)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Size {
        cx: i32,
        cy: i32,
    }
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct BlendFunction {
        op: u8,
        flags: u8,
        alpha: u8,
        format: u8,
    }
    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: *mut c_void,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: *mut c_void,
    }
    #[repr(C)]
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
    #[repr(C)]
    #[derive(Default)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn PeekMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
        fn UpdateLayeredWindow(
            hwnd: *mut c_void,
            hdc_dst: *mut c_void,
            ppt_dst: *const Point,
            psize: *const Size,
            hdc_src: *mut c_void,
            ppt_src: *const Point,
            cr_key: u32,
            pblend: *const BlendFunction,
            flags: u32,
        ) -> i32;
        fn SystemParametersInfoW(ui_action: u32, ui_param: u32, pv_param: *mut c_void, f_win_ini: u32) -> i32;
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
        fn DrawTextW(hdc: *mut c_void, text: *const u16, cch: i32, lprc: *mut Rect, format: u32) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn CreateDIBSection(
            hdc: *mut c_void,
            pbmi: *const BitmapInfoHeader,
            usage: u32,
            ppv_bits: *mut *mut c_void,
            h_section: *mut c_void,
            offset: u32,
        ) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
        fn DeleteObject(h: *mut c_void) -> i32;
        fn DeleteDC(hdc: *mut c_void) -> i32;
        fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
        fn SetTextColor(hdc: *mut c_void, col: u32) -> u32;
        fn CreateFontW(
            h: i32,
            w: i32,
            esc: i32,
            ori: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike: u32,
            charset: u32,
            out_prec: u32,
            clip_prec: u32,
            quality: u32,
            pitch_fam: u32,
            face: *const u16,
        ) -> *mut c_void;
    }

    unsafe extern "system" fn wnd_proc(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize {
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    let cls: Vec<u16> = "TahaKeyOsdClass\0".encode_utf16().collect();
    let title_w: Vec<u16> = "TahaKeyOSD\0".encode_utf16().collect();
    let font_face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();

    unsafe {
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: std::ptr::null_mut(),
            h_icon: std::ptr::null_mut(),
            h_cursor: std::ptr::null_mut(),
            hbr_background: std::ptr::null_mut(),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: cls.as_ptr(),
            h_icon_sm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            cls.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP,
            0,
            0,
            W,
            H,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return;
        }

        let hdc_screen = GetDC(std::ptr::null_mut());
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: W,
            bi_height: -H,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbm = CreateDIBSection(hdc_mem, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
        if hbm.is_null() || bits.is_null() {
            ReleaseDC(std::ptr::null_mut(), hdc_screen);
            return;
        }
        let old_bm = SelectObject(hdc_mem, hbm);
        let font_title = CreateFontW(18, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 4, 0, font_face.as_ptr());
        let font_sub = CreateFontW(14, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, font_face.as_ptr());
        SetBkMode(hdc_mem, 1);

        let mut visible_until: Option<(Instant, bool, OsdMessage)> = None;

        loop {
            let mut win_msg = Msg::default();
            while PeekMessageW(&mut win_msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {}

            while let Ok(new_msg) = rx.try_recv() {
                visible_until = Some((Instant::now(), true, new_msg));
            }

            if let Some((started, needs_draw, msg)) = visible_until.as_mut() {
                let elapsed = started.elapsed();
                if elapsed >= Duration::from_millis(1500) {
                    ShowWindow(hwnd, SW_HIDE);
                    visible_until = None;
                } else {
                    if *needs_draw {
                        *needs_draw = false;
                        // Render card pixels into DIB
                        let slice = std::slice::from_raw_parts_mut(bits as *mut u8, (W * H * 4) as usize);
                        render_osd_backdrop(slice, W as usize, H as usize, msg.accent);

                        let old_font = SelectObject(hdc_mem, font_title);
                        SetTextColor(hdc_mem, 0x00F6_F4F3); // RGB(243,244,246) in COLORREF 0x00BBGGRR
                        let mut r1 = Rect {
                            left: 20,
                            top: 13,
                            right: W - 14,
                            bottom: 38,
                        };
                        let t_w: Vec<u16> = msg.title.encode_utf16().chain(Some(0)).collect();
                        DrawTextW(hdc_mem, t_w.as_ptr(), -1, &mut r1, 0x0000_8000 | 0x0020);

                        SelectObject(hdc_mem, font_sub);
                        let [ar, ag, ab] = msg.accent;
                        let accent_ref = ((ab as u32) << 16) | ((ag as u32) << 8) | (ar as u32);
                        SetTextColor(hdc_mem, accent_ref);
                        let mut r2 = Rect {
                            left: 20,
                            top: 39,
                            right: W - 14,
                            bottom: H - 10,
                        };
                        let s_w: Vec<u16> = msg.subtitle.encode_utf16().chain(Some(0)).collect();
                        DrawTextW(hdc_mem, s_w.as_ptr(), -1, &mut r2, 0x0000_8000 | 0x0020);
                        SelectObject(hdc_mem, old_font);

                        // Fix GDI zeroed alpha channel on text strokes cleanly
                        for px in slice.chunks_exact_mut(4) {
                            if px[3] == 0 && (px[0] | px[1] | px[2]) != 0 {
                                px[3] = 255;
                            }
                        }
                        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    }

                    let alpha_f = if elapsed > Duration::from_millis(1150) {
                        1.0 - (elapsed.as_secs_f32() - 1.15) / 0.35
                    } else {
                        1.0
                    };
                    let const_alpha = (alpha_f.clamp(0.0, 1.0) * 242.0).round() as u8;

                    let mut wa = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
                    SystemParametersInfoW(48, 0, &mut wa as *mut Rect as *mut c_void, 0);
                    let x = wa.right - W - MARGIN;
                    let y = if msg.top_right { wa.top + MARGIN } else { wa.bottom - H - MARGIN };
                    let dst = Point { x, y };
                    let size = Size { cx: W, cy: H };
                    let src = Point { x: 0, y: 0 };
                    let blend = BlendFunction {
                        op: 0,
                        flags: 0,
                        alpha: const_alpha,
                        format: 1, // AC_SRC_ALPHA
                    };
                    UpdateLayeredWindow(hwnd, hdc_screen, &dst, &size, hdc_mem, &src, 0, &blend, ULW_ALPHA);
                    std::thread::sleep(Duration::from_millis(25));
                }
            } else {
                match rx.recv_timeout(Duration::from_millis(250)) {
                    Ok(m) => visible_until = Some((Instant::now(), true, m)),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        }

        SelectObject(hdc_mem, old_bm);
        DeleteObject(font_title);
        DeleteObject(font_sub);
        DeleteObject(hbm);
        DeleteDC(hdc_mem);
        ReleaseDC(std::ptr::null_mut(), hdc_screen);
    }
}

#[cfg(windows)]
fn render_osd_backdrop(bgra: &mut [u8], w: usize, h: usize, accent: [u8; 3]) {
    let wf = w as f32;
    let hf = h as f32;
    let r = 10.0f32;
    for y in 0..h {
        for x in 0..w {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let cx = px - wf * 0.5;
            let cy = py - hf * 0.5;
            let qx = cx.abs() - (wf * 0.5 - r);
            let qy = cy.abs() - (hf * 0.5 - r);
            let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            let i = (y * w + x) * 4;
            if dist > 0.5 {
                bgra[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            let is_bar = (6..11).contains(&x) && y >= 11 && y < h - 11;
            let is_border = dist > -1.2;
            let (cr, cg, cb, base_a) = if is_bar {
                (accent[0], accent[1], accent[2], 255.0)
            } else if is_border {
                (44, 52, 70, 240.0)
            } else {
                (14, 17, 24, 224.0)
            };
            let a = (base_a * cov).round() as u8;
            let k = a as f32 / 255.0;
            bgra[i] = (cb as f32 * k).round() as u8;
            bgra[i + 1] = (cg as f32 * k).round() as u8;
            bgra[i + 2] = (cr as f32 * k).round() as u8;
            bgra[i + 3] = a;
        }
    }
}
