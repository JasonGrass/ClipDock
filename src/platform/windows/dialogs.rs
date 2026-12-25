use super::*;

pub fn menu(owner: isize, items: &[(usize, &str)]) -> usize {
    unsafe {
        let h = CreatePopupMenu();
        if h.is_null() {
            return 0;
        }
        for (id, item) in items {
            AppendMenuW(h, MF_STRING, *id, wide(&item.replace('&', "&&")).as_ptr());
        }
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        let command = TrackPopupMenu(
            h,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            owner as HWND,
            ptr::null(),
        ) as usize;
        DestroyMenu(h);
        command
    }
}
