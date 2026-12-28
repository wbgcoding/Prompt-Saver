// The source check below compares multi-line text; a checkout with Windows line endings must read
// the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

// A window shown without taking the focus has to stay a window the library knows is on screen:
// otherwise its hide() does nothing and the next change to the window hides it. Real windows on a
// desktop of their own, so nothing reaches the screen.
#[cfg(windows)]
#[test]
fn a_window_shown_without_focus_still_hides_and_leaves_the_focus_alone() {
    use tao::event_loop::EventLoopBuilder;
    use tao::platform::windows::{EventLoopBuilderExtWindows, WindowBuilderExtWindows, WindowExtWindows};
    use tao::window::WindowBuilder;

    #[link(name = "user32")]
    extern "system" {
        fn CreateDesktopW(name: *const u16, device: *const u16, mode: isize, flags: u32, access: u32, security: isize) -> isize;
        fn SetThreadDesktop(desktop: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsZoomed(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetActiveWindow() -> isize;
    }

    // A thread of its own: the desktop can only be changed before it owns a window.
    std::thread::spawn(|| {
        const GENERIC_ALL: u32 = 0x1000_0000;
        let name: Vec<u16> = format!("window-show-test-{}\0", std::process::id()).encode_utf16().collect();
        let desktop = unsafe { CreateDesktopW(name.as_ptr(), std::ptr::null(), 0, 0, GENERIC_ALL, 0) };
        assert!(desktop != 0 && unsafe { SetThreadDesktop(desktop) } != 0, "no private desktop");
        let event_loop = EventLoopBuilder::<()>::new().with_any_thread(true).with_dpi_aware(false).build();
        let build = || {
            WindowBuilder::new()
                .with_visible(false)
                .with_drag_and_drop(false)
                .with_inner_size(tao::dpi::PhysicalSize::new(200, 100))
                .build(&event_loop)
                .expect("a window")
        };
        let users = build();
        users.set_visible(true);
        let win = build();
        let (hwnd, other) = (win.hwnd(), users.hwnd());
        let visible = || unsafe { IsWindowVisible(hwnd) } != 0;
        let active = || unsafe { GetActiveWindow() };
        let show = || crate::floating::show_inactive(hwnd, || win.set_visible(true));
        assert_eq!(active(), other, "the window the user works in");

        show();
        assert!(visible());
        assert_eq!(active(), other, "showing took the focus");
        win.set_visible(false);
        assert!(!visible(), "hide() left the window on screen");

        show();
        win.set_always_on_top(true);
        assert!(visible(), "a later change to the window hid it");

        win.set_visible(false);
        win.set_maximized(true);
        show();
        assert!(visible() && unsafe { IsZoomed(hwnd) } != 0, "a maximized window stays maximized");
        assert_eq!(active(), other);

        win.set_minimized(true);
        show();
        assert!(unsafe { IsIconic(hwnd) } == 0, "a minimized window comes back");

        // The same check sees a show that does take the focus.
        win.set_visible(false);
        win.set_visible(true);
        assert_eq!(active(), hwnd);
    })
    .join()
    .unwrap();
}

#[test]
fn showing_without_focus_goes_through_the_library_and_pins_nothing() {
    let reveal = source!("../floating_reveal.rs");
    let body = reveal.split("fn show_without_focus(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(body.contains("show_inactive(") && body.contains("window.show()"));
    assert!(!body.contains("set_always_on_top"), "the main window came back pinned above everything");
}

#[test]
fn a_second_capture_request_leaves_a_session_still_building_alone() {
    use crate::snip::{second_snip, SecondSnip};
    assert_eq!(second_snip(false, false, true), SecondSnip::Ignore, "no overlay yet, still being built");
    assert_eq!(second_snip(true, false, true), SecondSnip::Ignore, "built, not shown yet");
    assert_eq!(second_snip(true, true, false), SecondSnip::Show);
    assert_eq!(second_snip(false, false, false), SecondSnip::Reclaim, "a stale claim starts over");
    assert!(source!("../snip_window.rs").contains("let _building = Building::new();"));
}

// A page moves the keyboard to itself when it is made, even in a hidden window, unless told not to.
#[test]
fn a_new_bar_or_floating_button_does_not_take_the_keyboard() {
    for (page, source) in [
        ("recbar.html", include_str!("../rec_bar.rs")),
        ("recoutline.html", include_str!("../rec_bar.rs")),
        ("floating.html", include_str!("../floating_windows.rs")),
        ("folder.html", include_str!("../floating_sync.rs")),
    ] {
        let builder = source.split(&format!("WebviewUrl::App(\"{page}\"")).nth(1).unwrap().split(".build()").next().unwrap();
        assert!(builder.contains(".focused(false)"), "{page}");
    }
}
