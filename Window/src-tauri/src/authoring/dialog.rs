//! 사용자가 확인한 네이티브 파일 열기·저장 대화상자. IPC로 받은 경로는 쓰지 않는다.
use crate::error::{AppError, AppResult};
use std::path::PathBuf;

fn failure() -> AppError {
    AppError::new(
        "FileReadFailure",
        "파일 선택을 완료하지 못했어요. 다시 시도해주세요.",
        true,
    )
}

/// 전용 STA 스레드에서 호출한다. `save_name`이 있으면 저장 대화상자, 없으면 열기 대화상자다. 취소하면 None.
pub fn pick_file(owner: isize, save_name: Option<String>) -> AppResult<Option<PathBuf>> {
    use windows::{
        core::{w, HSTRING, PCWSTR},
        Win32::{
            Foundation::HWND,
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
            },
            UI::Shell::{
                Common::COMDLG_FILTERSPEC, FileOpenDialog, FileSaveDialog, IFileDialog,
                IFileOpenDialog, IFileSaveDialog, FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST,
                FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH,
            },
        },
    };
    use windows::core::Interface;
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    let path = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|_| failure())?;
        let _apartment = Apartment;
        let dialog: IFileDialog = match &save_name {
            Some(name) => {
                let save: IFileSaveDialog =
                    CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)
                        .map_err(|_| failure())?;
                save.SetOptions(
                    FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_OVERWRITEPROMPT | FOS_DONTADDTORECENT,
                )
                .map_err(|_| failure())?;
                let name = HSTRING::from(name.as_str());
                save.SetFileName(PCWSTR(name.as_ptr())).map_err(|_| failure())?;
                save.SetDefaultExtension(w!("json")).map_err(|_| failure())?;
                save.SetTitle(w!("학습 자료 저장")).map_err(|_| failure())?;
                save.cast().map_err(|_| failure())?
            }
            None => {
                let open: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                        .map_err(|_| failure())?;
                open.SetOptions(
                    FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST | FOS_DONTADDTORECENT,
                )
                .map_err(|_| failure())?;
                open.SetTitle(w!("학습 자료 파일 열기")).map_err(|_| failure())?;
                open.cast().map_err(|_| failure())?
            }
        };
        dialog
            .SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: w!("JSON 학습 자료"),
                pszSpec: w!("*.json"),
            }])
            .map_err(|_| failure())?;
        if let Err(error) = dialog.Show(Some(HWND(owner as *mut std::ffi::c_void))) {
            if error.code().0 == 0x800704c7u32 as i32 {
                return Ok(None);
            }
            return Err(failure());
        }
        let item = dialog.GetResult().map_err(|_| failure())?;
        let raw = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(|_| failure())?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const std::ffi::c_void));
        path.map_err(|_| failure())?
    };
    Ok(Some(PathBuf::from(path)))
}
