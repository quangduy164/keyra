//! Document discovery runs off the launcher thread. Never select by basename alone.
use crate::{app_window::caption_matches, search::Item, wide};
use windows::Win32::{System::Com::*, UI::Accessibility::*};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    System::{RestartManager::*, Threading::*},
    UI::WindowsAndMessaging::*,
};

struct Editor {
    hwnd: HWND,
    pid: u32,
    tabs: bool,
    caption: String,
}

unsafe extern "system" fn collect(hwnd: HWND, data: isize) -> i32 {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == GetCurrentProcessId()
            || IsWindowVisible(hwnd) == 0
            || !GetWindow(hwnd, GW_OWNER).is_null()
            || GetWindowTextLengthW(hwnd) == 0
        {
            return 1;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return 1;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return 1;
        }
        let exe = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
        let tabs = match exe.rsplit('\\').next() {
            Some("winword.exe" | "powerpnt.exe" | "excel.exe") => false,
            Some("notepad.exe") => exe.contains(r"\windowsapps\"),
            Some(
                "notepad++.exe" | "acrord32.exe" | "acrobat.exe" | "sumatrapdf.exe"
                | "foxitpdfreader.exe" | "code.exe" | "sublime_text.exe",
            ) => true,
            _ => return 1,
        };
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n > 0 {
            let editors = &mut *(data as *mut Vec<Editor>);
            editors.push(Editor {
                hwnd,
                pid,
                tabs,
                caption: String::from_utf16_lossy(&buf[..n as usize]),
            });
        }
    }
    1
}

// Windows Restart Manager reports which processes hold this exact local file.
// No shutdown or restart operation is requested.
fn holds(path: &str, pid: u32) -> bool {
    if path.starts_with(r"\\") {
        return false;
    }
    unsafe {
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        let mut session = 0;
        if RmStartSession(&mut session, 0, key.as_mut_ptr()) != 0 {
            return false;
        }
        let name = wide(path);
        let mut list = [RM_PROCESS_INFO::default(); 16];
        let mut count = list.len() as u32;
        let ok = RmRegisterResources(
            session,
            1,
            &name.as_ptr(),
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
        ) == 0
            && RmGetList(session, &mut 0, &mut count, list.as_mut_ptr(), &mut 0) == 0
            && list
                .iter()
                .take(count as usize)
                .any(|info| info.Process.dwProcessId == pid);
        RmEndSession(session);
        ok
    }
}

fn same_path(label: &str, path: &str) -> bool {
    label.lines().any(|line| {
        let line = line.trim().trim_matches('"');
        line.eq_ignore_ascii_case(path)
            || (line.contains('/') && line.replace('/', r"\").eq_ignore_ascii_case(path))
    })
}

struct Tab {
    element: IUIAutomationElement,
    name: String,
    help: String,
}

fn tabs(api: &IUIAutomation, hwnd: HWND) -> windows::core::Result<Vec<Tab>> {
    unsafe {
        let root = api.ElementFromHandle(windows::Win32::Foundation::HWND(hwnd))?;
        let filter = api.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &UIA_TabItemControlTypeId.0.into(),
        )?;
        let cache = api.CreateCacheRequest()?;
        cache.AddProperty(UIA_NamePropertyId)?;
        cache.AddProperty(UIA_HelpTextPropertyId)?;
        let all = root.FindAllBuildCache(TreeScope_Descendants, &filter, &cache)?;
        let mut tabs = vec![];
        for i in 0..all.Length()?.min(512) {
            if let Ok(element) = all.GetElement(i) {
                tabs.push(Tab {
                    name: element.CachedName().unwrap_or_default().to_string(),
                    help: element.CachedHelpText().unwrap_or_default().to_string(),
                    element,
                });
            }
        }
        Ok(tabs)
    }
}

pub struct Documents {
    editors: Vec<(Editor, Vec<Tab>)>,
}

// Status checks and Enter run on the same COM apartment. Never hand tab
// interfaces to the launcher or trust a negative result from a prior scan.
#[derive(Default)]
pub struct Cache(Option<(std::time::Instant, Documents)>);

impl Cache {
    pub fn expire(&mut self) {
        if self
            .0
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed() >= std::time::Duration::from_millis(1500))
        {
            self.0 = None;
        }
    }

    pub fn current(&mut self) -> &Documents {
        &self
            .0
            .get_or_insert_with(|| {
                let docs = Documents::scan();
                (std::time::Instant::now(), docs)
            })
            .1
    }

    pub fn resolve(&mut self, item: &Item, active: &dyn Fn() -> bool) -> Option<usize> {
        self.expire();
        if let Some((_, docs)) = &self.0
            && let Some(hwnd) = docs.find(item, Some(active))
        {
            return Some(hwnd);
        }
        if !active() {
            return None;
        }
        self.0 = None;
        self.current().find(item, Some(active))
    }
}

impl Documents {
    pub fn scan() -> Self {
        let mut editors: Vec<Editor> = vec![];
        unsafe {
            EnumWindows(Some(collect), std::ptr::from_mut(&mut editors) as isize);
        }
        let api: Option<IUIAutomation> =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok() };
        Self {
            editors: editors
                .into_iter()
                .map(|editor| {
                    let items = api
                        .as_ref()
                        .filter(|_| editor.tabs)
                        .and_then(|api| tabs(api, editor.hwnd).ok())
                        .unwrap_or_default();
                    (editor, items)
                })
                .collect(),
        }
    }

    pub fn find(&self, item: &Item, select: Option<&dyn Fn() -> bool>) -> Option<usize> {
        let path = &item.target;
        for (editor, tabs) in &self.editors {
            for tab in tabs {
                if !same_path(&tab.name, path) && !same_path(&tab.help, path) {
                    continue;
                }
                unsafe {
                    if let Some(active) = select {
                        let mut pid = 0;
                        GetWindowThreadProcessId(editor.hwnd, &mut pid);
                        if pid != editor.pid || IsWindowVisible(editor.hwnd) == 0 {
                            continue;
                        }
                        let name = tab.element.CurrentName().unwrap_or_default().to_string();
                        let help = tab
                            .element
                            .CurrentHelpText()
                            .unwrap_or_default()
                            .to_string();
                        if !same_path(&name, path) && !same_path(&help, path) {
                            continue;
                        }
                        let pattern = tab
                            .element
                            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                                UIA_SelectionItemPatternId,
                            )
                            .ok()?;
                        if !active() || pattern.Select().is_err() {
                            return None;
                        }
                    } else if tab
                        .element
                        .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                            UIA_SelectionItemPatternId,
                        )
                        .is_err()
                    {
                        continue;
                    }
                }
                return Some(editor.hwnd as usize);
            }
        }
        // For single-document windows require an unambiguous caption AND a file handle.
        let mut matching = self
            .editors
            .iter()
            .filter(|(e, _)| !e.tabs && caption_matches(&e.caption, path));
        let (editor, _) = matching.next()?;
        if matching.next().is_some() || !holds(path, editor.pid) {
            return None;
        }
        let mut pid = 0;
        let mut buf = [0u16; 1024];
        unsafe {
            GetWindowThreadProcessId(editor.hwnd, &mut pid);
            let n = GetWindowTextW(editor.hwnd, buf.as_mut_ptr(), buf.len() as i32);
            (pid == editor.pid
                && n > 0
                && String::from_utf16_lossy(&buf[..n as usize]) == editor.caption)
                .then_some(editor.hwnd as usize)
        }
    }
}

#[cfg(test)]
mod tests;
