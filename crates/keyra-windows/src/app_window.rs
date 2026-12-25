//! Reuse an app window or a document identified by its full path and current caption.
use crate::search::Item;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
    Storage::Packaging::Appx::GetApplicationUserModelId,
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};

fn class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..len as usize])
}

fn matches_process(hwnd: HWND, id: &str, exe: Option<&str>) -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let identity = GetApplicationUserModelId(process, &mut n, buf.as_mut_ptr()) == 0
            && n > 1
            && String::from_utf16_lossy(&buf[..n as usize - 1]).eq_ignore_ascii_case(id);
        n = buf.len() as u32;
        let path_match = exe.is_some_and(|path| {
            if QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut n) == 0 {
                return false;
            }
            let actual = String::from_utf16_lossy(&buf[..n as usize]);
            path.eq_ignore_ascii_case(&actual)
                || (path
                    .to_ascii_lowercase()
                    .ends_with(r"\system32\notepad.exe")
                    && actual
                        .to_ascii_lowercase()
                        .contains(r"\windowsapps\microsoft.windowsnotepad_")
                    && actual.to_ascii_lowercase().ends_with(r"\notepad.exe"))
        });
        CloseHandle(process);
        identity || path_match
    }
}

pub(crate) fn caption_matches(title: &str, path: &str) -> bool {
    let title = title.trim_start_matches(['*', '●', ' ']);
    let file = std::path::Path::new(path);
    [file.file_name(), file.file_stem()]
        .into_iter()
        .flatten()
        .filter_map(|s| s.to_str())
        .any(|name| {
            title
                .get(..name.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(name))
                && (title.len() == name.len()
                    || [" - ", " — ", " – ", " ["]
                        .iter()
                        .any(|sep| title[name.len()..].starts_with(sep)))
        })
}

fn document_matches(title: &str, command: &str, path: &str) -> bool {
    if !caption_matches(title, path) {
        return false;
    }
    let line = command.trim();
    let args = if let Some(quoted) = line.strip_prefix('"') {
        quoted.split_once('"')
    } else {
        line.split_once(char::is_whitespace)
    };
    let Some((_, tail)) = args else {
        return false;
    };
    // Classic Notepad also accepts one unquoted path containing spaces.
    if tail.trim().eq_ignore_ascii_case(path) {
        return true;
    }
    // Office and PDF readers can include switches before the quoted path.
    unsafe {
        let mut count = 0;
        let argv = windows_sys::Win32::UI::Shell::CommandLineToArgvW(
            crate::wide(line).as_ptr(),
            &mut count,
        );
        if argv.is_null() {
            return false;
        }
        let found = (1..count).any(|i| {
            let arg = windows::core::PCWSTR(*argv.add(i as usize));
            arg.to_string().is_ok_and(|s| s.eq_ignore_ascii_case(path))
        });
        windows_sys::Win32::Foundation::LocalFree(argv.cast());
        found
    }
}

fn document_window(hwnd: HWND, path: &str) -> bool {
    use windows_sys::{
        Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation},
        Win32::Foundation::UNICODE_STRING,
    };
    let mut title = [0u16; 512];
    let mut pid = 0;
    // Only inspect command lines of supported editors with matching captions.
    unsafe {
        let n = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        if n <= 0 || GetWindowThreadProcessId(hwnd, &mut pid) == 0 {
            return false;
        }
        let title = String::from_utf16_lossy(&title[..n as usize]);
        let exact = title
            .trim_start_matches('*')
            .rsplit_once(" - ")
            .is_some_and(|(name, _)| name.eq_ignore_ascii_case(path));
        if !exact && !caption_matches(&title, path) {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut image = [0u16; 512];
        let mut len = image.len() as u32;
        let supported = QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut len) != 0
            && matches!(
                String::from_utf16_lossy(&image[..len as usize])
                    .to_ascii_lowercase()
                    .rsplit('\\')
                    .next(),
                Some(
                    "notepad.exe"
                        | "notepad++.exe"
                        | "winword.exe"
                        | "excel.exe"
                        | "powerpnt.exe"
                        | "acrord32.exe"
                        | "acrobat.exe"
                        | "sumatrapdf.exe"
                        | "foxitpdfreader.exe"
                        | "code.exe"
                        | "sublime_text.exe"
                )
            );
        if !supported || exact {
            CloseHandle(process);
            return supported && exact;
        }
        let mut data = vec![0usize; (65536 + size_of::<UNICODE_STRING>()) / size_of::<usize>()];
        let bytes = size_of_val(&data[..]);
        let ok = NtQueryInformationProcess(
            process,
            ProcessCommandLineInformation,
            data.as_mut_ptr().cast(),
            bytes as u32,
            std::ptr::null_mut(),
        ) >= 0;
        CloseHandle(process);
        if !ok {
            return false;
        }
        // The returned UNICODE_STRING points into our pointer-aligned buffer.
        let line = &*data.as_ptr().cast::<UNICODE_STRING>();
        let offset = (line.Buffer as usize).wrapping_sub(data.as_ptr() as usize);
        let size = line.Length as usize;
        if offset > bytes - size || !offset.is_multiple_of(2) || !size.is_multiple_of(2) {
            return false;
        }
        let text =
            std::slice::from_raw_parts(data.as_ptr().cast::<u16>().add(offset / 2), size / 2);
        document_matches(&title, &String::from_utf16_lossy(text), path)
    }
}

