//! The print dialog (docs/design/print-dialog.md): `view` holds what is chosen and which control has the keyboard, `layout` turns it into
//! the controls with their rectangles and accessible roles, `paint` draws them.
pub mod a11y;
pub mod layout;
pub mod paint;
pub mod view;
pub mod window;
#[cfg(test)]
mod bl5172_tests;
