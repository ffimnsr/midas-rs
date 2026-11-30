//! UP/DOWN SQL emission for plans.
//!
//! The UP and DOWN emitters live in their own modules and share the
//! statement helpers in `helpers`.

mod down;
mod helpers;
mod up;

use self::down::emit_down;
use self::up::emit_up;
use crate::schema::plan::Plan;

/// Emit the UP SQL for a plan.
pub fn up(plan: &Plan) -> String {
  let mut out = String::new();
  for change in plan.changes() {
    emit_up(&mut out, change);
  }
  out
}

/// Emit the DOWN SQL for a plan.
pub fn down(plan: &Plan) -> String {
  let mut out = String::new();
  for change in plan.changes().iter().rev() {
    emit_down(&mut out, change);
  }
  out
}

/// Emit a complete migration body with `-- !UP` and `-- !DOWN` markers.
pub fn migration(plan: &Plan) -> String {
  let mut out = String::from("-- !UP\n");
  if plan.requires_no_transaction() {
    out.push_str("-- no-transaction\n");
  }
  out.push_str(&up(plan));
  out.push_str("-- !DOWN\n");
  out.push_str(&down(plan));
  out
}
