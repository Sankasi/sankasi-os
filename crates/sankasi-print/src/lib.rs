//! Printing, without a cupsd to hand: an IPP/1.1 client for CUPS (over its socket or TCP), the print dialog's model (BL2471, BL2474: the
//! printers CUPS knows within 2 s, the paper size and orientation a printer defaults to, the empty state, whether Print is allowed) and
//! the print queue's model (BL2472: jobs with id, document, owner, pages and state; cancelling one). No drawing here: the windows that
//! show these follow the design specs.
pub mod dialog;
#[doc(hidden)]
pub mod fake;
pub mod ipp;
pub mod ppd;
pub mod queue;