struct Lookup<'a> {
    id: &'a str,
    exe: Option<&'a str>,
    document: Option<&'a str>,
    found: HWND,
}

unsafe extern "system" fn visit(hwnd: HWND, param: isize) -> i32 {
    // SAFETY: EnumWindows calls us synchronously in Z order.
    let lookup = unsafe { &mut *(param as *mut Lookup<'_>) };
    unsafe {
        // Reading our own caption from the status worker would synchronously
        // send WM_GETTEXT to the launcher thread.
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == GetCurrentProcessId() {
            return 1;
        }
        if IsWindowVisible(hwnd) == 0
            || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
            || !GetWindow(hwnd, GW_OWNER).is_null()
            || GetWindowTextLengthW(hwnd) == 0
        {
            return 1;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            4,
        );
        if cloaked != 0 {
            return 1;
        }
        let name = class(hwnd);
        let matched = if let Some(path) = lookup.document {
            document_window(hwnd, path)
        } else if lookup.id == "Microsoft.Windows.Explorer" {
            name == "CabinetWClass" || name == "ExploreWClass"
        } else if name == "ApplicationFrameWindow" {
            let child = FindWindowExW(
                hwnd,
                std::ptr::null_mut(),
                windows_sys::core::w!("Windows.UI.Core.CoreWindow"),
                std::ptr::null(),
            );
            !child.is_null() && matches_process(child, lookup.id, lookup.exe)
        } else {
            matches_process(hwnd, lookup.id, lookup.exe)
        };
        if matched {
            lookup.found = hwnd;
            return 0;
        }
    }
    1
}

pub fn find(item: &Item) -> Option<HWND> {
    let id = if item.app {
        item.target.strip_prefix("shell:AppsFolder\\")?
    } else {
        ""
    };
    let mut lookup = Lookup {
        document: (!item.app).then_some(item.target.as_str()),
        id,
        exe: item.executable.as_deref(),
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(visit), std::ptr::from_mut(&mut lookup) as isize);
    }
    (!lookup.found.is_null()).then_some(lookup.found)
}

pub fn activate(hwnd: HWND) -> bool {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindowAsync(hwnd, SW_RESTORE);
        }
        let popup = GetLastActivePopup(hwnd);
        let dest = if IsWindowVisible(popup) != 0
            && windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(hwnd) == 0
        {
            popup
        } else {
            hwnd
        };
        SetForegroundWindow(dest) != 0 || GetForegroundWindow() == dest
    }
}

#[test]
fn office_and_pdf_need_a_matching_path_and_caption() {
    for (title, cmd, path) in [
        (
            "Báo cáo.docx - Word",
            r#"WINWORD.EXE /n "C:\Data\Báo cáo.docx" /o"#,
            r"C:\Data\Báo cáo.docx",
        ),
        (
            "Sheet.xlsx - Excel",
            r#"excel.exe "D:\Sheet.xlsx""#,
            r"D:\Sheet.xlsx",
        ),
        (
            "Book.pdf - Adobe Acrobat",
            r#"Acrobat.exe /A "page=2" "D:\Book.pdf""#,
            r"D:\Book.pdf",
        ),
    ] {
        assert!(document_matches(title, cmd, path));
        assert!(!document_matches(
            title,
            cmd,
            &format!(r"E:\{}", &path[3..])
        ));
        assert!(!document_matches("Other - Editor", cmd, path));
    }
}

#[test]
fn matches_notepad_document_by_caption_and_full_path() {
    let path = r"D:\Đề án\ghi chú.txt";
    let cmd = r#""C:\Windows\notepad.exe" "D:\Đề án\ghi chú.txt""#;
    assert!(document_matches("*ghi chú.txt - Notepad", cmd, path));
    assert!(document_matches(
        "ghi chú - Notepad",
        r"notepad D:\Đề án\ghi chú.txt",
        path
    ));
    assert!(!document_matches(
        "ghi chú.txt - Notepad",
        cmd,
        r"C:\ghi chú.txt"
    ));
    assert!(!document_matches("other.txt - Notepad", cmd, path));
}

#[test]
#[ignore = "requires a listed txt file open in classic Notepad"]
fn open_notepad_documents() {
    let files = crate::search::load().unwrap();
    let start = std::time::Instant::now();
    let matches: Vec<_> = files.iter().filter_map(find).collect();
    println!(
        "{} matches in {:?} for {} files",
        matches.len(),
        start.elapsed(),
        files.len()
    );
    assert!(!matches.is_empty());
}
