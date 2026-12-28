use super::*;

pub(super) fn start<T: Send + 'static>(
    name: &'static str,
    run: impl FnOnce(Receiver<T>) + Send + 'static,
) -> Sender<T> {
    let (tx, rx) = mpsc::channel();
    if let Err(error) = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || run(rx))
    {
        tracing::warn!(worker=name,code=?error.raw_os_error(),"worker spawn failed");
    }
    tx
}

fn init(mode: COINIT) -> bool {
    let result = unsafe { CoInitializeEx(None, mode) };
    if result.is_err() {
        tracing::warn!(hresult = result.0, "COM init failed");
    }
    result.is_ok()
}

pub(super) fn icons(window: usize, jobs: Receiver<(u32, Vec<Item>)>, ready: Sender<Icons>) {
    use crate::ui::Icon;
    if !init(COINIT_APARTMENTTHREADED) {
        return;
    }
    while let Ok(batch) = jobs.recv() {
        let (side, batch) = jobs.try_iter().last().unwrap_or(batch);
        let mut result = Vec::new();
        for item in batch {
            let key = Icon::key(&item, side);
            if !result.iter().any(|(k, _)| *k == key) {
                result.push((key, Icon::load(&item, side)));
            }
        }
        if ready.send(result).is_err() {
            break;
        }
        unsafe {
            PostMessageW(window as _, crate::launcher::ICONS, 0, 0);
        }
    }
    unsafe {
        CoUninitialize();
    }
}

pub(super) fn lookup(
    com: bool,
    find: impl FnOnce() -> Option<usize>,
) -> std::result::Result<Option<usize>, LookupError> {
    if !com {
        return Err(LookupError::ComUnavailable);
    }
    let at = Instant::now();
    let found = find();
    tracing::debug!(
        us = at.elapsed().as_micros() as u64,
        matched = found.is_some(),
        "window lookup"
    );
    Ok(found)
}

pub(super) fn applications(window: usize, opens: Receiver<OpenRequest>, done: Sender<Resolution>) {
    let com = init(COINIT_MULTITHREADED);
    while let Ok(request) = opens.recv() {
        if request.cancelled.load(std::sync::atomic::Ordering::Acquire) {
            continue;
        }

        let found = lookup(com, || {
            crate::app_window::find(&request.item).map(|h| h as usize)
        });
        if done.send((request, found)).is_err() {
            break;
        }

        unsafe {
            PostMessageW(window as _, crate::launcher::RESOLVED, 0, 0);
        }
    }
    if com {
        unsafe {
            CoUninitialize();
        }
    }
}

fn resolve_file(
    window: usize,
    request: &OpenRequest,
    docs: &mut crate::documents::Cache,
) -> Option<usize> {
    let active = || {
        !request.cancelled.load(std::sync::atomic::Ordering::Acquire)
            && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }
                as usize
                == window
    };
    if !active() {
        return None;
    }
    let find = || crate::app_window::find(&request.item).map(|h| h as usize);
    let found = find();
    if found.is_some() || !active() {
        return found;
    }
    docs.resolve(&request.item, &active)
        .or_else(|| if active() { find() } else { None })
}

// Refresh only the visible batch; an empty batch suspends all polling.

pub(super) fn documents(
    window: usize,
    requests: Receiver<DocumentJob>,
    updates: Sender<Vec<(String, Status)>>,
    file_done: Sender<Resolution>,
) {
    let com = init(COINIT_MULTITHREADED);
    let mut batch: Vec<Item> = vec![];
    let mut previous = vec![];
    let mut docs = crate::documents::Cache::default();
    let mut refresh = None::<Instant>;
    loop {
        let request = match refresh {
            Some(at) => requests.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => requests
                .recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };
        match request {
            Ok(DocumentJob::Open(request)) => {
                let found = lookup(com, || resolve_file(window, &request, &mut docs));
                if file_done.send((request, found)).is_err() {
                    break;
                }
                unsafe {
                    PostMessageW(window as _, crate::launcher::RESOLVED, 0, 0);
                }
                if batch.is_empty() {
                    docs = Default::default();
                }
                continue;
            }
            Ok(DocumentJob::Visible(items)) => {
                batch = items;
                previous.clear();
                if batch.is_empty() {
                    docs = Default::default();
                    refresh = None;
                } else {
                    refresh = Some(Instant::now() + Duration::from_millis(45));
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        docs.expire();
        let values: Vec<_> = batch
            .iter()
            .map(|i| {
                let mut state = status(i);
                if com
                    && !i.app
                    && state == Status::Available
                    && docs.current().find(i, None).is_some()
                {
                    state = Status::Open;
                }
                (i.target.clone(), state)
            })
            .collect();
        refresh = Some(Instant::now() + Duration::from_secs(2));
        if previous != values {
            previous = values.clone();
            if updates.send(values).is_err() {
                break;
            }
            unsafe {
                PostMessageW(window as _, crate::launcher::STATUS, 0, 0);
            }
        }
    }
    drop(docs);
    if com {
        unsafe {
            CoUninitialize();
        }
    }
}
pub(super) fn catalog(window: usize, rx: Receiver<()>, tx: Sender<Vec<Item>>) {
    let notify = |update| {
        if tx.send(update).is_ok() {
            unsafe {
                PostMessageW(window as _, crate::launcher::RESULTS, 0, 0);
            }
        }
    };

    if !init(COINIT_APARTMENTTHREADED) {
        notify(vec![]);
        return;
    }
    let mut refreshed = None::<Instant>;
    while rx.recv().is_ok() {
        if refreshed.is_none_or(|at| at.elapsed() > Duration::from_secs(120)) {
            if let Ok(entries) = apps()
                && !entries.is_empty()
            {
                notify(entries);
                refreshed = Some(Instant::now());
            } else {
                notify(vec![]);
            }
        }
    }
    unsafe {
        CoUninitialize();
    }
}
