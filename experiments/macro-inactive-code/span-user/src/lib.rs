//! Open this file in an editor with rust-analyzer and note which lines it
//! fades. All code here is active on the host except `Control::inactive`.
//! See the README for what to report.

#![no_std]

/// Control: hand-written code behind a disabled cfg. An editor that shows
/// inactive code fades this function.
pub struct Control;

impl Control {
    #[cfg(target_arch = "riscv32")]
    pub fn inactive() -> u32 {
        0
    }

    pub fn active() -> u32 {
        1
    }
}

/// Case A: the inactive item reuses the method name tokens with their
/// source spans.
pub struct AuthorSpans;

#[span_macros::author_spans]
impl AuthorSpans {
    pub fn first() -> u32 {
        1
    }

    pub fn second() -> u32 {
        2
    }

    pub fn third() -> u32 {
        3
    }
}

/// Case B: as case A, but the copied tokens have the call-site span.
pub struct CallSiteSpans;

#[span_macros::call_site_spans]
impl CallSiteSpans {
    pub fn first() -> u32 {
        1
    }

    pub fn second() -> u32 {
        2
    }

    pub fn third() -> u32 {
        3
    }
}

/// Case C: as case A, plus `#[allow(rust_analyzer::inactive_code)]` on the
/// inactive item.
pub struct AllowInactive;

#[span_macros::allow_inactive]
impl AllowInactive {
    pub fn first() -> u32 {
        1
    }

    pub fn second() -> u32 {
        2
    }

    pub fn third() -> u32 {
        3
    }
}
