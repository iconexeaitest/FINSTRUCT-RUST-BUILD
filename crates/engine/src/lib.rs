//! FinStruct calculation engine. Pure functions: no database, no clock, no network.
pub mod assets;
pub mod books;
pub mod calc;
pub mod cashflow;
pub mod checks;
mod disclosures;
pub mod facts;
pub mod group;
pub mod master;
pub mod money;
mod more;
pub mod notes;
mod plain;
pub mod statements;
pub mod tb;
pub mod workings;
pub mod wtb;

pub use books::{Books, Entry, EntryLine, Ledger, Look, Moves, Reclass};
pub use master::{Category, Format, Master};
pub use money::{Paise, Unit};
pub use more::{paid_until, CONTINGENT};
pub use notes::Table;
pub use statements::{behind, build, cash_behind, Line, Pack, RowKind, Sheet, Term};
