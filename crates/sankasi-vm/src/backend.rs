//! BL5271: QEMU/KVM backend — spawns and manages QEMU processes with KVM
//! acceleration, UEFI/OVMF, swtpm, virtio devices, and qcow2 snapshots.

use crate::{VmConfig, VmError, VmId, VmInfo, VmResult, VmState};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

/// Paths to host resources required by the backend.
#[derive(Clone, Debug)]
pub struct HostPaths {
 /// QEMU binary (e.g. /usr/bin/qemu-system-x86_64).
 pub qemu: PathBuf,
 /// OVMF firmware code file.
 pub ovmf_code: PathBuf,
 /// OVMF vars template (copied per-VM for mutable EFI state).
 pub ovmf_vars_template: PathBuf,
 /// swtpm binary.
 pub swtpm: PathBuf,
 /// qemu-img binary.
 pub qemu_img: PathBuf,
 /// virtio-win driver ISO (auto-detected if present).
 pub virtio_iso: Option<PathBuf>,
}

impl HostPaths {
 /// Auto-detect host paths from standard locations.
 pub fn detect() -> VmResult<Self> {
 let qemu = find_binary("qemu-system-x86_64")?;
 let ovmf_code = find_ovmf_code()?;
 let ovmf_vars_template = find_ovmf_vars()?;
 let swtpm = find_binary("swtpm").unwrap_or_else(|_| PathBuf::from("/usr/bin/swtpm"));
 let qemu_img = find_binary("qemu-img").unwrap_or_else(|_| PathBuf::from("/usr/bin/qemu-img"));
 let virtio_iso = find_virtio_iso();
 Ok(Self {
 qemu,
 ovmf_code,
 ovmf_vars_template,
 swtpm,
 qemu_img,
 virtio_iso,
 })
 }
}

fn find_binary(name: &str) -> VmResult<PathBuf> {
 for dir in &["/usr/bin", "/usr/local/bin", "/bin"] {
 let p = PathBuf::from(dir).join(name);
 if p.exists() {
 return Ok(p);
 }
 }
 Err(VmError::Qemu(format!("{name} not found in PATH")))
}

fn find_ovmf_code() -> VmResult<PathBuf> {
 for candidate in &[
 "/usr/share/OVMF/OVMF_CODE.secboot.fd",
 "/usr/share/OVMF/OVMF_CODE.fd",
 "/usr/share/edk2/ovmf/OVMF_CODE.secboot.fd",
 "/usr/share/edk2/ovmf/OVMF_CODE.fd",
 "/usr/share/qemu/OVMF_CODE.fd",
 ] {
 let p = PathBuf::from(candidate);
 if p.exists() {
 return Ok(p);
 }
 }
 Err(VmError::Qemu(
 "OVMF firmware not found; install ovmf or edk2-ovmf".to_string(),
 ))
}

fn find_ovmf_vars() -> VmResult<PathBuf> {
 for candidate in &[
 "/usr/share/OVMF/OVMF_VARS.fd",
 "/usr/share/edk2/ovmf/OVMF_VARS.fd",
 "/usr/share/qemu/OVMF_VARS.fd",
 ] {
 let p = PathBuf::from(candidate);
 if p.exists() {
 return Ok(p);
 }
 }
 Err(VmError::Qemu("OVMF_VARS template not found".to_string()))
}

fn find_virtio_iso() -> Option<PathBuf> {
 for candidate in &[
 "/usr/share/virtio-win/virtio-win.iso",
 "/usr/share/drivers/virtio-win.iso",
 ] {
 let p = PathBuf::from(candidate);
 if p.exists() {
 return Some(p);
 }
 }
 None
}

