//! The server's text of a refused channel, for the opener (podssh's patch,
//! vendor/patches/russh/). RFC 4254, section 5.1, sends a code and a text;
//! russh gave the opener `Error::ChannelOpenFailure` with the code alone,
//! and that type cannot carry more without breaking each match on it. An
//! open run inside [`with_open_failure_text`] gets the text beside its
//! output: the waiter of the open keeps it in the scope of the future that
//! is being polled, as a task-local would, with no need of tokio's `rt`
//! (absent on wasm32).

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

thread_local! {
    /// The scope of the future that this thread polls: `None` outside any,
    /// `Some(None)` in one where no refusal came yet.
    static SCOPE: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
}

/// Keeps `text` in the scope being polled, if any: the waiter of an open
/// calls it right before it returns the refusal.
pub(crate) fn keep(text: String) {
    SCOPE.with(|scope| {
        if let Some(slot) = scope.borrow_mut().as_mut() {
            *slot = Some(text);
        }
    });
}

/// Runs `open` (a `channel_open_*` of a [`Handle`](super::Handle)) and
/// gives, beside its output, the server's text of the last refusal that an
/// open inside it met: `None` where none was refused. The text is the
/// server's, as it sent it: the caller makes it safe before it prints it.
pub async fn with_open_failure_text<F: Future>(open: F) -> (F::Output, Option<String>) {
    Scoped {
        inner: Box::pin(open),
        slot: Some(None),
    }
    .await
}

/// A future that opens its own scope around each poll of `inner`.
struct Scoped<F: Future> {
    inner: Pin<Box<F>>,
    slot: Option<Option<String>>,
}

/// Puts the outer scope back and takes this one's slot out, also where
/// the inner poll panics.
struct Restore<'a> {
    outer: Option<Option<String>>,
    slot: &'a mut Option<Option<String>>,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        let outer = std::mem::take(&mut self.outer);
        *self.slot = SCOPE.with(|scope| scope.replace(outer));
    }
}

impl<F: Future> Future for Scoped<F> {
    type Output = (F::Output, Option<String>);

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        // `Scoped` is Unpin: its future is boxed.
        let this = self.get_mut();
        let polled = {
            let outer = SCOPE.with(|scope| scope.replace(this.slot.take()));
            let _restore = Restore {
                outer,
                slot: &mut this.slot,
            };
            this.inner.as_mut().poll(cx)
        };
        match polled {
            Poll::Ready(out) => Poll::Ready((out, this.slot.take().flatten())),
            Poll::Pending => Poll::Pending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Polls `f` to its end with a waker that does nothing: each future here
    /// is ready, or pending once and woken at once.
    fn run<F: Future>(f: F) -> F::Output {
        let mut f = Box::pin(f);
        let mut cx = Context::from_waker(std::task::Waker::noop());
        loop {
            if let Poll::Ready(out) = f.as_mut().poll(&mut cx) {
                return out;
            }
        }
    }

    /// Pending once, then ready: the scope must hold across polls.
    struct Once(bool);

    impl Future for Once {
        type Output = ();
        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
            if self.0 {
                return Poll::Ready(());
            }
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }

    #[test]
    fn a_refusal_s_text_reaches_its_own_scope_alone() {
        // Kept after a pending poll, as a waiter keeps it.
        let (out, text) = run(with_open_failure_text(async {
            Once(false).await;
            keep("podssh serve: no forward".into());
            7
        }));
        assert_eq!((out, text.as_deref()), (7, Some("podssh serve: no forward")));
        // No refusal: no text.
        assert_eq!(run(with_open_failure_text(async { 1 })), (1, None));
        // Outside any scope the text goes nowhere, and no later scope gets it.
        keep("stray".into());
        assert_eq!(run(with_open_failure_text(async {})), ((), None));
        // A scope inside another keeps its own text; the outer one, its own.
        let ((inner, outer_before), outer) = run(with_open_failure_text(async {
            keep("outer".into());
            let before = SCOPE.with(|s| s.borrow().clone());
            let inner = with_open_failure_text(async {
                Once(false).await;
                keep("inner".into());
            })
            .await;
            (inner, before)
        }));
        assert_eq!(inner, ((), Some("inner".to_string())));
        assert_eq!(outer_before, Some(Some("outer".to_string())));
        assert_eq!(outer.as_deref(), Some("outer"));
        // Each scope closed: the thread holds none.
        assert!(SCOPE.with(|s| s.borrow().is_none()));
    }
}
