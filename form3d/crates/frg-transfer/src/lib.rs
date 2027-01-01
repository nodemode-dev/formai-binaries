//! Ability transfer: a body keeps its own surface and takes over what another body can do. `Fit` finds which place of
//! the source each place of the target is; `Fit::carry` gives the target the source's change of shape, bones and all;
//! `Fit::field` gives it any other move of the source's skin.

mod carry;
mod fit;
mod form;
mod hang;
mod lips;
mod seen;
mod tree;
mod volume;

pub use carry::{Before, Carried};
pub use fit::{Bone, Fit, Tie};
pub use form::{normals, weld, Beside, Form, Row, BONES};
pub use hang::{Hang, Hung};
pub use lips::{lips, Lips, LOWER, UPPER};
pub use tree::{Near, Tree};
pub use volume::{Bend, Bends, Moves};