/// Check whether KVM hardware acceleration is available.
pub fn check_kvm() -> VmResult<()> {
 let kvm_dev = Path::new("/dev/kvm");
 if !kvm_dev.exists() {
 return Err(VmError::KvmNotAvailable(
 "/dev/kvm does not exist; enable VT-x/AMD-V in BIOS and load the kvm module".to_string(),
 ));
 }
 // Try opening for read/write to verify permissions.
 match std::fs::OpenOptions::new().read(true).write(true).open(kvm_dev) {
 Ok(_) => Ok(()),
 Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Err(VmError::KvmNotAvailable(
 format!("/dev/kvm exists but is not accessible ({e}); add user to kvm group or fix udev rules"),
 )),
 Err(e) => Err(VmError::KvmNotAvailable(format!(
 "/dev/kvm cannot be opened ({e}); kernel module may not be loaded"
 ))),
 }
}

/// A running QEMU process handle.
struct RunningVm {
 child: Child,
 pid: u32,
 state: VmState,
}

/// The VM manager holds all known VMs and their runtime state.
pub struct VmManager {
 hosts: HostPaths,
 vms: Arc<Mutex<HashMap<VmId, VmEntry>>>,
}

struct VmEntry {
 config: VmConfig,
 state: VmState,
 running: Option<RunningVm>,
}

impl VmManager {
 /// Create a new VM manager with auto-detected host paths.
 pub async fn new() -> VmResult<Self> {
 let hosts = HostPaths::detect()?;
 Ok(Self {
 hosts,
 vms: Arc::new(Mutex::new(HashMap::new())),
 })
 }

 /// Create a new VM with the given configuration. Returns the assigned ID.
 pub async fn create_vm(&self, mut config: VmConfig) -> VmResult<VmId> {
 let id = uuid::Uuid::new_v4().to_string();

 // Create the qcow2 disk image if it doesn't exist.
 if !config.disk_path.exists() {
 self.create_disk(&config.disk_path, config.disk_size_gib).await?;
 }

 let entry = VmEntry {
 config: config.clone(),
 state: VmState::Stopped,
 running: None,
 };
 self.vms.lock().await.insert(id.clone(), entry);
 tracing::info!("BL5271: created VM {id} ({})", config.name);
 Ok(id)
 }

 /// Create a qcow2 disk image.
 async fn create_disk(&self, path: &Path, size_gib: u32) -> VmResult<()> {
 if let Some(parent) = path.parent() {
 std::fs::create_dir_all(parent)?;
 }
 let output = Command::new(&self.hosts.qemu_img)
 .args(["create", "-f", "qcow2"])
 .arg(path)
 .arg(format!("{}G", size_gib))
 .output()
 .await
 .map_err(|e| VmError::Disk(format!("qemu-img create failed: {e}")))?;
 if !output.status.success() {
 let stderr = String::from_utf8_lossy(&output.stderr);
 return Err(VmError::Disk(format!("qemu-img create: {stderr}")));
 }
 Ok(())
 }

 /// Start a VM. Spawns QEMU with KVM, UEFI, TPM, and virtio devices.
 pub async fn start_vm(&self, id: &str) -> VmResult<()> {
 let mut vms = self.vms.lock().await;
 let entry = vms.get_mut(id).ok_or_else(|| VmError::NotFound(id.to_string()))?;

 if entry.state == VmState::Running {
 return Err(VmError::AlreadyRunning(id.to_string()));
 }

 // Verify KVM before launching.
 check_kvm()?;

 let args = self.build_qemu_args(&entry.config, id)?;
 tracing::info!("BL5271: starting VM {id}: {:?} {:?}", self.hosts.qemu, args);

 let child = Command::new(&self.hosts.qemu)
 .args(&args)
 .stdin(Stdio::null())
 .stdout(Stdio::null())
 .stderr(Stdio::null())
 .spawn()
 .map_err(|e| VmError::Qemu(format!("failed to spawn QEMU: {e}")))?;

 let pid = child.id().unwrap_or(0);
 entry.running = Some(RunningVm {
 child,
 pid,
 state: VmState::Running,
 });
 entry.state = VmState::Running;
 tracing::info!("BL5271: VM {id} started with PID {pid}");
 Ok(())
 }

