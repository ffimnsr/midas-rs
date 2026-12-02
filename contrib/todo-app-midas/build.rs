fn main() {
  // `midas::migrate!` embeds the SQL files at compile time.
  println!("cargo:rerun-if-changed=migrations");
  println!("cargo:rerun-if-changed=schema.midas");
}
