// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2026 Kan-Ru Chen

use std::{
    ffi::{c_int, c_void},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use logforth::record::{Level, LevelFilter};
use windows::Win32::System::{
    Com::{CoLockObjectExternal, IClassFactory, IClassFactory_Impl},
    Console::{ATTACH_PARENT_PROCESS, AttachConsole},
};
use windows::Win32::{Foundation::TRUE, System::SystemServices::DLL_PROCESS_ATTACH};
use windows::core::{
    BOOL, ComObjectInner, ComObjectInterface, GUID, HRESULT, IUnknown, Interface, Ref, Result,
    implement,
};

use crate::{
    logging::{self, WinDbg},
    text_service::TextService,
};

pub(crate) static G_HINSTANCE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn schedule_update_check() {
    use windows::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
    };
    use windows::core::PCWSTR;

    static RUNNING: AtomicBool = AtomicBool::new(false);
    static MODULE_PINNED: OnceLock<bool> = OnceLock::new();
    // Called for every activation in every application: do not even start a thread when the
    // last check is recent.
    if !chewing_tip_core::update::update_check_due() {
        return;
    }
    if RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }

    // The worker can outlive the TSF service that started it.
    let pinned = MODULE_PINNED.get_or_init(|| unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            PCWSTR(schedule_update_check as *const () as *const u16),
            &mut Default::default(),
        )
        .is_ok()
    });
    if !pinned {
        RUNNING.store(false, Ordering::Release);
        return;
    }

    if let Err(error) = std::thread::Builder::new()
        .name("chewing-update".into())
        .spawn(|| {
            chewing_tip_core::update::check_for_update();
            RUNNING.store(false, Ordering::Release);
        })
    {
        RUNNING.store(false, Ordering::Release);
        log::error!("Unable to start update check: {error}");
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(
    hmodule: *mut c_void,
    ul_reason_for_call: u32,
    _reserved: *const c_void,
) -> c_int {
    if let DLL_PROCESS_ATTACH = ul_reason_for_call {
        let g_hinstance = G_HINSTANCE.load(Ordering::Relaxed);
        if g_hinstance == 0 {
            G_HINSTANCE.store(hmodule as usize, Ordering::Relaxed);
            let debugger = logging::is_debugger_present();
            let file_log = if logging::debug_log_enabled() { logging::FileLog::open() } else { None };
            if debugger || file_log.is_some() {
                if debugger {
                    unsafe {
                        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
                    }
                }
                let verbose = cfg!(debug_assertions) || file_log.is_some();
                logforth::starter_log::builder()
                    .dispatch(|d| {
                        let mut d = d
                            .filter(if verbose {
                                LevelFilter::MoreSevereEqual(Level::Debug)
                            } else {
                                LevelFilter::MoreSevereEqual(Level::Info)
                            })
                            .append(WinDbg::default());
                        if debugger {
                            d = d.append(logforth::append::Stderr::default());
                        }
                        if let Some(f) = file_log {
                            d = d.append(f);
                        }
                        d
                    })
                    .apply();
            }
            // A panic that reaches a COM method aborts the host application; leave at least
            // its message and location in the log.
            std::panic::set_hook(Box::new(|info| {
                log::error!("panic: {info}");
            }));
            log::info!("chewing_tip.dll loaded");
        }
    }
    TRUE.0
}

#[unsafe(no_mangle)]
extern "system" fn DllGetClassObject(
    _rclsid: *const c_void,
    riid: *const GUID,
    ppv_obj: *mut *mut c_void,
) -> HRESULT {
    let factory: IUnknown = CClassFactory::new().into_object().into_interface();
    unsafe { factory.query(riid, ppv_obj) }
}

#[implement(IClassFactory)]
struct CClassFactory;

impl CClassFactory {
    fn new() -> CClassFactory {
        CClassFactory
    }
}

impl IClassFactory_Impl for CClassFactory_Impl {
    fn CreateInstance(
        &self,
        _punkouter: Ref<'_, IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        let text_service: IUnknown = TextService::new().into_object().into_interface();
        unsafe {
            text_service.query(riid, ppvobject).ok()?;
        }
        Ok(())
    }

    fn LockServer(&self, flock: BOOL) -> Result<()> {
        unsafe { CoLockObjectExternal(self.as_interface_ref(), flock.as_bool(), true) }
    }
}