 /// Build the QEMU command-line arguments for a VM.
 fn build_qemu_args(&self, config: &VmConfig, id: &str) -> VmResult<Vec<String>> {
 let mut args = Vec::new();

 // Machine and accelerator.
 args.extend(["-machine".into(), "q35,smm=on".into()]);
 args.extend(["-accel".into(), "kvm".into()]);

 // CPU and memory.
 args.extend(["-cpu".into(), "host".into()]);
 args.extend(["-smp".into(), format!("{}", config.vcpus)]);
 args.extend(["-m".into(), format!("{}", config.ram_mib)]);

 // UEFI firmware.
 args.extend([
 "-drive".into(),
 format!("if=pflash,format=raw,readonly=on,file={}", self.hosts.ovmf_code.display()),
 ]);

 // Per-VM EFI vars (copy template to VM-specific file).
 let vm_dir = PathBuf::from("/var/lib/sankasi-vm").join(id);
 std::fs::create_dir_all(&vm_dir)?;
 let vars_path = vm_dir.join("OVMF_VARS.fd");
 if !vars_path.exists() {
 std::fs::copy(&self.hosts.ovmf_vars_template, &vars_path)?;
 }
 args.extend([
 "-drive".into(),
 format!("if=pflash,format=raw,file={}", vars_path.display()),
 ]);

 // Secure Boot global variable.
 if config.secure_boot {
 args.extend(["-global".into(), "driver=cfi.pflash01,property=secure,value=on".into()]);
 }

 // Primary disk (virtio-blk, qcow2).
 args.extend([
 "-drive".into(),
 format!(
 "file={},format=qcow2,if=virtio,cache=writeback,discard=unmap",
 config.disk_path.display()
 ),
 ]);

 // Windows install ISO (if provided).
 if let Some(ref iso) = config.install_iso {
 args.extend([
 "-cdrom".into(),
 iso.display().to_string(),
 ]);
 }

 // Virtio-win driver ISO (auto-attach if available).
 let virtio_iso = config.virtio_iso.as_ref().or(self.hosts.virtio_iso.as_ref());
 if let Some(viso) = virtio_iso {
 args.extend([
 "-drive".into(),
 format!("file={},media=cdrom,if=ide", viso.display()),
 ]);
 }

 // Network (virtio-net, user mode by default).
 args.extend([
 "-netdev".into(),
 "user,id=net0".into(),
 "-device".into(),
 "virtio-net-pci,netdev=net0".into(),
 ]);

 // Display (virtio-gpu).
 args.extend(["-vga".into(), "none".into()]);
 args.extend(["-device".into(), "virtio-gpu-pci".into()]);

 // Software TPM via swtpm socket.
 if config.tpm {
 let tpm_state = vm_dir.join("tpmstate");
 std::fs::create_dir_all(&tpm_state)?;
 let tpm_sock = vm_dir.join("swtpm.sock");
 args.extend([
 "-chardev".into(),
 format!("socket,id=chrtpm,path={}", tpm_sock.display()),
 "-tpmdev".into(),
 "emulator,id=tpm0,chardev=chrtpm".into(),
 "-device".into(),
 "tpm-tis,tpmdev=tpm0".into(),
 ]);
 }

 // Snapshot support (internal qcow2 snapshots via monitor).
 args.extend(["-monitor".into(), format!("unix:{},server,nowait", vm_dir.join("monitor.sock").display())]);

 // Name for identification.
 args.extend(["-name".into(), config.name.clone()]);

 // UUID.
 args.extend(["-uuid".into(), id.to_string()]);

 Ok(args)
 }

 /// Stop a running VM.
 pub async fn stop_vm(&self, id: &str) -> VmResult<()> {
 let mut vms = self.vms.lock().await;
 let entry = vms.get_mut(id).ok_or_else(|| VmError::NotFound(id.to_string()))?;

 if entry.state != VmState::Running && entry.state != VmState::Paused {
 return Err(VmError::NotRunning(id.to_string()));
 }

 if let Some(mut running) = entry.running.take() {
 running.child.kill().await.ok();
 running.child.wait().await.ok();
 }
 entry.state = VmState::Stopped;
 tracing::info!("BL5271: VM {id} stopped");
 Ok(())
 }

