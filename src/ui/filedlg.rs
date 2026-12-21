//! The Windows open/save file dialog (comdlg32), shared by every screen
//! that replaced a web `<input type=file>`. Call it off the UI thread.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::path::PathBuf;

    #[repr(C)]
    struct OpenFileNameW {
        struct_size: u32,
        owner: isize,
        instance: isize,
        filter: *const u16,
        custom_filter: *mut u16,
        max_cust_filter: u32,
        filter_index: u32,
        file: *mut u16,
        max_file: u32,
        file_title: *mut u16,
        max_file_title: u32,
        initial_dir: *const u16,
        title: *const u16,
        flags: u32,
        file_offset: u16,
        file_extension: u16,
        def_ext: *const u16,
        cust_data: isize,
        hook: *const c_void,
        template_name: *const u16,
        reserved_ptr: *mut c_void,
        reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
        fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
        fn CoUninitialize();
    }

    const OFN_OVERWRITEPROMPT: u32 = 0x2;
    const OFN_HIDEREADONLY: u32 = 0x4;
    const OFN_NOCHANGEDIR: u32 = 0x8;
    const OFN_PATHMUSTEXIST: u32 = 0x800;
    const OFN_FILEMUSTEXIST: u32 = 0x1000;
    const OFN_EXPLORER: u32 = 0x80000;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// `filter` is "Label\0*.ext\0...\0" (double-NUL terminated by this fn).
    pub fn run(owner: isize, title: &str, filter: &str, default_name: &str, save: bool) -> Option<PathBuf> {
        let mut filter_w: Vec<u16> = filter.encode_utf16().collect();
        filter_w.extend([0, 0]);
        let title_w = wide(title);
        let ext_w = wide("txt");
        let mut buf = vec![0u16; 4096];
        for (i, c) in default_name.encode_utf16().take(4000).enumerate() {
            buf[i] = c;
        }
        let mut ofn = OpenFileNameW {
            struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            owner,
            instance: 0,
            filter: filter_w.as_ptr(),
            custom_filter: std::ptr::null_mut(),
            max_cust_filter: 0,
            filter_index: 1,
            file: buf.as_mut_ptr(),
            max_file: buf.len() as u32,
            file_title: std::ptr::null_mut(),
            max_file_title: 0,
            initial_dir: std::ptr::null(),
            title: title_w.as_ptr(),
            flags: OFN_EXPLORER
                | OFN_PATHMUSTEXIST
                | OFN_HIDEREADONLY
                | OFN_NOCHANGEDIR
                | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
            file_offset: 0,
            file_extension: 0,
            def_ext: if save { ext_w.as_ptr() } else { std::ptr::null() },
            cust_data: 0,
            hook: std::ptr::null(),
            template_name: std::ptr::null(),
            reserved_ptr: std::ptr::null_mut(),
            reserved: 0,
            flags_ex: 0,
        };
        // COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE
        let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), 0x2 | 0x4) };
        let ok = unsafe {
            if save {
                GetSaveFileNameW(&mut ofn)
            } else {
                GetOpenFileNameW(&mut ofn)
            }
        };
        if hr >= 0 {
            unsafe { CoUninitialize() };
        }
        if ok == 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn run(_: isize, _: &str, _: &str, _: &str, _: bool) -> Option<std::path::PathBuf> {
        None
    }
}

pub use imp::run;

/// Open dialog with (label, pattern) filters, owned by the main window.
pub fn open(title: &str, filters: &[(&str, &str)]) -> Option<std::path::PathBuf> {
    let f: Vec<String> = filters.iter().map(|(l, p)| format!("{l}\0{p}")).collect();
    run(crate::win::hwnd(), title, &f.join("\0"), "", false)
}
