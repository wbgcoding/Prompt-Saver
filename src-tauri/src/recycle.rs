// Moving a file to the Windows recycle bin, never deleting it for good.

use std::path::Path;
use windows::core::{implement, Ref, HRESULT, PCWSTR};
use windows::Win32::Foundation::E_ABORT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    SHCreateItemFromParsingName, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NO_UI,
    TSF_DELETE_RECYCLE_IF_POSSIBLE,
};

// An error means the file is still where it was (a drive without a recycle bin, a file held
// open): there is no fallback that deletes it.
pub(crate) fn recycle_file(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    // The shell takes absolute paths with backslashes only.
    let full = std::path::absolute(path).map_err(|e| e.to_string())?;
    let wide: Vec<u16> = full.as_os_str().encode_wide().chain(Some(0)).collect();
    // The shell's file operation needs a single-threaded apartment, which the caller's thread
    // does not promise.
    std::thread::scope(|scope| -> Result<(), String> {
        std::thread::Builder::new()
            .spawn_scoped(scope, || recycle_on_own_apartment(&wide))
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|_| "the recycle thread stopped".to_string())?
    })?;
    // A refused item does not always fail the operation, so the file itself is asked.
    match path.try_exists() {
        Ok(false) => Ok(()),
        _ => Err("the recycle bin did not take the file".to_string()),
    }
}

fn recycle_on_own_apartment(wide: &[u16]) -> Result<(), String> {
    // SAFETY: COM is set up and torn down on this thread, and every COM object lives only
    // inside delete_into_bin, so none outlives the apartment.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(|e| e.to_string())?;
        let done = delete_into_bin(wide);
        CoUninitialize();
        done.map_err(|e| e.to_string())
    }
}

// SAFETY: the caller has set up COM on this thread; `wide` is NUL-terminated.
unsafe fn delete_into_bin(wide: &[u16]) -> windows::core::Result<()> {
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(FOF_NO_UI | FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE)?;
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)?;
        let sink: IFileOperationProgressSink = RecycleOnly.into();
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations()
    }
}

// Without a window to ask in, the shell deletes for good what it cannot recycle. It says so
// beforehand by leaving the recycle flag off, and refusing the item there stops it.
#[implement(IFileOperationProgressSink)]
struct RecycleOnly;

impl IFileOperationProgressSink_Impl for RecycleOnly_Impl {
    fn PreDeleteItem(&self, flags: u32, _item: Ref<IShellItem>) -> windows::core::Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            return Err(E_ABORT.into());
        }
        Ok(())
    }

    // The rest of the interface has nothing to decide.
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _result: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _total: u32, _so_far: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}
