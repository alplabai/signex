//! Completion-style replies (ADR-0006, "The effect contract (N10)"). Every
//! driven-port method takes a `Reply<T>` and returns nothing; the effect gets
//! exactly one completion, its value or `Lost`.

/// The effect's reply was dropped unsent: the work never answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lost;

/// The effect names an optional port the shell did not install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported;

type Post<T> = Box<dyn FnOnce(Result<T, Lost>) + Send>;

/// The one answer to one port call. `send` posts the value. A reply dropped
/// unsent posts `Lost`: the reply is its own drop ticket, so it travels with
/// the work and posts wherever the work is dropped (never sent, a closure
/// that never ran, a panic that unwound through it). Either way the post
/// runs exactly once.
pub struct Reply<T> {
    post: Option<Post<T>>,
}

impl<T> Reply<T> {
    /// `post` receives the completion; the runner hands it on to `complete`.
    pub fn new(post: impl FnOnce(Result<T, Lost>) + Send + 'static) -> Self {
        Self {
            post: Some(Box::new(post)),
        }
    }

    pub fn send(mut self, value: T) {
        if let Some(post) = self.post.take() {
            post(Ok(value));
        }
    }
}

impl<T> Drop for Reply<T> {
    fn drop(&mut self) {
        if let Some(post) = self.post.take() {
            post(Err(Lost));
        }
    }
}

#[cfg(test)]
mod tests;
