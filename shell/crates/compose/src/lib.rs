//! The drawing side of the shell. Containers live in the system compositor, which animates
//! them on its own; what is inside them is painted with Direct2D only when it changes.
pub mod effect;
pub mod fan;
pub mod gfx;
pub mod glass;
pub mod ink;
pub mod liquid;
pub mod painter;
pub mod parts;
pub mod play;
pub mod stained;
pub mod thumbs;

pub use gfx::{Gfx, Layer};
pub use glass::{Backdrop, Glass, GlassStyle, Shape};
pub use liquid::Liquid;
pub use painter::{Align, Bitmap, Painter, TextStyle};
pub use thumbs::Thumbs;
