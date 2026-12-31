//! Pictures of the model, supplied by the application.

/// Makes pictures of the model.
///
/// The server calls it from a worker thread, not from the application thread. An implementation
/// that needs the window thread (for example to render with the GPU) must hand the work over
/// itself and wait for the answer; it should answer within the request time limit.
pub trait PictureSource: Send + Sync + 'static {
    /// The names of the views that exist, for example `iso`, `front`, `top`, `right`. The first one
    /// is the default.
    fn views(&self) -> Vec<String>;

    /// A PNG file of the model seen from `view`, `width` x `height` pixels. `Err` holds a reason
    /// that is shown to the agent.
    fn render(&self, view: &str, width: u32, height: u32) -> Result<Vec<u8>, String>;
}
