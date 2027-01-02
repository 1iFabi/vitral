//! Passing files on with what Windows has for it: its panel to share them, and moving them to another folder.
use crate::util::earn_foreground;
use std::path::Path;
use windows::core::*;
use windows::ApplicationModel::DataTransfer::*;
use windows::Foundation::TypedEventHandler;
use windows::Storage::{IStorageItem, StorageFile, StorageFolder};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Items(Vec<Option<IStorageItem>>);
// Files of Windows can be used from any thread.
unsafe impl Send for Items {}
impl Items {
    fn all(&self) -> windows_collections::IIterable<IStorageItem> {
        self.0.clone().into()
    }
}
/// The panels of the shell want a thread of the old kind.
unsafe fn apartment() {
    unsafe {
        CoUninitialize();
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

/// Ask Windows whom to send these to. Blocks until they are sent, so call it on its own thread.
pub fn share(files: &[String], title: &str) -> Result<()> {
    let item = |f: &String| -> Result<Option<IStorageItem>> {
        let h = HSTRING::from(f);
        Ok(Some(if Path::new(f).is_dir() { StorageFolder::GetFolderFromPathAsync(&h)?.join()?.cast()? } else { StorageFile::GetFileFromPathAsync(&h)?.join()?.cast()? }))
    };
    let (items, title) = (Items(files.iter().map(item).collect::<Result<_>>()?), HSTRING::from(title));
    unsafe {
        apartment();
        // It belongs to a window: one that nobody sees.
        let (x, y) = (GetSystemMetrics(SM_CXSCREEN) / 2, GetSystemMetrics(SM_CYSCREEN) / 2);
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("Static"), None, WS_POPUP | WS_VISIBLE, x, y, 1, 1, None, None, None, None)?;
        earn_foreground();
        let _ = SetForegroundWindow(h);
        let all = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        let m: DataTransferManager = all.GetForWindow(h)?;
        let me = GetCurrentThreadId();
        m.DataRequested(&TypedEventHandler::new(move |_, a: Ref<DataRequestedEventArgs>| {
            let d = a.ok()?.Request()?.Data()?;
            d.Properties()?.SetTitle(&title)?;
            d.SetStorageItems(&items.all(), true)?;
            d.ShareCompleted(&TypedEventHandler::new(move |_, _| {
                let _ = PostThreadMessageW(me, WM_QUIT, WPARAM(0), LPARAM(0));
                Ok(())
            }))?;
            Ok(())
        }))?;
        all.ShowShareUIForWindow(h)?;
        // Nobody tells when it is put away, so the window goes after a while.
        SetTimer(Some(h), 1, 600_000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() && !(m.message == WM_TIMER && m.hwnd == h) {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = DestroyWindow(h);
    }
    Ok(())
}

/// Ask for a folder and move these there as Explorer does, with its questions. The folder, unless the user thought better of it.
/// Blocks, so call it on its own thread.
pub fn carry(files: &[String], title: &str) -> Result<Option<String>> {
    unsafe {
        apartment();
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        d.SetTitle(&HSTRING::from(title))?;
        earn_foreground();
        if d.Show(None).is_err() {
            return Ok(None);
        }
        let to = d.GetResult()?;
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR)?;
        for f in files {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(f), None::<&IBindCtx>)?;
            op.MoveItem(&item, &to, None, None)?;
        }
        let done = op.PerformOperations();
        // All of them may have been skipped without an error.
        if op.GetAnyOperationsAborted()?.as_bool() && files.iter().all(|f| Path::new(f).exists()) {
            return Ok(None);
        }
        done?;
        to.GetDisplayName(SIGDN_FILESYSPATH).map(|p| Some(crate::util::take(p)))
    }
}
