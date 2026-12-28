//! The designer of the screens (`.gform`), shared by Glove Forms (`gforms`) and the tab of a
//! `.gform` in Glove Code: [`Studio`] (the palette, the tree, the screen with its rules, the
//! attributes), the edits in the text ([`edit`]) and the colors of the XML ([`xml`]).

pub mod edit;
pub mod studio;
pub mod xml;

pub use studio::{Panels, Studio, StudioEdit};
