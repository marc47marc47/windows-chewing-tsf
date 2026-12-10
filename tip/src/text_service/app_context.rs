//! Reads the text before the cursor so the domain rules (`chewing_tip_core::domain`) can tell
//! what the user is writing, for example Rust code.
//!
//! The text is only scanned for keywords and then dropped: it is never logged or stored, and
//! password fields (input scope `IS_PASSWORD`) are skipped.

use std::{cell::RefCell, mem::ManuallyDrop, ptr, rc::Rc, slice};

use windows::Win32::{
    System::Com::CoTaskMemFree,
    UI::TextServices::{
        GUID_PROP_INPUTSCOPE, ITfContext, ITfEditSession, ITfEditSession_Impl, ITfInputScope,
        ITfRange, IS_PASSWORD, InputScope, TF_ANCHOR_START, TF_DEFAULT_SELECTION, TF_SELECTION,
    },
};
use windows_core::{IUnknown, Interface, Result, implement};

/// How many characters before the cursor are read.
pub(super) const MAX_CHARS: usize = 200;

/// Read-only edit session that stores the text before the cursor in `out`.
///
/// `out` stays `None` when the application does not expose its text, the document is empty or
/// the field is a password field.
#[implement(ITfEditSession)]
pub(super) struct PrecedingText {
    context: ITfContext,
    out: Rc<RefCell<Option<String>>>,
}

impl PrecedingText {
    pub(super) fn new(context: ITfContext, out: Rc<RefCell<Option<String>>>) -> PrecedingText {
        PrecedingText { context, out }
    }
}

impl ITfEditSession_Impl for PrecedingText_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        let mut selection = [TF_SELECTION::default(); 1];
        let mut selection_len = 0;
        let result = unsafe {
            self.context
                .GetSelection(
                    ec,
                    TF_DEFAULT_SELECTION,
                    &mut selection,
                    &mut selection_len,
                )
                .and_then(|()| match selection[0].range.as_ref() {
                    Some(caret) => read_before(&self.context, ec, caret),
                    None => Ok(None),
                })
        };
        // GetSelection hands us a reference that must be released
        let [TF_SELECTION { range, .. }] = selection;
        ManuallyDrop::into_inner(range);
        // lengths only: the text itself is never logged
        match &result {
            Ok(Some(text)) => log::debug!(chars = text.chars().count(); "domain: read text before cursor"),
            Ok(None) => log::debug!("domain: no text before cursor (empty, password field or not exposed)"),
            Err(error) => log::debug!("domain: reading text before cursor failed: {error}"),
        }
        *self.out.borrow_mut() = result?;
        Ok(())
    }
}

/// Text in the `MAX_CHARS` characters before `caret`, or `None` for password fields.
fn read_before(context: &ITfContext, ec: u32, caret: &ITfRange) -> Result<Option<String>> {
    if is_password(context, ec, caret) {
        return Ok(None);
    }
    unsafe {
        let range = caret.Clone()?;
        range.Collapse(ec, TF_ANCHOR_START)?;
        let mut moved = 0;
        range.ShiftStart(ec, -(MAX_CHARS as i32), &mut moved, ptr::null())?;
        if moved == 0 {
            return Ok(None);
        }
        let mut buf = [0u16; MAX_CHARS];
        let mut got = 0u32;
        range.GetText(ec, 0, &mut buf, &mut got)?;
        Ok(Some(String::from_utf16_lossy(&buf[..(got as usize).min(MAX_CHARS)])))
    }
}

/// True when the field declares the `IS_PASSWORD` input scope.
fn is_password(context: &ITfContext, ec: u32, range: &ITfRange) -> bool {
    unsafe {
        let Ok(prop) = context.GetProperty(&GUID_PROP_INPUTSCOPE) else {
            return false;
        };
        let Ok(value) = prop.GetValue(ec, range) else {
            return false;
        };
        let Ok(unknown) = IUnknown::try_from(&value) else {
            return false;
        };
        let Ok(scope) = unknown.cast::<ITfInputScope>() else {
            return false;
        };
        let mut scopes: *mut InputScope = ptr::null_mut();
        let mut count = 0u32;
        if scope.GetInputScopes(&mut scopes, &mut count).is_err() || scopes.is_null() {
            return false;
        }
        let password = slice::from_raw_parts(scopes, count as usize)
            .iter()
            .any(|s| *s == IS_PASSWORD);
        CoTaskMemFree(Some(scopes as *const _));
        password
    }
}
