//! Fenêtre de démarrage native, affichée pendant que WebView2 lance ses processus.
//!
//! Sur certaines machines (antivirus d'entreprise), WebView2 met plusieurs secondes à
//! démarrer : aucune page ne peut s'afficher avant. Cette petite fenêtre, dessinée par
//! Windows, montre le logo et une barre animée dès le lancement ; la fenêtre principale,
//! cachée jusque-là, apparaît quand sa page est chargée, et celle-ci se ferme.
//!
//! Seul endroit de Kadra qui appelle l'API Win32 directement, d'où `unsafe`.

#[cfg(windows)]
#[allow(unsafe_code)]
mod native {
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

    use windows_sys::Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush,
            DeleteDC, DeleteObject, EndPaint, FillRect, GetStockObject, InvalidateRect, Polygon,
            RoundRect, SelectObject, HDC, NULL_PEN, PAINTSTRUCT, SRCCOPY,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::GetDpiForSystem,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
                GetSystemMetrics, PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, MSG,
                SM_CXSCREEN, SM_CYSCREEN, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_PAINT, WM_TIMER,
                WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
            },
        },
    };

    /// Fenêtre ouverte, à fermer depuis un autre fil.
    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    /// Images de l'animation déjà dessinées.
    static FRAME: AtomicU32 = AtomicU32::new(0);
    /// Fermeture demandée, peut-être avant que la fenêtre existe.
    static CLOSED: AtomicBool = AtomicBool::new(false);

    const WIDTH: i32 = 280;
    const HEIGHT: i32 = 220;

    /// Couleurs de l'interface (`#rrggbb` en `0x00bbggrr` pour GDI).
    const fn rgb(hex: u32) -> COLORREF {
        ((hex & 0xff) << 16) | (hex & 0xff00) | ((hex >> 16) & 0xff)
    }

    pub fn show() {
        std::thread::spawn(|| unsafe { run() });
    }

    pub fn close() {
        CLOSED.store(true, Ordering::SeqCst);
        let window = WINDOW.swap(0, Ordering::SeqCst);
        if window != 0 {
            unsafe { PostMessageW(window as HWND, WM_CLOSE, 0, 0) };
        }
    }

    unsafe fn run() {
        let class: Vec<u16> = "KadraSplash\0".encode_utf16().collect();
        let instance = GetModuleHandleW(std::ptr::null());

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(procedure),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);

        // Au centre de l'écran principal, comme la fenêtre de Kadra qui prendra sa place.
        let scale = |n: i32| n * GetDpiForSystem() as i32 / 96;
        let (width, height) = (scale(WIDTH), scale(HEIGHT));
        let x = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - height) / 2;

        let title: Vec<u16> = "Kadra\0".encode_utf16().collect();
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            x,
            y,
            width,
            height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if window.is_null() {
            tracing::warn!("fenêtre de démarrage impossible à créer");
            return;
        }

        WINDOW.store(window as isize, Ordering::SeqCst);
        if CLOSED.load(Ordering::SeqCst) {
            close();
        }
        SetTimer(window, 1, 16, None);

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }

    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_TIMER => {
                FRAME.fetch_add(1, Ordering::Relaxed);
                InvalidateRect(window, std::ptr::null(), 0);
                0
            }

            WM_PAINT => {
                paint(window);
                0
            }

            // Tout est redessiné à chaque image : pas d'effacement, pas de scintillement.
            WM_ERASEBKGND => 1,

            WM_CLOSE => {
                DestroyWindow(window);
                0
            }

            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }

            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }

    /// Dessine hors écran puis copie d'un coup.
    unsafe fn paint(window: HWND) {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let screen = BeginPaint(window, &mut ps);

        let dpi = GetDpiForSystem() as i32;
        let (width, height) = (WIDTH * dpi / 96, HEIGHT * dpi / 96);

        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let previous = SelectObject(dc, bitmap);
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));

        let canvas = Canvas { dc, dpi };
        canvas.draw(width, height, FRAME.load(Ordering::Relaxed));

        BitBlt(screen, 0, 0, width, height, dc, 0, 0, SRCCOPY);

        SelectObject(dc, pen);
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
        EndPaint(window, &ps);
    }

    struct Canvas {
        dc: HDC,
        dpi: i32,
    }

    impl Canvas {
        fn px(&self, n: i32) -> i32 {
            n * self.dpi / 96
        }

        unsafe fn fill(&self, color: u32, rect: RECT, radius: i32) {
            let brush = CreateSolidBrush(rgb(color));
            let previous = SelectObject(self.dc, brush);

            if radius == 0 {
                FillRect(self.dc, &rect, brush);
            } else {
                let r = radius * 2;
                // Avec un crayon nul, RoundRect s'arrête un pixel avant le bord.
                RoundRect(
                    self.dc,
                    rect.left,
                    rect.top,
                    rect.right + 1,
                    rect.bottom + 1,
                    r,
                    r,
                );
            }

            SelectObject(self.dc, previous);
            DeleteObject(brush);
        }

        unsafe fn draw(&self, width: i32, height: i32, frame: u32) {
            let all = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            self.fill(0x0a0a0a, all, 0);

            // Le logo de Kadra (84 px), dessiné sur une grille de 1024.
            let size = self.px(84);
            let left = (width - size) / 2;
            let top = self.px(46);
            let at = |x: i32, y: i32| POINT {
                x: left + x * size / 1024,
                y: top + y * size / 1024,
            };
            let rect = |x: i32, y: i32, w: i32, h: i32| {
                let (a, b) = (at(x, y), at(x + w, y + h));
                RECT {
                    left: a.x,
                    top: a.y,
                    right: b.x,
                    bottom: b.y,
                }
            };
            let radius = |r: i32| r * size / 1024;

            self.fill(0x17181b, rect(0, 0, 1024, 1024), radius(224));
            self.fill(0x26282d, rect(330, 176, 364, 648), radius(56));
            self.fill(0x5b8def, rect(330, 600, 364, 72), 0);
            self.fill(0x4fb286, rect(330, 688, 236, 72), 0);

            let brush = CreateSolidBrush(rgb(0xf2f2ef));
            let previous = SelectObject(self.dc, brush);
            let triangle = [at(452, 320), at(604, 412), at(452, 504)];
            Polygon(self.dc, triangle.as_ptr(), 3);
            SelectObject(self.dc, previous);
            DeleteObject(brush);

            self.fill(0xff5a4f, rect(560, 120, 28, 784), radius(14));

            // Barre : un segment jaune qui traverse le rail, en 1,1 s.
            let bar = self.px(140);
            let bar_left = (width - bar) / 2;
            let bar_top = top + size + self.px(22);
            let thick = self.px(3).max(2);
            let track = RECT {
                left: bar_left,
                top: bar_top,
                right: bar_left + bar,
                bottom: bar_top + thick,
            };
            self.fill(0x292929, track, 0);

            let segment = bar * 2 / 5;
            let progress = (frame % 69) as i32;
            let start = bar_left - segment + (bar + segment) * progress / 68;
            let lit = RECT {
                left: start.max(bar_left),
                top: bar_top,
                right: (start + segment).min(bar_left + bar),
                bottom: bar_top + thick,
            };
            if lit.right > lit.left {
                self.fill(0xf2c21a, lit, 0);
            }
        }
    }
}

/// Affiche la fenêtre de démarrage (Windows seulement).
pub fn show() {
    #[cfg(windows)]
    native::show();
}

/// Ferme la fenêtre de démarrage, si elle est ouverte.
pub fn close() {
    #[cfg(windows)]
    native::close();
}
