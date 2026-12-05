//! DG-TB: the toolbar protocol file the compositor serves and the one the engine speaks are the same file.
#[test]
fn the_compositors_and_the_engines_protocol_files_are_one() {
    let ours = include_str!("../protocols/sankasi-toolbar-v1.xml");
    let theirs = include_str!("../../crates/sankasi-ui/protocols/sankasi-toolbar-v1.xml");
    assert_eq!(ours, theirs);
}
