// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 David Nunes-Childs
//! Where the time goes, for the measurements (stress_tests.rs): `let _t = prof::span("path");` adds the time until it
//! is dropped to that name's total. Outside the tests it is nothing at all.
#[cfg(test)]
thread_local! {
    static TOTALS: std::cell::RefCell<std::collections::BTreeMap<&'static str, (f64, u64)>> = Default::default();
}

#[cfg(test)]
pub(crate) struct Span(&'static str, std::time::Instant);
#[cfg(test)]
impl Drop for Span {
    fn drop(&mut self) {
        let ms = self.1.elapsed().as_secs_f64() * 1e3;
        TOTALS.with(|t| {
            let mut t = t.borrow_mut();
            let e = t.entry(self.0).or_default();
            (e.0, e.1) = (e.0 + ms, e.1 + 1);
        });
    }
}
#[cfg(test)]
pub(crate) fn span(name: &'static str) -> Span {
    Span(name, std::time::Instant::now())
}
/// The totals since the last call (name, milliseconds, calls), and none kept.
#[cfg(test)]
pub(crate) fn take() -> Vec<(&'static str, f64, u64)> {
    TOTALS.with(|t| std::mem::take(&mut *t.borrow_mut()).into_iter().map(|(k, v)| (k, v.0, v.1)).collect())
}

#[cfg(not(test))]
pub(crate) struct Span;
#[cfg(not(test))]
#[inline(always)]
pub(crate) fn span(_: &'static str) -> Span {
    Span
}