 /// Pause a running VM (freeze vCPUs).
 pub async fn pause_vm(&self, id: &str) -> VmResult<()> {
 let mut vms = self.vms.lock().await;
 let entry = vms.get_mut(id).ok_or_else(|| VmError::NotFound(id.to_string()))?;

 if entry.state != VmState::Running {
 return Err(VmError::NotRunning(id.to_string()));
 }

 // Send SIGSTOP to freeze the QEMU process.
 if let Some(ref running) = entry.running {
 unsafe {
 libc::kill(running.pid as i32, libc::SIGSTOP);
 }
 }
 entry.state = VmState::Paused;
 tracing::info!("BL5271: VM {id} paused");
 Ok(())
 }

 /// Resume a paused VM.
 pub async fn resume_vm(&self, id: &str) -> VmResult<()> {
 let mut vms = self.vms.lock().await;
 let entry = vms.get_mut(id).ok_or_else(|| VmError::NotFound(id.to_string()))?;

 if entry.state != VmState::Paused {
 return Err(VmError::NotRunning(id.to_string()));
 }

 if let Some(ref running) = entry.running {
 unsafe {
 libc::kill(running.pid as i32, libc::SIGCONT);
 }
 }
 entry.state = VmState::Running;
 tracing::info!("BL5271: VM {id} resumed");
 Ok(())
 }

 /// Save VM state to disk (hibernate). Stops the QEMU process after
 /// writing a snapshot to the qcow2 image.
 pub async fn save_vm(&self, id: &str) -> VmResult<()> {
 let mut vms = self.vms.lock().await;
 let entry = vms.get_mut(id).ok_or_else(|| VmError::NotFound(id.to_string()))?;

 if entry.state != VmState::Running && entry.state != VmState::Paused {
 return Err(VmError::NotRunning(id.to_string()));
 }

 // Create an internal snapshot in the qcow2 image.
 let snap_name = format!("saved-{}", chrono_utc_now());
 let output = Command::new(&self.hosts.qemu_img)
 .args(["snapshot", "-c", &snap_name])
 .arg(&entry.config.disk_path)
 .output()
 .await
 .map_err(|e| VmError::Disk(format!("qemu-img snapshot failed: {e}")))?;

 if !output.status.success() {
 let stderr = String::from_utf8_lossy(&output.stderr);
 return Err(VmError::Disk(format!("qemu-img snapshot: {stderr}")));
 }

 // Stop the QEMU process.
 if let Some(mut running) = entry.running.take() {
 running.child.kill().await.ok();
 running.child.wait().await.ok();
 }
 entry.state = VmState::Saved;
 tracing::info!("BL5271: VM {id} saved as snapshot '{snap_name}'");
 Ok(())
 }

 /// Get information about a VM.
 pub async fn get_vm_info(&self, id: &str) -> VmResult<VmInfo> {
 let vms = self.vms.lock().await;
 let entry = vms.get(id).ok_or_else(|| VmError::NotFound(id.to_string()))?;
 Ok(VmInfo {
 id: id.to_string(),
 config: entry.config.clone(),
 state: entry.state,
 pid: entry.running.as_ref().map(|r| r.pid),
 })
 }

 /// List all known VMs.
 pub async fn list_vms(&self) -> Vec<VmInfo> {
 let vms = self.vms.lock().await;
 vms.iter()
 .map(|(id, entry)| VmInfo {
 id: id.clone(),
 config: entry.config.clone(),
 state: entry.state,
 pid: entry.running.as_ref().map(|r| r.pid),
 })
 .collect()
 }
}

fn chrono_utc_now() -> String {
 // Simple timestamp without pulling in chrono as a dependency.
 use std::time::{SystemTime, UNIX_EPOCH};
 let secs = SystemTime::now()
 .duration_since(UNIX_EPOCH)
 .unwrap_or_default()
 .as_secs();
 format!("{secs}")
}

#[cfg(test)]
mod tests {
 use super::*;

