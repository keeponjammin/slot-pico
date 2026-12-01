//! What slot hands the device to: a program of its own, which slot waits
//! for, stopped on the seated cart, and ejects the cart after.

use std::path::PathBuf;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outside {
    /// The owner's PICO-8, with a cart or Splore.
    Pico8(crate::pico8::Launch),
    /// A PortMaster port: its script in `Games/PORTS`.
    Port(PathBuf),
}
