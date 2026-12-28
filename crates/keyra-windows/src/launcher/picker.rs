use super::*;

pub(super) fn picked(buf: &[u16]) -> Vec<Item> {
    let mut parts = buf
        .split(|&v| v == 0)
        .take_while(|p| !p.is_empty())
        .map(String::from_utf16);
    let Some(Ok(first)) = parts.next() else {
        return vec![];
    };
    let path = std::path::Path::new(&first);
    let mut names = parts.peekable();
    if names.peek().is_none() {
        return search::file(path).into_iter().collect();
    }
    names
        .flatten()
        .filter_map(|name| search::file(&path.join(name)))
        .collect()
}

pub(super) fn pick(owner: HWND) -> Vec<Item> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buffer = vec![0u16; 65536];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrTitle: w!("Thêm tệp vào Keyra"),
        lpstrFilter: w!("Tất cả tệp\0*.*\0"),
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_ALLOWMULTISELECT
            | OFN_FILEMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_NODEREFERENCELINKS,
        ..Default::default()
    };
    // The modal dialog borrows the buffer only for the duration of this call.
    unsafe {
        if GetOpenFileNameW(&mut dialog) == 0 {
            if CommDlgExtendedError() != 0 {
                crate::report_error("Không chọn được tệp. Hãy thử chọn ít tệp hơn.");
            }
            return vec![];
        }
    }
    picked(&buffer)
}