 #[test]
 fn bl5271_check_kvm_reports_clear_error_without_device() {
 // In CI/test environments without KVM, this must produce a clear error.
 // We test the error message format rather than requiring /dev/kvm.
 let result = check_kvm();
 match result {
 Ok(()) => {
 // KVM is available on this machine — that's fine.
 }
 Err(VmError::KvmNotAvailable(msg)) => {
 assert!(
 msg.contains("/dev/kvm") || msg.contains("VT-x") || msg.contains("AMD-V"),
 "BL5271: KVM error must mention /dev/kvm or VT-x/AMD-V: {msg}"
 );
 }
 Err(e) => panic!("BL5271: expected KvmNotAvailable, got {e:?}"),
 }
 }

 #[test]
 fn bl5271_host_paths_detect_finds_qemu_or_errors() {
 let result = HostPaths::detect();
 match result {
 Ok(paths) => {
 assert!(paths.qemu.exists(), "BL5271: detected qemu must exist");
 assert!(
 paths.ovmf_code.exists(),
 "BL5271: detected OVMF code must exist"
 );
 }
 Err(VmError::Qemu(msg)) => {
 // Acceptable in environments without QEMU installed.
 assert!(
 msg.contains("not found") || msg.contains("OVMF"),
 "BL5271: detection error must be descriptive: {msg}"
 );
 }
 Err(e) => panic!("BL5271: unexpected error type: {e:?}"),
 }
 }

 #[tokio::test]
 async fn bl5271_create_vm_makes_qcow2_disk() {
 let tmp = tempfile::tempdir().expect("tempdir");
 let disk = tmp.path().join("test.qcow2");

 // Skip if qemu-img isn't available.
 let qemu_img = find_binary("qemu-img");
 if qemu_img.is_err() {
 return;
 }

 let mgr = VmManager::new().await;
 if mgr.is_err() {
 return; // No QEMU/OVMF in this environment.
 }
 let mgr = mgr.unwrap();

 let config = VmConfig {
 name: "test-vm".to_string(),
 disk_path: disk.clone(),
 disk_size_gib: 1,
 ..VmConfig::default()
 };
 let id = mgr.create_vm(config).await.expect("create_vm");
 assert!(!id.is_empty(), "BL5271: VM ID must not be empty");
 assert!(disk.exists(), "BL5271: qcow2 disk must be created");

 // Verify it's actually a qcow2 image.
 let output = Command::new(mgr.hosts.qemu_img.clone())
 .args(["info", "--output=json"])
 .arg(&disk)
 .output()
 .await
 .expect("qemu-img info");
 let info = String::from_utf8_lossy(&output.stdout);
 assert!(
 info.contains("qcow2"),
 "BL5271: disk must be qcow2 format: {info}"
 );
 }

 #[tokio::test]
 async fn bl5271_start_without_kvm_gives_clear_error() {
 // If KVM is not available, start_vm must fail with KvmNotAvailable.
 let mgr = VmManager::new().await;
 if mgr.is_err() {
 return;
 }
 let mgr = mgr.unwrap();

 if check_kvm().is_ok() {
 // KVM is available; we can't test the error path here.
 return;
 }

 let tmp = tempfile::tempdir().expect("tempdir");
 let config = VmConfig {
 name: "no-kvm-test".to_string(),
 disk_path: tmp.path().join("test.qcow2"),
 disk_size_gib: 1,
 ..VmConfig::default()
 };
 let id = mgr.create_vm(config).await.expect("create_vm");
 let err = mgr.start_vm(&id).await;
 assert!(err.is_err(), "BL5271: start without KVM must fail");
 match err.unwrap_err() {
 VmError::KvmNotAvailable(msg) => {
 assert!(
 msg.contains("/dev/kvm") || msg.contains("VT-x") || msg.contains("AMD-V"),
 "BL5271: error must mention hardware requirement: {msg}"
 );
 }
 e => panic!("BL5271: expected KvmNotAvailable, got {e:?}"),
 }
 }
}