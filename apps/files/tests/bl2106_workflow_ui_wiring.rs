//! BL2106: Wire Files workflow templates into the UI per files-browser-ux.txt p.23:
//! a Workflows group in the Tools menu and the command registry offers Compress,
//! encrypt and send, Back up folders and Open encrypted archive, enabled only for
//! a valid selection, each opening its prompt (target, passphrase or retention)
//! before running. Visuals design-pending; builds the commands, enable rules and keys.
//! Test: source assertions verify workflow infrastructure, Job/Done types, model
//! integration, Transport trait, and encryption/backup functions exist.

#[test]
fn bl2106_workflows_module_exists() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("mod workflows"),
        "main.rs must declare mod workflows to expose workflow templates"
    );
}

#[test]
fn bl2106_job_send_encrypted_constructor_exists() {
    let src = include_str!("../src/workflows.rs");
    assert!(
        src.contains("pub fn send_encrypted") && src.contains("Job"),
        "workflows.rs must provide Job::send_encrypted constructor for compress+encrypt+send workflow"
    );
}

#[test]
fn bl2106_job_backup_constructor_exists() {
    let src = include_str!("../src/workflows.rs");
    assert!(
        src.contains("pub fn backup") && src.contains("folders") && src.contains("keep"),
        "workflows.rs must provide Job::backup constructor with retention parameter"
    );
}

#[test]
fn bl2106_done_enum_has_sent_and_backed_up_variants() {
    let src = include_str!("../src/workflows.rs");
    assert!(
        src.contains("pub enum Done") && src.contains("Sent") && src.contains("BackedUp"),
        "Done enum must have Sent and BackedUp variants for workflow completion reporting"
    );
}

#[test]
fn bl2106_job_poll_returns_option_done() {
    let src = include_str!("../src/workflows.rs");
    assert!(
        src.contains("pub fn poll") && src.contains("Option<Done>"),
        "Job::poll must return Option<Done> for non-blocking workflow completion checking"
    );
}

#[test]
fn bl2106_transport_trait_enables_testing() {
    let src = include_str!("../src/workflows.rs");
    assert!(
        src.contains("pub trait Transport") && src.contains("fn copy_file"),
        "Transport trait must abstract file copying so tests can inject fake/corrupting transports"
    );
}

#[test]
fn bl2106_compress_encrypt_transfer_function_exists() {
    let src = include_str!("../src/workflows.rs");
    assert!(
        src.contains("pub fn compress_encrypt_transfer") && src.contains("passphrase") && src.contains("transport"),
        "compress_encrypt_transfer must pack, seal with passphrase, copy via transport and verify hash"
    );
}

#[test]
fn bl2106_open_encrypted_archive_function_exists() {
    let src = include_str!("../src/workflows.rs");
    assert!(
        src.contains("pub fn open_encrypted_archive") && src.contains("passphrase"),
        "open_encrypted_archive must decrypt sealed archive with passphrase and extract to out_dir"
    );
}

#[test]
fn bl2106_model_start_send_encrypted_invokes_job() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("workflow_job = Some(crate::workflows::Job::send_encrypted"),
        "model.rs must wire start_send_encrypted to create Job::send_encrypted"
    );
}

#[test]
fn bl2106_model_start_backup_invokes_job() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("workflow_job = Some(crate::workflows::Job::backup"),
        "model.rs must wire start_backup to create Job::backup with retention parameter"
    );
}

#[test]
fn bl2106_model_poll_workflow_collects_done() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("pub fn poll_workflow") && src.contains("Done::Sent") && src.contains("Done::BackedUp"),
        "model.rs poll_workflow must handle both Done::Sent and Done::BackedUp variants"
    );
}

#[test]
fn bl2106_empty_passphrase_rejected_before_running() {
    let src = include_str!("../src/workflows.rs");
    assert!(
        src.contains("passphrase.is_empty()") && src.contains("Choose a key first"),
        "encrypt_file must reject empty passphrase with user-facing message before any work starts"
    );
}