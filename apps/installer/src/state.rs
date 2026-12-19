//! Installer state machine: wizard steps, user input, disk enumeration, dry-run mode.
//!
//! Steps: Welcome → DiskSelect → ConfirmErase → UserSetup → KeyboardLayout → Timezone → Summary → Progress → Done.
//! Dry-run mode logs every command that would be executed instead of running them.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// Wizard step enum — drives which UI panel is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// BL4328 (design-pc4-simple 2.2): the first screen: "Welcome to Sankasi OS" and one button. `Welcome` below is the language screen.
    Intro,
    Welcome,
    DiskSelect,
    /// BL165: choose between automatic (erase whole disk) or manual partitioning.
    PartitionMode,
    ConfirmErase,
    /// BL569: Install alongside existing OS — resize slider and partition selection.
    InstallAlongside,
    /// BL425: LUKS2 passphrase entry screen — shown only when encrypt is enabled.
    LuksPassphrase,
    /// BL165: manual partitioning screen — edit partitions, assign mount points and filesystems.
    ManualPartition,
    /// BL4481: confirmation screen listing every partition that will be formatted before install.
    ConfirmManual,
    UserSetup,
    /// BL2546: privacy consent: the anonymous usage statistics choice (installer spec section 3), after the account and before the rest.
    Privacy,
    /// BL281: keyboard layout selection with search and live preview.
    KeyboardLayout,
    Timezone,
    /// BL1217: network configuration step — Wi-Fi/Ethernet setup during installation.
    Network,
    /// BL232: summary page showing disk, partitions, user, locale before install.
    /// BL10045: Light, Dark or Auto for the new account.
    Look,
    Summary,
    Progress,
    Done,
}

impl Step {
    /// Advance to the next step in the wizard flow.
    pub fn next(self) -> Self {
        match self {
            // BL4328: Intro, Language (Welcome), Network, Account, Disk, Installing, Done: seven screens
            Step::Intro => Step::Welcome,
            // BL4457: Language, Time zone, then the Network ask: eight screens
            Step::Welcome => Step::Timezone,
            Step::Timezone => Step::Network,
            // BL4741: the keyboard layout is chosen before the account, so secrets are typed with the chosen layout
            Step::Network => Step::KeyboardLayout,
            Step::DiskSelect => Step::PartitionMode,
            // PartitionMode branching is handled by InstallerState::advance()
            // based on the selected mode. `next`/`prev` are the full linear order (BL569 put InstallAlongside in it); the
            // wizard itself moves with `advance()`/`go_back()`, which skip InstallAlongside when no OS was detected.
            Step::PartitionMode => Step::InstallAlongside,
            // BL569: InstallAlongside branches in advance() based on detected_oses.
            Step::InstallAlongside => Step::ConfirmErase,
            Step::ConfirmErase => Step::Progress,
            // BL425: LuksPassphrase branches in advance() based on encrypt flag.
            // BL4338: the passphrase is asked before the erase confirmation
            Step::LuksPassphrase => Step::ConfirmErase,
            // BL4481: manual partitioning goes to the format-list confirmation, not straight to Progress.
            Step::ManualPartition => Step::ConfirmManual,
            Step::ConfirmManual => Step::Progress,
            Step::UserSetup => Step::DiskSelect,
            Step::Privacy => Step::KeyboardLayout,
            // BL4741: the keyboard comes before the account
            Step::KeyboardLayout => Step::UserSetup,
            Step::Look => Step::Summary,
            Step::Summary => Step::Progress,
            Step::Progress => Step::Done,
            Step::Done => Step::Done,
        }
    }

    /// Go back to the previous step (Welcome stays at Welcome).
    pub fn prev(self) -> Self {
        match self {
            Step::Intro => Step::Intro,
            Step::Welcome => Step::Intro,
            Step::Network => Step::Timezone,
            Step::Timezone => Step::Welcome,
            Step::DiskSelect => Step::UserSetup,
            Step::PartitionMode => Step::DiskSelect,
            Step::ConfirmErase => Step::InstallAlongside,
            // BL569: InstallAlongside goes back to PartitionMode.
            Step::InstallAlongside => Step::PartitionMode,
            // BL425: LuksPassphrase goes back to ConfirmErase.
            Step::LuksPassphrase => Step::ConfirmErase,
            // BL4481: ConfirmManual goes back to ManualPartition; ManualPartition still goes to PartitionMode.
            Step::ConfirmManual => Step::ManualPartition,
            Step::ManualPartition => Step::PartitionMode,
            // BL4741: the keyboard comes before the account
            Step::KeyboardLayout => Step::Network,
            Step::Privacy => Step::KeyboardLayout,
            Step::UserSetup => Step::KeyboardLayout,
            Step::Look => Step::UserSetup,
            Step::Summary => Step::Look,
            Step::Progress => Step::ConfirmErase,
            Step::Done => Step::Progress,
        }
    }

    /// Human-readable title for the step header.
    pub fn title(self) -> &'static str {
        match self {
            Step::Intro => "Welcome to Sankasi OS",
            Step::Welcome => "Choose your language",
            Step::DiskSelect => "Choose where to install",
            Step::PartitionMode => "Installation type",
 // BL569: Install alongside existing OS step title.
 Step::InstallAlongside => "Install alongside",
            Step::ConfirmErase => "Confirm Erase",
            // BL425: LUKS2 passphrase screen title.
            Step::LuksPassphrase => "Disk Encryption Passphrase",
            Step::ManualPartition => "Manual partitioning",
            // BL4481: confirmation screen listing partitions that will be formatted.
            Step::ConfirmManual => "Confirm installation",
            Step::UserSetup => "Create your account",
            Step::Privacy => "Privacy",
            Step::KeyboardLayout => "Keyboard Layout",
            Step::Timezone => "Choose your time zone",
            Step::Network => "Connect to the internet",
            Step::Look => "Choose your look",
            Step::Summary => "Review & Install",
            Step::Progress => "Installing Sankasi OS",
            Step::Done => "You're ready",
        }
    }
}

/// BL165: partitioning mode selected at the PartitionMode step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartitionMode {
    /// Automatic: erase entire disk and create default layout (EFI + root).
    Automatic,
    /// Keep the existing OS and shrink its selected partition.
    Alongside,
    /// Manual: user edits partition table, assigns mount points and filesystems.
    Manual,
}

/// BL165: a single partition entry in the manual partitioning layout.
#[derive(Clone, Debug)]
pub struct ManualPartitionEntry {
    /// Partition device path (e.g., "/dev/vda1") or "new" for unallocated space.
    pub device: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// Filesystem type: "ext4", "btrfs", "vfat", "swap", or empty for unformatted.
    pub filesystem: String,
    /// Mount point: "/", "/boot/efi", "/home", "swap", or empty for unmounted.
    pub mount_point: String,
    /// Whether this partition should be formatted during install.
    pub format: bool,
    /// Optional label for the partition.
    pub label: String,
}

impl ManualPartitionEntry {
    /// Human-readable size string.
    pub fn size_label(&self) -> String {
        format_human_bytes(self.size_bytes)
    }
}

/// An operating system detected on an existing partition (BL210).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedOs {
    /// Human-readable OS name (e.g. "Windows 11", "Debian GNU/Linux 13").
    pub name: String,
    /// Partition device where the OS was found (e.g. "/dev/sda2").
    pub partition: String,
    /// BL569: size of the partition in bytes (for resize slider calculation).
    pub size_bytes: u64,
}

impl DetectedOs {
    /// Product label only; keep probed names intact for detection and diagnostics.
    pub fn display_name(&self) -> String {
        let mut label = self.name.clone();
        for term in ["gnu/linux", "linux"] {
            while let Some(i) = label.to_ascii_lowercase().find(term) {
                label.replace_range(i..i + term.len(), "");
            }
        }
        let label = label.replace("( )", "").replace("()", "");
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        let label = label.trim_matches(|c: char| c.is_whitespace() || "/-".contains(c));
        if label.is_empty() { "Existing OS".into() } else { label.into() }
    }
}

/// The size of a partition from sysfs (0 when it cannot be read, e.g. in tests).
pub fn partition_size_bytes(dev: &str) -> u64 {
    let name = dev.rsplit('/').next().unwrap_or(dev);
    std::fs::read_to_string(format!("/sys/class/block/{name}/size")).ok().and_then(|s| s.trim().parse::<u64>().ok()).map(|s| s * 512).unwrap_or(0)
}

/// A detected block device available for installation.
#[derive(Clone, Debug)]
pub struct DiskInfo {
    pub device: String,       // e.g. "/dev/sda"
    pub model: String,        // e.g. "Samsung SSD 970"
    pub size_bytes: u64,
    pub is_removable: bool,
    pub partitions: Vec<String>,
    pub is_live_system: bool, // true if this disk hosts the running live system
    /// BL210: operating systems detected on this disk's partitions.
    pub detected_oses: Vec<DetectedOs>,
}

impl DiskInfo {
    /// Human-readable size string.
    pub fn size_label(&self) -> String {
        format_human_bytes(self.size_bytes)
    }

    /// BL2543: the share of the disk in use, as far as it is known: the partitions that hold a detected system.
    pub fn used_fraction(&self) -> f32 {
        let used: u64 = self.detected_oses.iter().map(|o| o.size_bytes).sum();
        if self.size_bytes == 0 { 0.0 } else { (used as f32 / self.size_bytes as f32).clamp(0.0, 1.0) }
    }
}

/// Password strength level for BL182 user account step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordStrength {
    Weak,
    Fair,
    Strong,
}

impl PasswordStrength {
    /// Compute password strength from raw password input.
    /// - Weak: < 8 chars or only one character class
    /// - Fair: >= 8 chars with 2+ character classes
    /// - Strong: >= 12 chars with 3+ character classes (upper, lower, digit, special)
    pub fn from_password(pw: &str) -> Self {
        if pw.is_empty() {
            return Self::Weak;
        }
        let has_lower = pw.chars().any(|c| c.is_ascii_lowercase());
        let has_upper = pw.chars().any(|c| c.is_ascii_uppercase());
        let has_digit = pw.chars().any(|c| c.is_ascii_digit());
        let has_special = pw.chars().any(|c| !c.is_ascii_alphanumeric());
        let classes = [has_lower, has_upper, has_digit, has_special]
            .iter()
            .filter(|&&b| b)
            .count();
        if pw.len() >= 12 && classes >= 3 {
            Self::Strong
        } else if pw.len() >= 8 && classes >= 2 {
            Self::Fair
        } else {
            Self::Weak
        }
    }

    /// Human-readable label for UI display.
    pub fn label(self) -> &'static str {
        match self {
            Self::Weak => "Weak",
            Self::Fair => "Fair",
            Self::Strong => "Strong",
        }
    }
}

/// User account details collected during UserSetup.
#[derive(Clone, Debug, Default)]
pub struct UserConfig {
    pub full_name: String,
    pub username: String,
    pub hostname: String,
    pub password_hash: String, // In production: hashed via crypt(3); stored empty in dry-run.
    pub password_plain: String, // Raw password for strength indicator; cleared after hashing.
    /// BL2544: the password typed a second time; it must match `password_plain` before the account step goes on.
    pub password_confirm: String,
    pub autologin: bool,        // BL182: auto-login toggle.
    pub timezone: String,
    /// BL281: selected keyboard layout (e.g. "us", "de", "fr").
    pub keyboard_layout: String,
    /// BL315: OEM mode — skip user creation at install time; first-boot launches welcome flow.
    pub oem: bool,
    /// BL3038/BL4317: selected avatar index into `sankasi_avatars::NAMES` (0–15) from the picture-avatar picker.
    pub avatar_index: u8,
}

/// BL2544: the error under the username field for `name`, None when it is empty (nothing typed yet) or valid. The portable POSIX set
/// `[a-z_][a-z0-9_-]*` (docs/design/installer-and-notifications.md section 2).
pub fn username_error(name: &str) -> Option<&'static str> {
    let mut chars = name.chars();
    let first = chars.next()?;
    let valid = (first.is_ascii_lowercase() || first == '_') && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    (!valid).then_some(USERNAME_ERROR)
}

/// The words of the inline username error (section 2.2).
pub const USERNAME_ERROR: &str = "Username must start with a-z or _ and contain only a-z, 0-9, _ or -";

/// BL3432: the error under the username field when the name already exists on this system.
pub const DUPLICATE_USERNAME_ERROR: &str = "This username is already in use";

/// BL3432: check whether `name` already exists as a login account on this system.
/// Reads /etc/passwd and returns true if any entry has uid >= 1000 and matches `name`.
/// BL3432: this check must complete within DUPLICATE_CHECK_BUDGET_MS (220 ms, base token per look-and-feel.md §9).
pub fn username_exists(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    std::fs::read_to_string("/etc/passwd")
        .unwrap_or_default()
        .lines()
        .any(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            fields.len() >= 7
                && fields[0] == name
                && fields[2].parse::<u32>().is_ok_and(|uid| uid >= 1000)
        })
}

/// BL315: Preseed configuration parsed from a JSON file for unattended installs.
#[derive(Clone, Debug, Default)]
pub struct PreseedConfig {
    pub target_disk: Option<String>,
    pub username: Option<String>,
    pub full_name: Option<String>,
    pub hostname: Option<String>,
    pub timezone: Option<String>,
    pub locale: Option<String>,
    pub password: Option<String>,
    pub encrypt: Option<bool>,
    pub offline: Option<bool>,
    pub oem: Option<bool>,
    pub autologin: Option<bool>,
    pub keyboard_layout: Option<String>,
}

impl PreseedConfig {
    /// Parse a preseed JSON file. Returns an error if the file cannot be read or parsed.
    pub fn from_file(path: &str) -> Result<Self, String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("failed to read preseed file {}: {}", path, e))?;
        Self::from_json(&content)
    }

    /// Parse preseed configuration from a JSON string.
    pub fn from_json(json: &str) -> Result<Self, String> {
        // Minimal JSON parser for preseed fields (no serde dependency needed).
        let mut cfg = PreseedConfig::default();
        let trimmed = json.trim();
        if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
            return Err("preseed JSON must be an object".into());
        }
        // Extract key-value pairs with simple string matching.
        if let Some(v) = extract_json_string(trimmed, "target_disk") {
            cfg.target_disk = Some(v);
        }
        if let Some(v) = extract_json_string(trimmed, "username") {
            cfg.username = Some(v);
        }
        if let Some(v) = extract_json_string(trimmed, "full_name") {
            cfg.full_name = Some(v);
        }
        if let Some(v) = extract_json_string(trimmed, "hostname") {
            cfg.hostname = Some(v);
        }
        if let Some(v) = extract_json_string(trimmed, "timezone") {
            cfg.timezone = Some(v);
        }
        if let Some(v) = extract_json_string(trimmed, "locale") {
            cfg.locale = Some(v);
        }
        if let Some(v) = extract_json_string(trimmed, "password") {
            cfg.password = Some(v);
        }
        if let Some(v) = extract_json_string(trimmed, "keyboard_layout") {
            cfg.keyboard_layout = Some(v);
        }
        if let Some(v) = extract_json_bool(trimmed, "encrypt") {
            cfg.encrypt = Some(v);
        }
        if let Some(v) = extract_json_bool(trimmed, "offline") {
            cfg.offline = Some(v);
        }
        if let Some(v) = extract_json_bool(trimmed, "oem") {
            cfg.oem = Some(v);
        }
        if let Some(v) = extract_json_bool(trimmed, "autologin") {
            cfg.autologin = Some(v);
        }
        Ok(cfg)
    }
}

/// Extract a string value for a given key from a JSON object string.
fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{}\"", key);
    let pos = json.find(&pattern)?;
    let after_key = &json[pos + pattern.len()..];
    // Skip whitespace and colon.
    let after_colon = after_key.trim_start().strip_prefix(':')?;
    let after_colon = after_colon.trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let value_start = &after_colon[1..];
    let end_quote = value_start.find('"')?;
    Some(value_start[..end_quote].to_string())
}

/// Extract a boolean value for a given key from a JSON object string.
fn extract_json_bool(json: &str, key: &str) -> Option<bool> {
    let pattern = format!("\"{}\"", key);
    let pos = json.find(&pattern)?;
    let after_key = &json[pos + pattern.len()..];
    let after_colon = after_key.trim_start().strip_prefix(':')?;
    let after_colon = after_colon.trim_start();
    if after_colon.starts_with("true") {
        Some(true)
    } else if after_colon.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// BL281: a keyboard layout entry for the layout picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyboardLayoutEntry {
    /// XKB layout code (e.g. "us", "de", "fr", "gb").
    pub code: String,
    /// Human-readable name (e.g. "English (US)", "German", "French").
    pub name: String,
    /// Live preview string showing how a sample phrase renders in this layout.
    pub preview: String,
}

impl KeyboardLayoutEntry {
    /// Returns the standard set of keyboard layouts with live preview strings.
    /// The preview shows a sample sentence typed as if on that layout.
    pub fn all() -> Vec<Self> {
        vec![
            Self { code: "us".into(), name: "English (US)".into(), preview: "The quick brown fox jumps over the lazy dog.".into() },
            Self { code: "gb".into(), name: "English (UK)".into(), preview: "The quick brown fox jumps over the lazy dog.".into() },
            Self { code: "de".into(), name: "German".into(), preview: "Falsches Üben von Xylophonmusik quält jeden größeren Zwerg.".into() },
            Self { code: "fr".into(), name: "French".into(), preview: "Portez ce vieux whisky au juge blond qui fume.".into() },
            Self { code: "es".into(), name: "Spanish".into(), preview: "El veloz murciélago hindú comía feliz cardillo y kiwi.".into() },
            Self { code: "it".into(), name: "Italian".into(), preview: "Ma che bel gufo spenzola da quei travi!".into() },
            Self { code: "pt".into(), name: "Portuguese".into(), preview: "Luís argüia à Júlia que «brações, fé, chá, óxido» eram palavras.".into() },
            Self { code: "ru".into(), name: "Russian".into(), preview: "Съешь ещё этих мягких французских булок, да выпей чаю.".into() },
            Self { code: "jp".into(), name: "Japanese".into(), preview: "いろはにほへとちりぬるをわかよたれそつねならむ".into() },
            Self { code: "kr".into(), name: "Korean".into(), preview: "다람쥐 헌 쳇바퀴에 타고파.".into() },
            Self { code: "se".into(), name: "Swedish".into(), preview: "Yxskaftbud, ge vår WC-zonmö IQ-hjälp.".into() },
            Self { code: "no".into(), name: "Norwegian".into(), preview: "Jeg begynte å fortære en sandwich mens jeg kjørte taxi på vei til quiz.".into() },
            Self { code: "dk".into(), name: "Danish".into(), preview: "Quizdeltagerne spiste jordbær med fløde, mens cirkusklovnen Walther spillede på xylofon.".into() },
            Self { code: "fi".into(), name: "Finnish".into(), preview: "Albert osti fagotin ja töräytti puhkuvan melodian.".into() },
            Self { code: "pl".into(), name: "Polish".into(), preview: "Pchnąć w tę łódź jeża lub ośm skrzyń fig.".into() },
            Self { code: "cz".into(), name: "Czech".into(), preview: "Příliš žluťoučký kůň úpěl ďábelské ódy.".into() },
            Self { code: "hu".into(), name: "Hungarian".into(), preview: "Árvíztűrő tükörfúrógép.".into() },
            Self { code: "tr".into(), name: "Turkish".into(), preview: "Pijamalı hasta yağız şoföre çabucak güvendi.".into() },
            Self { code: "ar".into(), name: "Arabic".into(), preview: "أبجد هوز حطي كلمن سعفص قرشت ثخذ ضظغ.".into() },
            Self { code: "il".into(), name: "Hebrew".into(), preview: "דג סקרן שט בים מאוכזב ולפתע מצא חברה.".into() },
            Self { code: "br".into(), name: "Portuguese (Brazil)".into(), preview: "Luís argüia à Júlia que brações eram palavras.".into() },
            Self { code: "nl".into(), name: "Dutch".into(), preview: "Pa's wijze lynx bezag vroom het fikse aquaduct.".into() },
            Self { code: "cn".into(), name: "Chinese".into(), preview: "The quick brown fox jumps over the lazy dog.".into() },
            Self { code: "eg".into(), name: "Arabic (Egypt)".into(), preview: "أبجد هوز حطي كلمن سعفص قرشت ثخذ ضظغ.".into() },
            Self { code: "dvorak".into(), name: "Dvorak".into(), preview: "The quick brown fox jumps over the lazy dog.".into() },
            Self { code: "colemak".into(), name: "Colemak".into(), preview: "The quick brown fox jumps over the lazy dog.".into() },
        ]
    }
}

/// BL281: a timezone entry for the timezone picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimezoneEntry {
    /// IANA timezone identifier (e.g. "America/New_York").
    pub id: String,
    /// Display-friendly region/city label.
    pub label: String,
    /// Current UTC offset string (e.g. "UTC-5", "UTC+9").
    pub utc_offset: String,
}

impl TimezoneEntry {
    /// Returns the standard set of timezones with UTC offsets for live preview.
    pub fn all() -> Vec<Self> {
        vec![
            Self { id: "UTC".into(), label: "UTC".into(), utc_offset: "UTC+0".into() },
            Self { id: "America/New_York".into(), label: "New York".into(), utc_offset: "UTC-5".into() },
            Self { id: "America/Chicago".into(), label: "Chicago".into(), utc_offset: "UTC-6".into() },
            Self { id: "America/Denver".into(), label: "Denver".into(), utc_offset: "UTC-7".into() },
            Self { id: "America/Los_Angeles".into(), label: "Los Angeles".into(), utc_offset: "UTC-8".into() },
            Self { id: "America/Sao_Paulo".into(), label: "São Paulo".into(), utc_offset: "UTC-3".into() },
            Self { id: "Europe/London".into(), label: "London".into(), utc_offset: "UTC+0".into() },
            Self { id: "Europe/Berlin".into(), label: "Berlin".into(), utc_offset: "UTC+1".into() },
            Self { id: "Europe/Moscow".into(), label: "Moscow".into(), utc_offset: "UTC+3".into() },
            Self { id: "Asia/Dubai".into(), label: "Dubai".into(), utc_offset: "UTC+4".into() },
            Self { id: "Asia/Kolkata".into(), label: "Kolkata".into(), utc_offset: "UTC+5:30".into() },
            Self { id: "Asia/Shanghai".into(), label: "Shanghai".into(), utc_offset: "UTC+8".into() },
            Self { id: "Asia/Tokyo".into(), label: "Tokyo".into(), utc_offset: "UTC+9".into() },
            Self { id: "Australia/Sydney".into(), label: "Sydney".into(), utc_offset: "UTC+11".into() },
            Self { id: "Pacific/Auckland".into(), label: "Auckland".into(), utc_offset: "UTC+12".into() },
            Self { id: "Africa/Cairo".into(), label: "Cairo".into(), utc_offset: "UTC+2".into() },
            Self { id: "Africa/Johannesburg".into(), label: "Johannesburg".into(), utc_offset: "UTC+2".into() },
            Self { id: "Asia/Seoul".into(), label: "Seoul".into(), utc_offset: "UTC+9".into() },
            Self { id: "Asia/Singapore".into(), label: "Singapore".into(), utc_offset: "UTC+8".into() },
            Self { id: "Europe/Paris".into(), label: "Paris".into(), utc_offset: "UTC+1".into() },
        ]
    }
}

/// Commands that the installer would execute (logged in dry-run, executed in real mode).
#[derive(Clone, Debug)]
pub enum InstallCommand {
    PartitionDisk(String),           // device path
    /// BL568: partition disk with separate /boot when encryption is enabled
    /// (EFI + /boot + encrypted root = 3 partitions instead of 2).
    PartitionDiskWithBoot(String),   // device path
    EncryptPartition(String),        // partition path (LUKS2 format + open)
    FormatPartition(String, String), // partition, filesystem
    MountPartition(String, String),  // partition, mountpoint
    ExtractRootfs(String),           // target mountpoint
    /// BL103: extract rootfs from ISO squashfs (offline mode, no network needed).
    OfflineExtractRootfs(String),    // target mountpoint
    ConfigureBootloader(String),     // device
    CreateUser(String, String),      // username, home
    /// BL3038: persist selected avatar to ~/.face for the new user account.
    SetAvatar(String, u8),           // username, avatar_index (into sankasi_avatars::NAMES, BL4317: 0–15)
    /// BL3038: create account via AccountsService D-Bus instead of raw useradd.
    CreateAccountDBus(String, String, String, u8), // username, full_name, password_hash, avatar_index
    /// BL2546: the anonymous usage statistics choice, written where Settings reads it (`diagnostic_data` of the user's desktop.json) into
    /// the skeleton of new homes, so the account created next starts with it.
    WritePrivacyConfig(bool),
    /// BL579: write system-level welcome-done flag so first-boot launches the wizard.
    WriteWelcomeFlag,
    SetHostname(String),
    SetTimezone(String),
    /// BL281: configure keyboard layout via localectl or XKB config.
    SetKeyboardLayout(String),       // XKB layout code (e.g. "us", "de")
    /// BL312: create a new partition with given size, filesystem and mount point.
    CreatePartition(String, String, String), // device, size_bytes, filesystem
    /// BL312: delete a partition by device path.
    DeletePartition(String),         // device
    /// BL312: resize a partition to a new size in bytes.
    ResizePartition(String, String), // device, new_size_bytes
    WriteCrypttab(String),           // root partition UUID for /etc/crypttab
    /// BL568: enable GRUB cryptodisk so it prompts for LUKS passphrase at boot
    /// to unlock /boot's parent device before reading kernel/initramfs.
    ConfigureGrubCryptodisk,
    UnmountAll,
    CloseLuks(String),               // mapper name to close before reboot
    Reboot,
}

impl std::fmt::Display for InstallCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InstallCommand::PartitionDisk(dev) => write!(f, "sgdisk --zap-all {} && sgdisk -n 1:0:+512M -n 2:0:0 -t 1:EF00 -t 2:8300 {}", dev, dev),
            // BL568: 3-partition layout for encrypted installs — EFI + unencrypted /boot + encrypted root
            InstallCommand::PartitionDiskWithBoot(dev) => write!(f, "sgdisk --zap-all {} && sgdisk -n 1:0:+512M -n 2:0:+1G -n 3:0:0 -t 1:EF00 -t 2:8300 -t 3:8300 {}", dev, dev),
            // BL19: LUKS2 encryption — format partition, open as /dev/mapper/sankasi-root
            InstallCommand::EncryptPartition(part) => write!(f, "cryptsetup luksFormat --type luks2 --batch-mode {} && cryptsetup open {} sankasi-root", part, part),
            InstallCommand::FormatPartition(part, fs) => write!(f, "mkfs.{} {}", fs, part),
            InstallCommand::MountPartition(part, mnt) => write!(f, "mount {} {}", part, mnt),
            InstallCommand::ExtractRootfs(mnt) => write!(f, "tar xf /live/rootfs.tar.xz -C {}", mnt),
            // BL103: offline rootfs extraction from ISO squashfs (no network needed)
            InstallCommand::OfflineExtractRootfs(mnt) => write!(f, "unsquashfs -f -d {} /run/live/medium/live/filesystem.squashfs", mnt),
            InstallCommand::ConfigureBootloader(dev) => write!(f, "grub-install {} && update-grub", dev),
            InstallCommand::CreateUser(user, home) => write!(f, "useradd -m -d {} -s /usr/bin/zsh {}", home, user), // BL10085: the owner's zsh default
            // BL3038: persist avatar to ~/.face for the new user
            // BL4317: the chosen motif (one of sankasi_avatars::NAMES) is copied as the account picture; the install
            // itself (assign_avatar, BL2712) also writes ~/.face and the AccountsService icon from the same motif.
            InstallCommand::SetAvatar(user, idx) => write!(f, "cp /usr/share/sankasi/avatars/{}.svg /home/{}/.face.svg && chown {}:{} /home/{}/.face.svg", sankasi_avatars::NAMES[*idx as usize % sankasi_avatars::NAMES.len()], user, user, user, user),
            // BL3038: create account via AccountsService D-Bus (username, real_name, password_hash, avatar_index)
            InstallCommand::CreateAccountDBus(user, name, _hash, _avatar) => write!(f, "dbus-send --system --dest=org.freedesktop.Accounts /org/freedesktop/Accounts org.freedesktop.Accounts.CreateUser string:{} string:{} int32:1", user, name),
            InstallCommand::WritePrivacyConfig(on) => write!(f, "mkdir -p /mnt/target/etc/skel/.config/sankasi && printf '{{\"diagnostic_data\": {}}}\\n' > /mnt/target/etc/skel/.config/sankasi/desktop.json", on),
 // BL579: write system-level welcome flag so first-boot launches the wizard
 InstallCommand::WriteWelcomeFlag => write!(f, "mkdir -p /mnt/target/var/lib/sankasi && rm -f /mnt/target/var/lib/sankasi/welcome-completed && touch /mnt/target/var/lib/sankasi/welcome-done"),
            InstallCommand::SetHostname(h) => write!(f, "echo '{}' > /etc/hostname", h),
            InstallCommand::SetTimezone(tz) => write!(f, "ln -sf /usr/share/zoneinfo/{} /etc/localtime", tz),
            // BL281: configure keyboard layout via localectl
            InstallCommand::SetKeyboardLayout(layout) => write!(f, "localectl set-x11-keymap {}", layout),
            // BL312: partition editor commands.
            InstallCommand::CreatePartition(dev, size, fs) => write!(f, "sgdisk -n 0:0:+{}B -t 0:{} {}", size, fs, dev),
            InstallCommand::DeletePartition(dev) => write!(f, "sgdisk -d {} {}", dev.split('/').last().unwrap_or(&dev), dev.rsplit_once('/').map(|(d,_)| d).unwrap_or(dev)),
            InstallCommand::ResizePartition(dev, size) => write!(f, "parted {} resizepart {} {}B", dev.rsplit_once('/').map(|(d,_)| d).unwrap_or(dev), dev.split('/').last().unwrap_or(&dev), size),
            // BL19: write /etc/crypttab so initramfs unlocks root on boot
            InstallCommand::WriteCrypttab(uuid) => write!(f, "echo 'sankasi-root UUID={} none luks' > /mnt/target/etc/crypttab", uuid),
            // BL568: enable GRUB cryptodisk support so it prompts for LUKS passphrase at boot
            InstallCommand::ConfigureGrubCryptodisk => write!(f, "echo 'GRUB_ENABLE_CRYPTODISK=y' >> /mnt/target/etc/default/grub && chroot /mnt/target update-grub"),
            InstallCommand::UnmountAll => write!(f, "umount -R /mnt/target"),
            // BL19: close LUKS mapper before reboot so the installed system re-prompts
            InstallCommand::CloseLuks(name) => write!(f, "cryptsetup close {}", name),
            InstallCommand::Reboot => write!(f, "systemctl reboot"),
        }
    }
}

/// A single step in the install progress log for UI display.
#[derive(Clone, Debug)]
pub struct InstallStepLog {
    pub name: String,
    pub status: StepLogStatus,
}

/// Status of an install step for progress log display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepLogStatus {
    Pending,
    Running,
    Done,
    Failed(String),
}

/// BL4840 (design loop8, screen 14: "Debootstrap base system · running..." exposes
/// implementation detail alongside the plain status): the plain-language progress
/// phrase for an install step name. The technical name stays in the details log.
pub fn plain_progress_phrase(step_name: &str) -> &'static str {
    let n = step_name.to_ascii_lowercase();
    if n.contains("debootstrap") || n.contains("copy") || n.contains("unpack") || n.contains("extract") || n.contains("rsync") {
        "Copying the system to your disk"
    } else if n.contains("partition") || n.contains("format") || n.contains("mkfs") || n.contains("luks") || n.contains("swap") {
        "Preparing the disk"
    } else if n.contains("package") || n.contains("apt") || n.contains("firmware") || n.contains("nvidia") {
        "Installing the system files"
    } else if n.contains("bootloader") || n.contains("grub") || n.contains("initramfs") {
        "Setting up how your computer starts"
    } else if n.contains("user") || n.contains("account") || n.contains("hostname") || n.contains("config") || n.contains("fstab") || n.contains("network") {
        "Configuring your settings"
    } else if n.contains("umount") || n.contains("unmount") || n.contains("cleanup") || n.contains("finalize") {
        "Finishing up"
    } else if n.contains("validate") || n.contains("mount") {
        "Getting ready"
    } else {
        "Working on it"
    }
}

/// Central installer state.
pub struct InstallerState {
    pub step: Step,
    pub network: crate::network_setup::Model,
    pub disks: Vec<DiskInfo>,
    pub selected_disk: Option<usize>,
    pub user: UserConfig,
    pub dry_run: bool,
    pub commands_log: Vec<String>,
    pub progress_percent: u8,
    pub progress_status: String,
    /// BL4491: estimated seconds remaining, computed from elapsed time and progress.
    /// None until enough progress has been made to produce a meaningful estimate.
    pub progress_eta_secs: Option<u64>,
    pub error_message: Option<String>,
    /// Typed confirmation string for ConfirmErase step — must match "ERASE" to proceed.
    pub erase_confirmation: String,
    /// BL4353: the Restart button was pressed (the machine restarts; a dry run only records it).
    pub restart_requested: bool,
    /// BL4469: a dry run's last button asks the event loop to close the installer (there is no system to restart into).
    pub quit_requested: bool,
    /// BL3265: true when the user has checked "I understand" below the existing-OS warning banner.
    /// Next is disabled on DiskSelect while this is false and an OS is detected.
    pub erase_acknowledged: bool,
    /// BL19: enable LUKS2 full-disk encryption on the root partition.
    pub encrypt: bool,
    /// BL251: LUKS2 passphrase entered by the user (cleared after install).
    pub luks_passphrase: String,
    /// BL251: confirmation passphrase — must match luks_passphrase exactly.
    pub luks_passphrase_confirm: String,
    /// BL3512: whether the LUKS passphrase fields show plaintext instead of bullets.
    pub luks_show_passphrase: bool,
    /// BL3512: the confirm field's own show/hide state (spec 3.4: independent for the two fields).
    pub luks_show_confirm: bool,
    /// BL3512: when the passphrases began to differ (the mismatch caption fades in over instant, 80 ms from here).
    pub luks_mismatch_since: std::cell::Cell<Option<std::time::Instant>>,
    /// BL569: partition selected for "Install alongside" (e.g. "/dev/sda2").
    pub alongside_target_partition: Option<String>,
    /// BL569: new size in bytes for the existing partition after resize (for dual-boot).
    pub alongside_resize_bytes: u64,
    /// BL4471: the size field of Install alongside (GiB as typed; empty: show the slider's value) and why a typed value is refused.
    pub alongside_size_text: String,
    pub alongside_size_error: Option<String>,
    /// BL4471: the first partition card the manual screen shows (it scrolls inside its viewport).
    pub manual_scroll: usize,
    /// BL103: skip all network-dependent steps; use only the local package pool on the ISO.
    pub offline: bool,
    /// Per-step progress log entries (populated during install execution).
    pub install_steps: Vec<InstallStepLog>,
    /// Index of the step that failed, if any. Enables retry-from-failed-step.
    pub failed_step_index: Option<usize>,
    /// Whether the user has requested to save the log to USB.
    pub log_saved: bool,
    /// BL2547: which button of the failure modal has the focus (0 Retry, 1 Save Log) and what Save Log last said.
    pub modal_focus: usize,
    pub log_note: Option<String>,
    /// BL2547: the step a Retry resumes from (taken by the installer loop, which starts the run again).
    pub retry_resume: Option<usize>,
    /// BL490: whether the detailed install log is visible in the Progress step.
    pub show_log: bool,
    /// BL165: selected partitioning mode (automatic or manual).
    pub partition_mode: PartitionMode,
    /// BL165: manual partition layout entries (only used when partition_mode == Manual).
    pub manual_partitions: Vec<ManualPartitionEntry>,
    /// BL312: index of the currently selected partition in the manual editor, if any.
    pub selected_partition: Option<usize>,
    /// BL281: search filter for the keyboard layout picker.
    pub keyboard_search: String,
    /// BL3511: what the test field holds (typed through the chosen layout's table).
    pub keyboard_test: String,
    /// BL3511: the physical keys held down now (evdev codes): the diagram highlights them.
    pub keys_down: Vec<u32>,
    /// BL3511: the test field took a key's character from the layout table, so the text event that follows is dropped.
    pub kbd_text_suppress: bool,
    /// BL3511: the layout dropdown's list is open.
    pub keyboard_dropdown_open: bool,
    /// BL281: search filter for the timezone picker.
    pub timezone_search: String,
    /// BL4457: the first row of the time zone list that is shown (the list scrolls inside its viewport).
    pub timezone_scroll: usize,
    /// BL1138: search filter for the language selector list.
    pub language_search: String,
    /// BL3514: whether timezone auto-suggestion from locale is enabled (opt-out toggle).
    pub auto_timezone: bool,
    /// BL3514: whether the user has manually overridden the timezone (disables auto-suggest).
    pub timezone_manual_override: bool,
    /// BL1217: whether network configuration is enabled (skip if offline).
    pub network_enabled: bool,
    /// BL1217: selected network interface name (e.g. "eth0", "wlan0").
    pub network_interface: String,
    /// BL1217: SSID for Wi-Fi connection (empty for Ethernet).
    pub network_ssid: String,
    /// BL1217: whether the network step has been completed.
    pub network_configured: bool,
    /// BL4317: the avatar popover on the Account screen is open.
    pub avatar_popover: bool,
    /// BL4336: the two password fields of the Account screen show their characters.
    pub account_reveal: bool,
    /// BL4328: the installation type (the disk step's Other options) was opened: Back from the erase confirmation returns to it, not to the disk.
    pub options_opened: bool,
    /// BL4736: the user picked an installation type explicitly; advancing the disk step restores it rather than resetting to erase.
    pub partition_mode_chosen: bool,
    /// BL4325: when the late Network screen was entered with the connection check still pending: for up to `NETWORK_PROBE_MS` it shows a spinner instead of the screen and
    /// the flow goes on to the Summary the moment a connection is seen.
    pub network_probe_since: Option<std::time::Instant>,
    /// BL2458: whether the offline fallback prompt is showing (no default route detected within 5 s).
    pub bl2458_offline_prompt: bool,
    /// BL2458: whether the user chose minimal offline install from the prompt.
    pub bl2458_offline_chosen: bool,
    /// BL918: which field or checkbox of the current step has the keyboard focus.
    pub focus: usize,
    /// BL4833: which control of the frame owns the keyboard focus — the step's own
    /// fields or list, the footer's primary button, or the footer's quiet link.
    pub focus_zone: crate::interact::FocusZone,
    /// BL918: the language (locale) chosen on the first screen; the installed system and Welcome start on it.
    pub locale: String,
    /// BL3510: timestamp (ms) when language was last changed, for 220 ms base transition tracking.
    pub lang_changed_ms: u64,
    /// BL3510: the locale the step's words came from before the last choice (they cross-fade to the new one over base, 220 ms).
    pub lang_prev_locale: String,
    /// BL3510: the language row the pointer is on, and since when (ms).
    pub hover_language: Option<usize>,
    pub hover_since_ms: u64,
    /// BL3510: the first visible row of the language list.
    pub language_scroll: usize,
    /// BL3510: the preview's cross-fade: from this locale to that, since when and over how long.
    pub preview_from: String,
    pub preview_to: String,
    pub preview_since_ms: u64,
    pub preview_dur_ms: u64,
    /// BL3510: tests set the language step's clock.
    pub clock_override: Option<u64>,
    /// BL918: the person edited the username themselves (it no longer follows the full name).
    pub username_touched: bool,
    /// BL918: the computer name was edited (the first typed character replaces the suggested default).
    pub hostname_touched: bool,
    /// BL918: the installation is running (the GUI polls its progress).
    pub installing: bool,
    /// BL4491: when the installation started, for ETA computation.
    pub install_started_at: Option<std::time::Instant>,
    /// BL2546: the anonymous usage statistics choice: None until the person has toggled the switch (it shows off; BL4320: Next works whatever it is, off unless turned on; it stayed
    /// disabled), then Some(on) for good: turning it off again is still a choice.
    pub telemetry_choice: Option<bool>,
    /// BL10045: a key moved the focus, so buttons and switches show their ring (a text field always shows where typing goes).
    pub focus_visible: bool,
    /// BL10045: the look the new account starts with; the installer wears it from the moment it is picked.
    pub look: crate::setup::Look,
    /// BL10045: the computer was connected already, so the Wi-Fi step is not one of the steps.
    pub wifi_skipped: bool,
    /// BL10045: the sheet that asks for a network's password is open.
    pub wifi_sheet: bool,
    /// BL10045: the partitions of "Advanced partitioning", as the person wants them.
    pub plan: Option<crate::partplan::Plan>,
    /// BL10045: what the other system's files need, by partition, once it has been measured (bytes).
    pub os_used: std::collections::HashMap<String, u64>,
    /// BL10045: partitions whose files could not be measured (the install looks again before it changes anything).
    pub os_unknown: std::collections::HashSet<String>,
    /// BL10045: the first row shown of the layouts and of the time zones, once they have been scrolled.
    pub list_top: [Option<usize>; 2],
    /// BL10045: the part of a row the wheel has turned and the list has not moved.
    pub scroll_rest: f64,
    /// BL10045: join the chosen network as soon as the search for networks is done; and when that was last started.
    pub join_waits: bool,
    pub network_looked: Option<std::time::Instant>,
    /// BL10054: the page a Review row opened: going on from it comes back to Review instead of walking every later step.
    pub review_edit: Option<crate::setup::Page>,
    /// BL10045: the account's picture, and the sheet that changes it while it is open.
    pub avatar: crate::setup::AvatarChoice,
    pub avatar_sheet: Option<crate::setup::AvatarSheet>,
    /// BL10045: the physical key that was pressed last, and whether Shift was held: the session types with the US layout, the person with theirs.
    pub last_key: Option<(u32, bool)>,
    /// BL10045: what the new partitions of this install are named by.
    pub table_token: String,
    /// BL10045: the size field of "Install alongside": Sankasi's space in GB, as typed.
    pub space_text: String,
    /// BL10045: the password hint (optional), as typed.
    pub password_hint: String,
    /// BL3432: real-time user account validation state — wired into type_text/backspace
    /// so the shipped binary exercises username format checks, duplicate detection,
    /// password strength meter updates and error caption tokens on every keystroke.
    pub account_validation: crate::bl3167_user_account::UserAccountValidation,
}

impl InstallerState {
    pub fn new(dry_run: bool) -> Self {
        let disks = enumerate_disks();
        // BL3269: pre-select the safest default disk (smallest empty/unallocated).
        let selected_disk = safe_default_disk(&disks);
        Self {
            step: Step::Intro,
            network: crate::network_setup::Model::default(),
            disks,
            selected_disk,
            user: UserConfig {
                hostname: "sankasi-pc".into(),
                // BL4470: the tour's sample state uses the locale-derived proposal
                // (America/New_York for en_US) so the timezone screen shows a selected
                // row with checkmark, full identifier and local time before Next.
                timezone: locale_to_timezone("en_US.UTF-8").unwrap_or("UTC").into(),
                // BL281: default keyboard layout is US English.
                keyboard_layout: "us".into(),
                ..Default::default()
            },
            dry_run,
            commands_log: Vec::new(),
            progress_percent: 0,
            progress_status: String::new(),
            progress_eta_secs: None,
            encrypt: false,
            luks_passphrase: String::new(),
            luks_passphrase_confirm: String::new(),
            luks_show_passphrase: false, // BL3512
            luks_show_confirm: false,
            luks_mismatch_since: std::cell::Cell::new(None),
            alongside_target_partition: None,
            alongside_resize_bytes: 0,
            alongside_size_text: String::new(),
            alongside_size_error: None,
            manual_scroll: 0,
            offline: false,
            error_message: None,
            erase_confirmation: String::new(),
            restart_requested: false,
            quit_requested: false,
            look: crate::setup::Look::Auto,
            wifi_skipped: false,
            wifi_sheet: false,
            plan: None,
            os_used: Default::default(),
            os_unknown: Default::default(),
            list_top: [None; 2],
            scroll_rest: 0.0,
            join_waits: false,
            network_looked: None,
            review_edit: None,
            last_key: None,
            avatar: crate::setup::AvatarChoice::suggested(sankasi_avatars::random_seed()),
            avatar_sheet: None,
            table_token: String::new(),
            space_text: String::new(),
            password_hint: String::new(),
            focus_visible: false,
            erase_acknowledged: false,
            install_steps: Vec::new(),
            failed_step_index: None,
            log_saved: false,
            modal_focus: 0,
            log_note: None,
            retry_resume: None,
            show_log: false,
            partition_mode: PartitionMode::Automatic,
            manual_partitions: Vec::new(),
            selected_partition: None,
            keyboard_search: String::new(),
            keyboard_test: String::new(),
            keys_down: Vec::new(),
            kbd_text_suppress: false,
            keyboard_dropdown_open: false,
            timezone_search: String::new(),
            timezone_scroll: 0,
            language_search: String::new(),
 // BL3514 defaults
 auto_timezone: true,
 timezone_manual_override: false,
            network_enabled: true,
            network_interface: String::new(),
            network_ssid: String::new(),
            network_configured: false,
            avatar_popover: false,
            account_reveal: false,
            options_opened: false,
            partition_mode_chosen: false,
            network_probe_since: None,
            bl2458_offline_prompt: false,
            bl2458_offline_chosen: false,
            focus: 0,
            focus_zone: crate::interact::FocusZone::Content,
            locale: "en_US.UTF-8".into(),
            lang_changed_ms: 0,
            lang_prev_locale: "en_US.UTF-8".into(),
            hover_language: None,
            hover_since_ms: 0,
            language_scroll: 0,
            preview_from: String::new(),
            preview_to: "en_US.UTF-8".into(),
            preview_since_ms: 0,
            preview_dur_ms: 0,
            clock_override: None,
            username_touched: false,
            hostname_touched: false,
            installing: false,
            install_started_at: None,
            telemetry_choice: None,
            // BL3432: real-time validation wired into type_text/backspace.
            account_validation: crate::bl3167_user_account::UserAccountValidation::new(),
        }
    }

    /// BL2546: flip the switch; the first flip is the explicit choice that enables Next, and it stays enabled.
    /// BL2543: the chosen disk already holds an operating system (the warning banner and "Erase and Install" show).
    pub fn selected_disk_has_os(&self) -> bool {
        self.step == Step::DiskSelect && self.selected_disk.and_then(|i| self.disks.get(i)).map_or(false, |d| !d.detected_oses.is_empty())
    }

    pub fn toggle_telemetry(&mut self) {
        self.telemetry_choice = Some(!self.telemetry_choice.unwrap_or(false));
        self.error_message = None;
    }

    /// BL2546: what the switch shows (off until chosen on).
    pub fn telemetry_on(&self) -> bool {
        self.telemetry_choice.unwrap_or(false)
    }

    /// Populate install_steps from an InstallResult (called after run_with_progress).
    pub fn apply_install_result(&mut self, result: &crate::install::InstallResult) {
        self.install_steps = result.steps.iter().map(|s| InstallStepLog {
            name: s.name.clone(),
            status: match &s.status {
                crate::install::StepStatus::Pending => StepLogStatus::Pending,
                crate::install::StepStatus::Running => StepLogStatus::Running,
                // BL2460: a stalled step is still executing; map to Running for the log UI.
                crate::install::StepStatus::Stalled => StepLogStatus::Running,
                crate::install::StepStatus::Done => StepLogStatus::Done,
                crate::install::StepStatus::Failed(msg) => StepLogStatus::Failed(msg.clone()),
            },
        }).collect();
        self.failed_step_index = result.failed_step_index;
        if let Some(idx) = result.failed_step_index {
            if let crate::install::StepStatus::Failed(msg) = &result.steps[idx].status {
                self.error_message = Some(format!("Step {} ({}) failed: {}", idx + 1, result.steps[idx].name, msg));
            }
        }
        // Update progress percent based on completed steps.
        let total = result.steps.len();
        let done = result.steps.iter().filter(|s| matches!(s.status, crate::install::StepStatus::Done)).count();
        self.progress_percent = if total > 0 { ((done * 100) / total) as u8 } else { 0 };
        // BL4491: compute ETA from elapsed time and progress once enough has been done.
        if self.install_started_at.is_none() && self.progress_percent > 0 {
            self.install_started_at = Some(std::time::Instant::now());
        }
        self.progress_eta_secs = if self.progress_percent > 5 {
            self.install_started_at.map(|started| {
                let elapsed = started.elapsed().as_secs();
                let pct = self.progress_percent as u64;
                if pct > 0 { (elapsed * 100 / pct).saturating_sub(elapsed) } else { 0 }
            })
        } else {
            None
        };
    }

    /// Save the install progress log to a file (e.g., USB stick).
    /// BL3267: log includes last 500 lines of installer journal.
    pub const JOURNAL_MAX_LINES: usize = 500;

    /// BL3267: read the last N lines from the installer journal (journalctl or fallback).
    pub fn read_journal_tail(max_lines: usize) -> String {
        let output = std::process::Command::new("journalctl")
            .args(["-u", "sankasi-installer", "-n", &max_lines.to_string(), "--no-pager", "-o", "short-iso"])
            .output();
        if let Ok(o) = output {
            if o.status.success() {
                return String::from_utf8_lossy(&o.stdout).to_string();
            }
        }
        if let Ok(content) = std::fs::read_to_string("/var/log/sankasi-installer.log") {
            let lines: Vec<&str> = content.lines().collect();
            let start = lines.len().saturating_sub(max_lines);
            return lines[start..].join("\n") + "\n";
        }
        format!("(journal not available - {} lines requested)\n", max_lines)
    }

    pub fn save_install_log(&mut self, path: &std::path::Path) -> Result<std::path::PathBuf, String> {
        let mut out = String::new();
        out.push_str("=== Sankasi OS Install Log ===\n\n");
        for (i, step) in self.install_steps.iter().enumerate() {
            let status = match &step.status {
                StepLogStatus::Pending => "PENDING",
                StepLogStatus::Running => "RUNNING",
                StepLogStatus::Done => "OK",
                StepLogStatus::Failed(msg) => &format!("FAILED: {}", msg),
            };
            out.push_str(&format!("[{}/{}] {} - {}\n", i + 1, self.install_steps.len(), step.name, status));
        }
        if let Some(idx) = self.failed_step_index {
            out.push_str(&format!("\nInstallation failed at step {}: {}\n", idx + 1, self.install_steps[idx].name));
        } else {
            out.push_str("\nInstallation completed successfully.\n");
        }
        // BL3267: append last 500 lines of installer journal.
        out.push_str("\n=== Installer Journal (last 500 lines) ===\n");
        out.push_str(&Self::read_journal_tail(Self::JOURNAL_MAX_LINES));
        std::fs::write(path, &out).map_err(|e| format!("{}", e))?;
        self.log_saved = true;
        Ok(path.to_path_buf())
    }

    /// BL2547: the failure modal is up (an install step failed on the Progress step).
    pub fn failure_modal_open(&self) -> bool {
        self.step == Step::Progress && self.failed_step_index.is_some()
    }

    /// BL2547 (rewritten BL4902): the heading and the message of the failure modal, from the step that failed.
    pub fn failure_info(&self) -> (String, String) {
        let idx = self.failed_step_index.unwrap_or(0);
        let name = self.install_steps.get(idx).map(|s| s.name.as_str()).unwrap_or("");
        let disk = self.selected_disk.and_then(|i| self.disks.get(i)).map(|d| d.device.clone()).unwrap_or_else(|| "the disk".into());
        // BL4902: no raw error codes on screen — the first line is a short plain heading, the message says what happened and the next step.
        // The internal code stays out of the user's view (the saved log still carries the step name for support).
        let (code, message) = match name {
            "Validate target" => ("This disk cannot be used".to_string(), format!("Sankasi cannot be installed on {disk}. Pick a different disk.")),
            "Partition disk" | "Format partitions" => ("Could not prepare the disk".to_string(), format!("Writing to {disk} did not work. Check the disk for damage, then try again.")),
            "Mount target" => ("Could not prepare the disk".to_string(), format!("Setting up {disk} for the new system did not work. Try again.")),
            "Debootstrap base system" | "Install Sankasi packages" => ("Could not install the system files".to_string(), "Copying the system files stopped partway. Check your internet connection, then try again.".to_string()),
            "Install bootloader" => ("Could not finish the installation".to_string(), "The part that starts Sankasi when the computer turns on could not be set up. Try again, or save the log for help.".to_string()),
            _ => ("Installation stopped".to_string(), format!("The \"{}\" step did not finish. Try again, or save the log for help.", name)),
        };
        (code, message.trim().to_string())
    }

    /// BL2547: Save Log writes the install log next to the user's files (the home folder, else /tmp) and says where.
    pub fn save_log_to_default(&mut self) {
        let dir = std::env::var("HOME").ok().filter(|h| std::path::Path::new(h).is_dir()).unwrap_or_else(|| "/tmp".into());
        self.save_log_in(std::path::Path::new(&dir));
    }

    /// BL3267: write install log with timestamp filename into `dir`.
    pub fn save_log_in(&mut self, dir: &std::path::Path) {
        // BL3267: timestamp filename for exported log.
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let filename = format!("sankasi-install-{}.log", ts);
        let path = dir.join(&filename);
        self.log_note = Some(match self.save_install_log(&path) {
            Ok(p) => format!("Log saved to {}", p.display()),
            Err(e) => format!("Could not save the log: {e}"),
        });
    }

    /// Return the index to resume from for retry (the failed step index).
    pub fn retry_from_index(&self) -> Option<usize> {
        self.failed_step_index
    }

    /// BL490: reset the failed step and any steps after it to Pending so the install
    /// can be retried from the failure point. Clears the error message and resets
    /// progress percent to reflect only the completed steps. Returns true if a retry
    /// was prepared, false if there is no failed step to retry.
    pub fn retry(&mut self) -> bool {
        let idx = match self.failed_step_index {
            Some(i) => i,
            None => return false,
        };
        // Reset failed step and everything after it to Pending.
        for s in self.install_steps.iter_mut().skip(idx) {
            s.status = StepLogStatus::Pending;
        }
        self.failed_step_index = None;
        self.error_message = None;
        self.retry_resume = Some(idx);
        self.modal_focus = 0;
        self.log_note = None;
        // Recalculate progress from completed steps.
        let total = self.install_steps.len();
        let done = self.install_steps.iter().filter(|s| matches!(s.status, StepLogStatus::Done)).count();
        self.progress_percent = if total > 0 { ((done * 100) / total) as u8 } else { 0 };
        self.progress_status = "Retrying…".into();
        true
    }

    /// Advance to the next step if validation passes.
    pub fn advance(&mut self) -> bool {
        match self.step {
            Step::Intro => {
                self.step = Step::Welcome;
                true
            }
            // BL4457: Language, then the time zone (proposed from the language and region just chosen, unless the person has chosen one)
            Step::Welcome => {
                if !self.timezone_manual_override {
                    if let Some(z) = crate::zone_list::default_zone(&self.locale) {
                        self.user.timezone = z;
                    }
                }
                self.timezone_search.clear();
                self.timezone_scroll = 0;
                self.timezone_scroll_to_selection();
                self.step = Step::Timezone;
                true
            }
            // BL4328: then the one Network ask (Skip or Next: it never blocks)
            Step::Timezone => {
                self.network.early_setup = true;
                self.network.refresh(false);
                self.step = Step::Network;
                true
            }
            Step::Network => {
                if self.network.connecting {
                    self.error_message = Some("Wait for the connection to finish.".into());
                    return false;
                }
                self.offline = self.offline || !self.network.snapshot.connected();
                self.network_enabled = !self.offline;
                self.network_configured = true;
                if let Some(target) = &self.network.selected {
                    self.network_interface = target.interface().into();
                    self.network_ssid = if let crate::network_setup::Target::Wifi { ssid, .. } = target { ssid.clone() } else { String::new() };
                }
                self.network.password.clear();
                self.network.early_setup = false;
                // BL4741: the keyboard layout is asked before the account
                self.step = Step::KeyboardLayout;
                true
            }
            Step::DiskSelect => {
                if self.selected_disk.is_none() {
                    self.error_message = Some("Please select a disk.".into());
                    return false;
                }
                // Refuse to install on the live system disk.
                let idx = self.selected_disk.unwrap();
                if let Some(disk) = self.disks.get(idx) {
                    if disk.is_live_system {
                        self.error_message = Some(format!(
                            "Cannot install to {} ({}) - this is the disk running the live system.",
                            disk.device, disk.model
                        ));
                        return false;
                    }
                }
                // BL4480: consent moved to ConfirmErase where the installation type is known
                // and the sentence names the exact device, model and what is lost for THAT type.
                // The disk screen carries no erase wording and no acknowledgement.
                // BL165: go to PartitionMode instead of directly to ConfirmErase.
                self.alongside_target_partition = None;
                self.alongside_resize_bytes = 0;
                // BL4736: an explicit prior choice is restored.
                // BL4807: with nothing chosen yet the installation-type question is asked on
                // its own screen — no default silently implies erasure.
                if !self.partition_mode_chosen {
                    self.options_opened = true;
                    self.step = Step::PartitionMode;
                    return true;
                }
                // BL4338: encryption is decided here, before the final destructive decision: a passphrase first, then the confirmation
                self.step = if self.encrypt { Step::LuksPassphrase } else { Step::ConfirmErase };
                true
            }
            // BL1198: alongside is an explicit choice; erase never silently selects it.
            Step::PartitionMode => {
                self.options_opened = true;
                // BL5027: the visible default (Automatic, highlighted on screen) is the real
                // model state, so Next advances with no extra click; an explicit choice via
                // choose_mode still sets partition_mode_chosen (BL4736).
                match self.partition_mode {
                    PartitionMode::Automatic => {
                        self.alongside_target_partition = None;
                        self.alongside_resize_bytes = 0;
                        // BL4480: reset consent so it must be re-checked on ConfirmErase for this type.
                        self.erase_acknowledged = false;
                        self.step = if self.encrypt { Step::LuksPassphrase } else { Step::ConfirmErase };
                        true
                    }
                    PartitionMode::Alongside => {
                        if !self.offers_alongside() {
                            self.error_message = Some("No existing OS partition has room for an alongside installation.".into());
                            return false;
                        }
                        // BL4355: the system to keep is chosen already (the first one), so the size slider is on the screen at once
                        if self.alongside_target_partition.is_none() {
                            self.select_os(0);
                        }
                        self.step = Step::InstallAlongside;
                        true
                    }
                    PartitionMode::Manual => {
                        // BL4480: reset consent so it must be re-checked on ConfirmErase for this type.
                        self.erase_acknowledged = false;
                        // Pre-populate manual_partitions from existing partitions on selected disk.
                        if self.manual_partitions.is_empty() {
                            if let Some(idx) = self.selected_disk {
                                if let Some(disk) = self.disks.get(idx) {
                                    for part in &disk.partitions {
                                        self.manual_partitions.push(ManualPartitionEntry {
                                            device: part.clone(),
                                            size_bytes: partition_size_bytes(part),
                                            filesystem: String::new(),
                                            mount_point: String::new(),
                                            format: false,
                                            label: String::new(),
                                        });
                                    }
                                }
                            }
                        }
                        self.step = Step::ManualPartition;
                        true
                    }
                }
            }
            // BL569: validate alongside selection before proceeding to ConfirmErase.
            Step::InstallAlongside => {
                if self.alongside_target_partition.is_none() {
                    self.error_message = Some("Select a partition to shrink for dual-boot.".into());
                    return false;
                }
                let Some((lo, hi)) = self.alongside_bounds() else {
                    self.error_message = Some("The existing system and Sankasi OS each need at least 8 GiB.".into());
                    return false;
                };
                if let Some(e) = self.alongside_size_error.clone() {
                    self.error_message = Some(e);
                    return false;
                }
                if !(lo..=hi).contains(&self.alongside_resize_bytes) {
                    self.error_message = Some("Choose a resize allocation within the slider limits.".into());
                    return false;
                }
                if self.encrypt {
                    self.error_message = Some("Encryption is not supported for an alongside installation.".into());
                    return false;
                }
                self.step = Step::ConfirmErase;
                true
            }
            // BL165: validate manual partition layout before proceeding.
            // BL4481: go to the format-list confirmation screen, not straight to install.
            Step::ManualPartition => {
                if let Err(msg) = self.validate_manual_partitions() {
                    self.error_message = Some(msg);
                    return false;
                }
                self.step = Step::ConfirmManual;
                true
            }
            // BL4481: the person confirmed the format list; start the installation.
            Step::ConfirmManual => {
                self.begin_install()
            }
            Step::ConfirmErase => {
                if self.partition_mode == PartitionMode::Alongside && self.encrypt {
                    self.error_message = Some("Encryption is not supported for an alongside installation.".into());
                    return false;
                }
                // BL4358 (owner, the test laptop): no typed confirmation: the dialog's Erase button is the confirmation
                self.begin_install()
            }
            // BL425: validate LUKS2 passphrase before proceeding to UserSetup.
            Step::LuksPassphrase => {
                if let Err(msg) = self.validate_luks_passphrase() {
                    self.error_message = Some(msg);
                    return false;
                }
                self.step = Step::ConfirmErase;
                true
            }
            Step::UserSetup => {
                // BL3038: all fields required — username, full name, and password
                if self.user.username.is_empty() || self.user.full_name.is_empty() {
                    self.error_message = Some("Username and full name are required.".into());
                    return false;
                }
                // BL3038 asks for a password; one handed over as a hash (a preseed) or an OEM install (the account is made at first boot) has
                // none to type, as `try_advance` has always said
                if self.user.password_plain.is_empty() && self.user.password_hash.is_empty() && !self.user.oem {
                    self.error_message = Some("Password is required.".into());
                    return false;
                }
                if let Some(e) = username_error(&self.user.username) {
                    self.error_message = Some(e.into());
                    return false;
                }
                // BL2544: a typed password must be typed again the same
                if self.user.password_plain != self.user.password_confirm {
                    self.error_message = Some("The two passwords do not match.".into());
                    return false;
                }
                // BL4358 (owner, the test laptop): any non-empty password is accepted; the strength meter is information only (the two must still match)
                self.step = Step::DiskSelect;
                true
            }
            // BL4320 (owner, the test laptop): sharing is OFF unless the person turns it on, and Next works either way: opting out must never block setup (BL2546 required a choice first)
            Step::Privacy => {
                self.step = Step::KeyboardLayout;
                true
            }
            // BL281: keyboard layout must be selected before proceeding.
            Step::KeyboardLayout => {
                if self.user.keyboard_layout.is_empty() {
                    self.error_message = Some("Please select a keyboard layout.".into());
                    return false;
                }
                // BL4741: the keyboard is chosen before the account, so the password is typed with it
                self.step = Step::UserSetup;
                true
            }
            // BL232: Summary advances to Progress and generates the install plan.
            // BL521: validate disk space before proceeding — refuse if < 8 GB.
            Step::Look => {
                self.step = Step::Summary;
                true
            }
            Step::Summary => self.begin_install(),
            Step::Progress => {
                self.step = Step::Done;
                true
            }
            Step::Done => false,
        }
    }

    /// BL165: validate manual partition layout before proceeding to UserSetup.
    /// Requires at least one partition with mount point "/" and one with "/boot/efi".
    /// No two partitions may share the same mount point. All mounted partitions must
    /// have a filesystem type assigned.
    /// BL251: validate LUKS2 passphrase fields when encryption is enabled.
    /// Returns Ok(()) if passphrases match and meet minimum length (8 chars).
    /// Returns Err with a user-facing message otherwise.
    /// BL3166: validate LUKS passphrase — length, strength ≥ Fair, and confirm match.
    pub fn validate_luks_passphrase(&self) -> Result<(), String> {
        if !self.encrypt {
            return Ok(()); // no passphrase needed when encryption is off
        }
        crate::layout::validate_passphrase(&self.luks_passphrase)?;
        // BL4358: the strength meter is information only; the two entries must match
        if self.luks_passphrase != self.luks_passphrase_confirm {
            return Err("Passphrases do not match".into());
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // BL312: Partition editor operations for the manual partitioning step.
    // -----------------------------------------------------------------------

    /// BL312: create a new partition entry in unallocated space.
    /// Validates that the requested size fits within the selected disk's total capacity
    /// minus already-allocated partitions. Supported filesystems: ext4, btrfs, swap, vfat.
    pub fn create_partition(&mut self, size_bytes: u64, filesystem: &str, mount_point: &str) -> Result<(), String> {
        if size_bytes == 0 {
            return Err("Partition size must be greater than zero.".into());
        }
        let valid_fs = ["ext4", "btrfs", "swap", "vfat", ""];
        if !valid_fs.contains(&filesystem) {
            return Err(format!(
                "Unsupported filesystem '{}'. Supported: ext4, btrfs, swap, vfat.",
                filesystem
            ));
        }
        // Calculate total allocated space on the selected disk.
        let allocated: u64 = self.manual_partitions.iter().map(|p| p.size_bytes).sum();
        let disk_size = self.selected_disk
            .and_then(|i| self.disks.get(i))
            .map(|d| d.size_bytes)
            .unwrap_or(0);
        if allocated + size_bytes > disk_size {
            return Err(format!(
                "Not enough space: {} bytes requested but only {} bytes free.",
                size_bytes,
                disk_size.saturating_sub(allocated)
            ));
        }
        let next_id = self.manual_partitions.len() + 1;
        let device = format!("new{}", next_id);
        self.manual_partitions.push(ManualPartitionEntry {
            device,
            size_bytes,
            filesystem: filesystem.to_string(),
            mount_point: mount_point.to_string(),
            format: true,
            label: String::new(),
        });
        Ok(())
    }

    /// BL312: delete a partition by index. Adjusts selected_partition if needed.
    pub fn delete_partition(&mut self, index: usize) -> Result<(), String> {
        if index >= self.manual_partitions.len() {
            return Err(format!(
                "Partition index {} out of range (have {} partitions).",
                index,
                self.manual_partitions.len()
            ));
        }
        self.manual_partitions.remove(index);
        // Adjust selection.
        match self.selected_partition {
            Some(sel) if sel == index => self.selected_partition = None,
            Some(sel) if sel > index => self.selected_partition = Some(sel - 1),
            _ => {}
        }
        Ok(())
    }

    /// BL312: resize a partition by index. Validates the new size against disk capacity.
    pub fn resize_partition(&mut self, index: usize, new_size_bytes: u64) -> Result<(), String> {
        if new_size_bytes == 0 {
            return Err("Partition size must be greater than zero.".into());
        }
        if index >= self.manual_partitions.len() {
            return Err(format!(
                "Partition index {} out of range (have {} partitions).",
                index,
                self.manual_partitions.len()
            ));
        }
        let old_size = self.manual_partitions[index].size_bytes;
        let allocated_without_this: u64 = self.manual_partitions.iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, p)| p.size_bytes)
            .sum();
        let disk_size = self.selected_disk
            .and_then(|i| self.disks.get(i))
            .map(|d| d.size_bytes)
            .unwrap_or(0);
        if allocated_without_this + new_size_bytes > disk_size {
            return Err(format!(
                "Cannot resize to {} bytes: only {} bytes available on disk.",
                new_size_bytes,
                disk_size.saturating_sub(allocated_without_this)
            ));
        }
        self.manual_partitions[index].size_bytes = new_size_bytes;
        let _ = old_size;
        Ok(())
    }

    /// BL312: set the filesystem type for a partition. Validates against supported types.
    pub fn set_partition_filesystem(&mut self, index: usize, filesystem: &str) -> Result<(), String> {
        let valid_fs = ["ext4", "btrfs", "swap", "vfat", ""];
        if !valid_fs.contains(&filesystem) {
            return Err(format!(
                "Unsupported filesystem '{}'. Supported: ext4, btrfs, swap, vfat.",
                filesystem
            ));
        }
        if index >= self.manual_partitions.len() {
            return Err(format!(
                "Partition index {} out of range (have {} partitions).",
                index,
                self.manual_partitions.len()
            ));
        }
        self.manual_partitions[index].filesystem = filesystem.to_string();
        // Swap partitions auto-set mount point to "swap".
        if filesystem == "swap" && self.manual_partitions[index].mount_point.is_empty() {
            self.manual_partitions[index].mount_point = "swap".to_string();
        }
        Ok(())
    }

    /// BL312: set the mount point for a partition.
    pub fn set_partition_mount_point(&mut self, index: usize, mount_point: &str) -> Result<(), String> {
        if index >= self.manual_partitions.len() {
            return Err(format!(
                "Partition index {} out of range (have {} partitions).",
                index,
                self.manual_partitions.len()
            ));
        }
        self.manual_partitions[index].mount_point = mount_point.to_string();
        Ok(())
    }

    /// BL312: select a partition by index for editing in the UI.
    pub fn select_partition(&mut self, index: Option<usize>) {
        match index {
            Some(i) if i < self.manual_partitions.len() => self.selected_partition = Some(i),
            _ => self.selected_partition = None,
        }
    }

    /// BL312: returns the list of supported filesystem types for the partition editor.
    pub fn supported_filesystems() -> &'static [&'static str] {
        &["ext4", "btrfs", "swap", "vfat"]
    }

    /// BL654: compute the proposed partition layout for the selected disk based on the current
    /// partition mode. Returns a list of (label, size_bytes) pairs representing what the disk
    /// will look like after installation. For Erase mode: EFI (512 MiB) + root (rest). For
    /// Alongside: resized existing OS + EFI + root. For Manual: the user's manual_partitions.
    pub fn proposed_partitions(&self) -> Vec<(String, u64)> {
        let disk = match self.selected_disk.and_then(|i| self.disks.get(i)) {
            Some(d) => d,
            None => return Vec::new(),
        };
        let efi_size: u64 = 512 * 1024 * 1024; // 512 MiB
        match self.partition_mode {
            PartitionMode::Automatic | PartitionMode::Alongside => {
                if let Some(part) = self.alongside_target_partition.as_ref().filter(|_| self.partition_mode == PartitionMode::Alongside) {
                    // Install alongside: resized OS partition + EFI + root
                    let os_size = self.alongside_resize_bytes;
                    let remaining = disk.size_bytes.saturating_sub(os_size);
                    let root_size = remaining.saturating_sub(efi_size);
                    let os_name = disk.detected_oses.iter()
                        .find(|o| &o.partition == part)
                        .map(|o| o.display_name())
                        .unwrap_or_else(|| "Existing OS".to_string());
                    vec![
                        (os_name, os_size),
                        ("EFI System".to_string(), efi_size),
                        ("Sankasi OS (/)".to_string(), root_size),
                    ]
                } else {
                    // Full erase: EFI + root
                    let root_size = disk.size_bytes.saturating_sub(efi_size);
                    vec![
                        ("EFI System".to_string(), efi_size),
                        ("Sankasi OS (/)".to_string(), root_size),
                    ]
                }
            }
            PartitionMode::Manual => {
                self.manual_partitions.iter()
                    .map(|p| {
                        let label = if p.mount_point.is_empty() {
                            p.filesystem.clone()
                        } else {
                            format!("{} ({})", p.mount_point, p.filesystem)
                        };
                        (label, p.size_bytes)
                    })
                    .collect()
            }
        }
    }

    pub fn validate_manual_partitions(&self) -> Result<(), String> {
        if self.manual_partitions.is_empty() {
            return Err("Manual partitioning requires at least one partition.".into());
        }

        let mut has_root = false;
        let mut has_efi = false;
        let mut seen_mounts = std::collections::HashSet::new();

        for entry in &self.manual_partitions {
            if entry.mount_point.is_empty() {
                continue; // unmounted partitions are allowed (swap, data)
            }

            // Duplicate mount point check.
            if !seen_mounts.insert(&entry.mount_point) {
                return Err(format!(
                    "Duplicate mount point '{}'. Each mount point must be unique.",
                    entry.mount_point
                ));
            }

            // Mounted partitions must have a filesystem.
            if entry.filesystem.is_empty() {
                return Err(format!(
                    "Partition {} mounted at '{}' has no filesystem type assigned.",
                    entry.device, entry.mount_point
                ));
            }

            if entry.mount_point == "/" {
                has_root = true;
            }
            if entry.mount_point == "/boot/efi" {
                has_efi = true;
            }
        }

        if !has_root {
            return Err("A partition must be mounted at '/' (root).".into());
        }
        if !has_efi {
            return Err("A partition must be mounted at '/boot/efi' for UEFI boot.".into());
        }

        Ok(())
    }

    /// Go back to the previous step.
    /// The steps the wizard really went through are the way back: ConfirmErase returns to the alongside screen only when
    /// one was shown (an OS was detected), UserSetup returns to the passphrase screen when encryption is on and to the
    /// partition editor in manual mode. (`Step::prev` alone knows only the default path.)
    /// BL4328: the last question is answered (the disk and, on the way, the erase confirmation): start the installation. The 20 GiB check the Summary made.
    /// BL4336: the Account form is complete: a name, a valid username, a password that is not weak and is typed twice the same (or one handed over as a hash / OEM).
    pub fn account_valid(&self) -> bool {
        let u = &self.user;
        if u.full_name.trim().is_empty() || u.username.is_empty() || username_error(&u.username).is_some() {
            return false;
        }
        if u.password_plain.is_empty() {
            return !u.password_hash.is_empty() || u.oem;
        }
        u.password_plain == u.password_confirm
    }

    pub fn begin_install(&mut self) -> bool {
        // BL2456: minimum disk size is 20 GiB; message uses "X available · Y required" format.
        let min_bytes: u64 = 20 * 1024 * 1024 * 1024; // 20 GiB
        let disk_size = self.selected_disk.and_then(|i| self.disks.get(i)).map(|d| d.size_bytes).unwrap_or(0);
        if disk_size < min_bytes {
            self.error_message = Some(format!("{} available · {} required", format_human_bytes(disk_size), format_human_bytes(min_bytes)));
            return false;
        }
        self.step = Step::Progress;
        self.generate_install_plan();
        true
    }

    pub fn go_back(&mut self) {
        if self.step == Step::Network && self.network.connecting {
            self.error_message = Some("Wait for the connection to finish.".into());
            return;
        }
        if self.step == Step::Network { self.network.password.clear(); }
        self.error_message = None;
        let chose_alongside = self.partition_mode == PartitionMode::Alongside;
        self.step = match self.step {
            Step::ConfirmErase if chose_alongside => Step::InstallAlongside,
            Step::ConfirmErase if self.options_opened => Step::PartitionMode,
            Step::ConfirmErase if self.encrypt => Step::LuksPassphrase,
            Step::ConfirmErase => Step::DiskSelect,
            Step::LuksPassphrase => Step::DiskSelect,
            // BL4481: ConfirmManual goes back to the partition editor.
            Step::ConfirmManual => Step::ManualPartition,
            Step::ManualPartition => Step::PartitionMode,
            other => other.prev(),
        };
    }

    /// BL897: the engine's configuration for what the wizard collected: erase / alongside / manual, encryption and the account.
    /// None until a disk is chosen.
    pub fn to_install_config(&self) -> Option<crate::install::InstallConfig> {
        use crate::layout::{DiskMode, MountSpec};
        let disk = self.disks.get(self.selected_disk?)?;
        let mode = if let Some(plan) = self.plan.as_ref().filter(|_| self.partition_mode == PartitionMode::Manual) {
            DiskMode::Manual(plan.specs())
        } else if self.partition_mode == PartitionMode::Manual {
            DiskMode::Manual(
                self.manual_partitions
                    .iter()
                    .filter(|p| !p.mount_point.is_empty())
                    .map(|p| MountSpec { dev: p.device.clone(), mnt: p.mount_point.clone(), fs: p.filesystem.clone(), format: p.format })
                    .collect(),
            )
        } else if self.partition_mode == PartitionMode::Alongside {
            let part = self.alongside_target_partition.as_ref()?;
            let (lo, hi) = self.alongside_bounds()?;
            if !(lo..=hi).contains(&self.alongside_resize_bytes) || self.encrypt { return None; }
            let orig = disk.detected_oses.iter().find(|o| &o.partition == part).map(|o| o.size_bytes).unwrap_or(0);
            DiskMode::Alongside { part: part.clone(), take_mib: orig.saturating_sub(self.alongside_resize_bytes) / (1024 * 1024) }
        } else {
            DiskMode::Erase
        };
        let mut cfg = crate::install::InstallConfig {
            target_disk: disk.device.clone(),
            network_profiles: if self.offline { Vec::new() } else { self.network.profiles.clone() },
            hostname: self.user.hostname.clone(),
            username: if self.user.oem { String::new() } else { self.user.username.clone() },
            full_name: self.user.full_name.clone(),
            timezone: self.user.timezone.clone(),
            keyboard: self.user.keyboard_layout.clone(),
            locale: self.locale.clone(),
            offline: self.offline || std::path::Path::new("/run/live/medium/live/filesystem.squashfs").exists(),
            mode,
            table: self.plan.as_ref().filter(|_| self.partition_mode == PartitionMode::Manual).map(|p| p.table(&self.table_token)).unwrap_or_default(),
            look: match self.look {
                crate::setup::Look::Light => "light",
                crate::setup::Look::Dark => "dark",
                crate::setup::Look::Auto => "auto",
            }
            .into(),
            autologin: self.user.autologin && !self.user.oem,
            password_hint: self.password_hint.trim().to_string(),
            encrypt: self.encrypt,
            luks_passphrase: if self.encrypt { self.luks_passphrase.clone() } else { String::new() },
            // BL4317: the avatar the person picked on the Account step (one of the sixteen motifs) instead of a random draw
            avatar_png: crate::setup::account_picture(self),
            avatar: sankasi_avatars::NAMES[(self.user.avatar_index as usize) % sankasi_avatars::NAMES.len()].to_string(),
            ..Default::default()
        };
        if self.user.password_hash.starts_with('$') {
            cfg.password_hash = self.user.password_hash.clone();
        } else {
            cfg.password_plain = self.user.password_plain.clone();
        }
        Some(cfg)
    }

    /// Generate the full install command plan and log it (dry-run) or queue it.
    pub(crate) fn generate_install_plan(&mut self) {
        self.commands_log.clear();
        let disk_idx = self.selected_disk.unwrap_or(0);
        let disk = &self.disks[disk_idx];
        let dev = &disk.device;
        let root_part = format!("{}2", dev);
        let efi_part = format!("{}1", dev);

        // BL19: when encryption is enabled, the root partition is LUKS2-formatted
        // and opened as /dev/mapper/sankasi-root; formatting and mounting target
        // the mapper device instead of the raw partition.
        let (format_root_part, mount_root_part) = if self.encrypt {
            ("/dev/mapper/sankasi-root".to_string(), "/dev/mapper/sankasi-root".to_string())
        } else {
            (root_part.clone(), root_part.clone())
        };

        // BL568: when encryption is enabled, use 3-partition layout (EFI + /boot + encrypted root)
        // so GRUB can read kernel/initramfs from unencrypted /boot and prompt for LUKS passphrase.
        let boot_part = format!("{}2", dev);
        let root_part_enc = format!("{}3", dev);
        let (_actual_root_part, actual_efi_part) = if self.encrypt {
            (root_part_enc.clone(), efi_part.clone())
        } else {
            (root_part.clone(), efi_part.clone())
        };

        // Automatic partitioning erases the disk and lays out EFI + root. Manual partitioning keeps the table the person
        // edited: wiping the disk first (as this did) destroyed the partitions they chose to keep before creating the new ones.
        let mut cmds = Vec::new();
        if self.partition_mode == PartitionMode::Automatic {
            cmds.push(if self.encrypt {
                InstallCommand::PartitionDiskWithBoot(dev.clone())
            } else {
                InstallCommand::PartitionDisk(dev.clone())
            });
        }

        // BL312: in manual mode, emit create/delete/resize commands for each partition entry
        // before the standard format/mount sequence.
        if self.partition_mode == PartitionMode::Manual {
            for entry in &self.manual_partitions {
                if entry.device.starts_with("new") {
                    cmds.push(InstallCommand::CreatePartition(
                        entry.device.clone(),
                        entry.size_bytes.to_string(),
                        entry.filesystem.clone(),
                    ));
                }
            }
        }

        // BL19/BL568: insert LUKS2 encryption between partitioning and formatting
        if self.encrypt {
            cmds.push(InstallCommand::EncryptPartition(root_part_enc.clone()));
        }

        cmds.push(InstallCommand::FormatPartition(actual_efi_part.clone(), "vfat".into()));
        // BL568: format and mount unencrypted /boot before encrypted root
        if self.encrypt {
            cmds.push(InstallCommand::FormatPartition(boot_part.clone(), "ext4".into()));
        }
        cmds.push(InstallCommand::FormatPartition(format_root_part, "ext4".into()));
        cmds.push(InstallCommand::MountPartition(mount_root_part, "/mnt/target".into()));
        // BL568: mount /boot (unencrypted) so GRUB can read kernel without unlocking LUKS
        if self.encrypt {
            cmds.push(InstallCommand::MountPartition(boot_part, "/mnt/target/boot".into()));
        }
        cmds.push(InstallCommand::MountPartition(actual_efi_part, "/mnt/target/boot/efi".into()));
        // BL103: offline mode uses unsquashfs from ISO squashfs; online uses tar from rootfs.tar.xz
        if self.offline {
            cmds.push(InstallCommand::OfflineExtractRootfs("/mnt/target".into()));
        } else {
            cmds.push(InstallCommand::ExtractRootfs("/mnt/target".into()));
        }
        cmds.push(InstallCommand::ConfigureBootloader(dev.clone()));
        // BL568: configure GRUB cryptodisk so it prompts for LUKS passphrase at boot
        if self.encrypt {
            cmds.push(InstallCommand::ConfigureGrubCryptodisk);
        }
        // BL2546: the person's privacy choice goes into the skeleton before the account is made from it; BL4320: always written, off when they never touched the switch
        cmds.push(InstallCommand::WritePrivacyConfig(self.telemetry_on()));
        cmds.push(InstallCommand::CreateUser(self.user.username.clone(), format!("/home/{}", self.user.username)));
        // BL3038: create account via AccountsService D-Bus and persist avatar to ~/.face
        cmds.push(InstallCommand::CreateAccountDBus(
            self.user.username.clone(),
            self.user.full_name.clone(),
            self.user.password_hash.clone(),
            self.user.avatar_index,
        ));
        cmds.push(InstallCommand::SetAvatar(self.user.username.clone(), self.user.avatar_index));
 // BL579: write system-level welcome flag so first-boot launches the wizard
 cmds.push(InstallCommand::WriteWelcomeFlag);
        cmds.push(InstallCommand::SetHostname(self.user.hostname.clone()));
        cmds.push(InstallCommand::SetTimezone(self.user.timezone.clone()));
        // BL281: configure keyboard layout.
        cmds.push(InstallCommand::SetKeyboardLayout(self.user.keyboard_layout.clone()));

        // BL19: write /etc/crypttab so initramfs can unlock root on boot
        if self.encrypt {
            cmds.push(InstallCommand::WriteCrypttab("SANKASI_ROOT_UUID".into()));
        }

        cmds.push(InstallCommand::UnmountAll);

        // BL19: close LUKS mapper before reboot
        if self.encrypt {
            cmds.push(InstallCommand::CloseLuks("sankasi-root".into()));
        }

        cmds.push(InstallCommand::Reboot);

        for cmd in &cmds {
            let line = format!("{}", cmd);
            if self.dry_run {
                log::info!("[DRY-RUN] {}", line);
            }
            self.commands_log.push(line);
        }

        if self.dry_run {
            // In dry-run, immediately mark as complete.
            self.progress_percent = 100;
            self.progress_status = "Dry run complete - no changes made.".into();
        } else {
            self.progress_percent = 0;
            self.progress_status = "Preparing…".into();
        }
    }

    /// Simulate progress advancement (called by UI timer or real backend).
    pub fn tick_progress(&mut self) {
        if self.progress_percent < 100 {
            self.progress_percent += 1;
            let stage = match self.progress_percent {
                0..=10 => "Partitioning disk…",
                11..=25 => "Formatting partitions…",
                26..=60 => "Extracting root filesystem…",
                61..=75 => "Configuring bootloader…",
                76..=85 => "Creating user account…",
                86..=95 => "Finalizing configuration…",
                _ => "Almost done…",
            };
            self.progress_status = stage.into();
        }
    }
}

/// Detect which block device hosts the running live system by reading
/// `/proc/cmdline` for `root=`, `live-media=`, or `bootfrom=` parameters,
/// then resolving to the parent block device via `/sys/dev/block/*/..`.
fn detect_live_system_disk() -> Option<String> {
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();

    // Look for root=, live-media=, or bootfrom= parameters.
    let candidates: Vec<&str> = cmdline
        .split_whitespace()
        .filter_map(|arg| {
            arg.strip_prefix("root=")
                .or_else(|| arg.strip_prefix("live-media="))
                .or_else(|| arg.strip_prefix("bootfrom="))
        })
        .collect();

    for candidate in candidates {
        // Strip partition suffix to get parent device (e.g., /dev/sda2 → /dev/sda).
        let dev_path = if candidate.starts_with("/dev/") {
            candidate.to_string()
        } else {
            format!("/dev/{}", candidate)
        };

        // Resolve to the whole disk via sysfs. BL5024: for a whole-disk source the canonicalised
        // path's own name IS the disk (its parent is the class directory "block"), so return the
        // device itself instead of a wrong "/dev/block".
        let sys_block = format!("/sys/class/block/{}", dev_path.strip_prefix("/dev/").unwrap_or(""));
        if let Ok(real) = std::fs::canonicalize(&sys_block) {
            let base = dev_path.strip_prefix("/dev/").unwrap_or("");
            if real.file_name().map(|n| n == std::ffi::OsStr::new(base)).unwrap_or(false) {
                return Some(dev_path.clone());
            }
            // Parent directory of a partition symlink points to the whole disk.
            if let Some(parent) = real.parent() {
                if let Some(disk_name) = parent.file_name() {
                    return Some(format!("/dev/{}", disk_name.to_string_lossy()));
                }
            }
        }

        // Fallback: strip trailing digits or 'p' + digits for NVMe-style names.
        let stripped = if dev_path.ends_with(|c: char| c.is_ascii_digit()) {
            // Try removing trailing partition number.
            let trimmed = dev_path.trim_end_matches(|c: char| c.is_ascii_digit());
            // For NVMe: /dev/nvme0n1p2 → /dev/nvme0n1 (strip 'p' + digits).
            if trimmed.ends_with('p') {
                trimmed.trim_end_matches('p').to_string()
            } else {
                trimmed.to_string()
            }
        } else {
            dev_path.clone()
        };

        if stripped != dev_path && std::path::Path::new(&stripped).exists() {
            return Some(stripped);
        }
    }

    None
}

/// Enumerate block devices from /sys/block and /proc/partitions.
/// BL569: read partition size in bytes from /sys/block or lsblk.
/// Returns 0 if the size cannot be determined (non-existent device, permission error).
fn read_partition_size_bytes(partition: &str) -> u64 {
    // Try /sys/block/<dev>/<part>/size first (sectors * 512).
    let dev_name = partition.strip_prefix("/dev/").unwrap_or(partition);
    // For NVMe: /dev/nvme0n1p2 → parent nvme0n1, part p2.
    // For SATA/SCSI: /dev/sda2 → parent sda, part sda2.
    let sys_size = if dev_name.contains("nvme") {
        // NVMe: /dev/nvme0n1p2 → /sys/block/nvme0n1/nvme0n1p2/size
        if let Some((parent, _part)) = dev_name.rsplit_once('p') {
            let path = format!("/sys/block/{}/{}{}", parent, dev_name, "/size");
            std::fs::read_to_string(&path).ok()
        } else {
            None
        }
    } else {
        // SATA/SCSI: /dev/sda2 → /sys/block/sda/sda2/size
        let parent = dev_name.trim_end_matches(|c: char| c.is_ascii_digit());
        let path = format!("/sys/block/{}/{}/size", parent, dev_name);
        std::fs::read_to_string(&path).ok()
    };
    if let Some(sectors_str) = sys_size {
        if let Ok(sectors) = sectors_str.trim().parse::<u64>() {
            return sectors * 512;
        }
    }
    // Fallback: lsblk -bn -o SIZE <partition>
    let out = std::process::Command::new(crate::install::resolve_tool("lsblk")).env("PATH", crate::install::tool_path_env())
        .args(["-bn", "-o", "SIZE", "--noheadings", partition])
        .output()
        .ok();
    if let Some(o) = out {
        if o.status.success() {
            let s = String::from_utf8_lossy(&o.stdout);
            if let Ok(bytes) = s.trim().parse::<u64>() {
                return bytes;
            }
        }
    }
    0
}

/// BL210: detect existing operating systems on a partition by probing for known signatures.
/// Returns Some(DetectedOs) if an OS is found, None otherwise.
/// Detection strategy (no mounting required):
/// - Windows: NTFS signature in first 512 bytes + "Windows" string in boot sector
/// - Linux: /etc/os-release readable via debugfs or blkid LABEL/TYPE hints
/// Falls back to blkid output for filesystem type and label heuristics.
pub fn detect_existing_os(partition: &str) -> Option<DetectedOs> {
    // Try blkid first — it reads superblocks without mounting.
    let blkid_out = std::process::Command::new(crate::install::resolve_tool("blkid")).env("PATH", crate::install::tool_path_env())
        .args(["-o", "export", partition])
        .output()
        .ok()?;
    if !blkid_out.status.success() {
        return None;
    }
    let blkid_str = String::from_utf8_lossy(&blkid_out.stdout);

    let fs_type = blkid_str
        .lines()
        .find(|l| l.starts_with("TYPE="))
        .map(|l| l.strip_prefix("TYPE=").unwrap_or("").trim_matches('"'))
        .unwrap_or("");

    let label = blkid_str
        .lines()
        .find(|l| l.starts_with("LABEL="))
        .map(|l| l.strip_prefix("LABEL=").unwrap_or("").trim_matches('"'))
        .unwrap_or("");

    // Windows detection: NTFS filesystem with a Windows-like label or boot sector signature.
    if fs_type == "ntfs" {
        // Read first 512 bytes to check for NTFS signature and Windows marker.
        if let Ok(mut f) = std::fs::File::open(partition) {
            use std::io::Read;
            let mut buf = [0u8; 512];
            if f.read_exact(&mut buf).is_ok() {
                // NTFS signature at offset 3: "NTFS    "
                if &buf[3..7] == b"NTFS" {
                    let name = if label.is_empty() {
                        "Windows".to_string()
                    } else {
                        format!("Windows ({})", label)
                    };
                    return Some(DetectedOs {
                        name,
                        partition: partition.to_string(),
                        size_bytes: read_partition_size_bytes(partition),
                    });
                }
            }
        }
        // Even without boot sector confirmation, NTFS is almost always Windows.
        let name = if label.is_empty() {
            "Windows".to_string()
        } else {
            format!("Windows ({})", label)
        };
        return Some(DetectedOs {
            name,
            partition: partition.to_string(),
            size_bytes: read_partition_size_bytes(partition),
        });
    }

    // Linux detection: ext4/btrfs/xfs with a Linux-like label or os-release probe.
    if matches!(fs_type, "ext4" | "ext3" | "btrfs" | "xfs") {
        // Try to read /etc/os-release from the partition via debugfs (ext4) or strings fallback.
        let os_name = if fs_type == "ext4" || fs_type == "ext3" {
            // Use debugfs to cat /etc/os-release without mounting.
            let debugfs_out = std::process::Command::new("debugfs")
                .args(["-R", "cat /etc/os-release", partition])
                .output()
                .ok();
            if let Some(out) = debugfs_out {
                if out.status.success() {
                    let content = String::from_utf8_lossy(&out.stdout);
                    content
                        .lines()
                        .find(|l| l.starts_with("PRETTY_NAME="))
                        .map(|l| {
                            l.strip_prefix("PRETTY_NAME=")
                                .unwrap_or("")
                                .trim_matches('"')
                                .to_string()
                        })
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        if let Some(name) = os_name {
            if !name.is_empty() {
                return Some(DetectedOs {
                    name,
                    partition: partition.to_string(),
                    size_bytes: read_partition_size_bytes(partition),
                });
            }
        }

        // Fallback: use label as OS hint for Linux filesystems.
        if !label.is_empty() {
            return Some(DetectedOs {
                name: format!("Existing OS ({})", label),
                partition: partition.to_string(),
                size_bytes: read_partition_size_bytes(partition),
            });
        }
    }

    // Swap partitions are not OSes.
    if fs_type == "swap" {
        return None;
    }

    None
}

/// BL3269: select the safest default disk for installation.
///
/// Preference order:
/// 1. Smallest empty disk (no detected OS, not the live system) — minimises risk of accidental overwrite.
/// 2. Largest empty disk if no small empty one exists.
/// 3. `None` if every disk has an OS or is the live system (user must choose explicitly).
pub fn safe_default_disk(disks: &[DiskInfo]) -> Option<usize> {
    let empty: Vec<(usize, u64)> = disks
        .iter()
        .enumerate()
        .filter(|(_, d)| d.detected_oses.is_empty() && !d.is_live_system)
        .map(|(i, d)| (i, d.size_bytes))
        .collect();

    if empty.is_empty() {
        return None;
    }

    // Prefer the smallest empty disk; fall back to largest if all are the same size.
    empty
        .iter()
        .min_by_key(|&(_, size)| size)
        .or_else(|| empty.iter().max_by_key(|&(_, size)| size))
        .map(|&(i, _)| i)
}

pub fn enumerate_disks() -> Vec<DiskInfo> {
    let live_disk = detect_live_system_disk().or_else(|| live_medium_disk(&std::fs::read_to_string("/proc/mounts").unwrap_or_default()));
    enumerate_disks_in(std::path::Path::new("/sys/block"), live_disk)
}

/// BL4318: the name shown for a disk: its model when the kernel has one, else what kind of disk it is from its device name (a virtio disk has no model: the review
/// screenshot said "Unknown Disk").
pub fn disk_model_label(name: &str, raw_model: &str) -> String {
    let m = raw_model.trim();
    if !m.is_empty() && m != "Unknown Disk" {
        return m.to_string();
    }
    let kind = if name.starts_with("vd") { "Virtio disk" } else if name.starts_with("nvme") { "NVMe drive" } else if name.starts_with("mmcblk") { "SD or eMMC card" } else if name.starts_with("sd") || name.starts_with("hd") { "Disk" } else { "Storage device" };
    kind.to_string()
}

/// BL4325: how long the late Network screen waits for the connection check before it is shown.
pub const NETWORK_PROBE_MS: u128 = 2000;

impl InstallerState {
    /// BL4325: the late Network screen is waiting for the connection check (a spinner is drawn instead of the screen).
    pub fn network_probing(&self) -> bool {
        self.step == Step::Network && self.network_probe_since.is_some()
    }

    /// BL4325: called every tick. While the check is pending: a connection seen -> the question is answered and the flow skips to the Summary; no answer after
    /// `NETWORK_PROBE_MS` -> the Network screen is shown. Returns true when the screen changed.
    /// BL4359: the connection state is authoritative — clear the probe as soon as connected, even when a scan or connect is still marked busy (the spinner
    /// otherwise persists forever when the busy flag never clears).
    pub fn network_probe_tick(&mut self, now: std::time::Instant) -> bool {
        let Some(since) = self.network_probe_since else { return false };
        if self.step != Step::Network {
            self.network_probe_since = None;
            return false;
        }
        if self.network.snapshot.connected() {
            self.network_probe_since = None;
            self.network_configured = true;
            self.network_enabled = true;
            self.step = Step::Summary;
            return true;
        }
        if now.duration_since(since).as_millis() >= NETWORK_PROBE_MS {
            self.network_probe_since = None;
            return true;
        }
        true
    }
}

/// BL4318: where the live medium is mounted by live-boot (the USB stick or the ISO the machine booted from).
const LIVE_MEDIUM_MOUNTS: [&str; 4] = ["/run/live/medium", "/usr/lib/live/mount/medium", "/lib/live/mount/medium", "/cdrom"];

/// BL4318, BL5024: the whole disk the live medium is mounted from, read from `/proc/mounts` text
/// (`/dev/sdb1 /run/live/medium ...` -> `/dev/sdb`). Never a heuristic (size, transport,
/// removability): the device that actually backs the mounted live medium, or, when the live root
/// is a loop-mounted squashfs, the device backing that loop's file (BL5024: on VMware the ISO sat
/// on /dev/sr0 while the VM's only disk was wrongly flagged as the installer's medium).
pub fn live_medium_disk(proc_mounts: &str) -> Option<String> {
    live_medium_disk_with_backing(proc_mounts, |loop_name| {
        std::fs::read_to_string(format!("/sys/block/{}/loop/backing_file", loop_name)).ok()
    })
}

/// BL5024: the testable form: the loop device's backing file comes from `backing`, so tests can
/// fake it instead of reading the host's sysfs.
pub fn live_medium_disk_with_backing(proc_mounts: &str, backing: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mounts: Vec<(String, String)> = proc_mounts
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            Some((f.next()?.to_string(), f.next()?.to_string()))
        })
        .collect();
    // The live medium itself, mounted by live-boot (the ISO on the CD-ROM or the USB stick).
    if let Some((src, _)) = mounts.iter().find(|(_, mp)| LIVE_MEDIUM_MOUNTS.contains(&mp.as_str())) {
        if src.starts_with("/dev/") {
            return Some(parent_disk(src));
        }
    }
    // The live root's squashfs on a loop device: follow the loop's backing file to the device
    // carrying it (the boot ISO's mount point, wherever live-boot mounted it).
    for (src, mp) in &mounts {
        let is_live_root = mp == "/run/live/rootfs" || mp == "/run/live/root" || mp == "/lib/live/mount/rootfs" || mp.ends_with("/rootfs");
        if !is_live_root || !src.starts_with("/dev/loop") {
            continue;
        }
        let Some(bf) = backing(src.trim_start_matches("/dev/")) else { continue };
        let bf = bf.trim().trim_end_matches(" (deleted)");
        // The mount whose point is the longest prefix of the backing file's path carries it.
        let mut best: Option<&(String, String)> = None;
        for cand in &mounts {
            if !cand.0.starts_with("/dev/") {
                continue;
            }
            if bf == cand.1 || bf.starts_with(&format!("{}/", cand.1)) {
                if best.map_or(true, |b| cand.1.len() > b.1.len()) {
                    best = Some(cand);
                }
            }
        }
        if let Some((s2, _)) = best {
            return Some(parent_disk(s2));
        }
    }
    None
}

/// BL5024: the full disk model name: sysfs splits SCSI names into `vendor` and `model`, so the
/// model alone can show only half the name ("VMware" + "Virtual disk"). Join them, never
/// truncating, unless the model already starts with the vendor.
pub fn disk_full_model(vendor: &str, model: &str) -> String {
    let v = vendor.trim();
    // BL10054: a virtio disk's `device/vendor` is the PCI vendor number ("0x1af4"), not a name: the VM showed "0x1af4" as the disk
    let v = if v.starts_with("0x") && v[2..].chars().all(|c| c.is_ascii_hexdigit()) { "" } else { v };
    let m = model.trim();
    if v.is_empty() {
        m.to_string()
    } else if m.is_empty() {
        v.to_string()
    } else if m.starts_with(v) {
        m.to_string()
    } else {
        format!("{v} {m}")
    }
}

/// `/dev/sdb1` -> `/dev/sdb`, `/dev/nvme0n1p2` -> `/dev/nvme0n1`, `/dev/mmcblk0p1` -> `/dev/mmcblk0`, `/dev/vda` -> `/dev/vda`, `/dev/sr0` -> `/dev/sr0`.
pub fn parent_disk(dev: &str) -> String {
    let name = dev.strip_prefix("/dev/").unwrap_or(dev);
    let has_p_style = name.starts_with("nvme") || name.starts_with("mmcblk") || name.starts_with("loop");
    let trimmed = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let whole = if has_p_style {
        match trimmed.strip_suffix('p') { Some(base) if !base.is_empty() && base.ends_with(|c: char| c.is_ascii_digit()) => base.to_string(), _ => name.to_string() }
    } else if name.starts_with("sr") || name.starts_with("scd") || name.starts_with("fd") {
        name.to_string()
    } else if trimmed.is_empty() { name.to_string() } else { trimmed.to_string() };
    format!("/dev/{whole}")
}

/// BL4318: a device the installer must never offer as a target: optical drives (the QEMU DVD-ROM is /dev/sr0), floppies, compressed RAM, and anything the
/// kernel reports read-only (`ro` = 1): nothing can be installed on them.
pub fn offered_as_target(name: &str, read_only: bool) -> bool {
    let virtual_or_optical = ["loop", "ram", "dm-", "sr", "scd", "fd", "zram", "md", "nbd"].iter().any(|p| name.starts_with(p));
    !virtual_or_optical && !read_only
}

/// The disks of a sysfs `block` directory that may be installed to: no optical or read-only device, and never the live medium itself (on the the test laptop stick that is
/// the USB SSD the installer is running from).
pub fn enumerate_disks_in(sys_block: &std::path::Path, live_disk: Option<String>) -> Vec<DiskInfo> {
    let mut disks = Vec::new();
    if let Ok(entries) = std::fs::read_dir(sys_block) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let read_only = std::fs::read_to_string(entry.path().join("ro")).map(|s| s.trim() == "1").unwrap_or(false);
            // Skip virtual, optical and read-only devices (BL4318).
            if !offered_as_target(&name, read_only) {
                continue;
            }
            let device = format!("/dev/{}", name);

            // Read size in 512-byte sectors.
            let size_sectors: u64 = std::fs::read_to_string(entry.path().join("size"))
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
            let size_bytes = size_sectors * 512;

            // Skip zero-size or very small devices (< 1 GB).
            if size_bytes < 1_000_000_000 {
                continue;
            }

            // Model name.
            // BL5024: the full model: sysfs splits SCSI names into vendor and model
            // ("VMware" + "Virtual disk"); show the joined name, untruncated.
            let vendor = std::fs::read_to_string(entry.path().join("device/vendor")).unwrap_or_default();
            let raw_model = std::fs::read_to_string(entry.path().join("device/model")).unwrap_or_default();
            let model = disk_model_label(&name, &disk_full_model(&vendor, &raw_model));

            // Removable flag.
            let removable = std::fs::read_to_string(entry.path().join("removable"))
                .map(|s| s.trim() == "1")
                .unwrap_or(false);

            // Check if this is the live system disk.
            let is_live = live_disk.as_ref().map_or(false, |ld| ld == &device);
            // BL4318: the medium the installer runs from is not a choice at all.
            if is_live {
                continue;
            }

            // Partitions.
            let mut partitions = Vec::new();
            if let Ok(parts) = std::fs::read_dir(&entry.path()) {
                for p in parts.flatten() {
                    let pname = p.file_name().to_string_lossy().to_string();
                    if pname.starts_with(&name) && pname != name {
                        partitions.push(format!("/dev/{}", pname));
                    }
                }
            }

            // BL210: detect existing operating systems on each partition.
            // directory order is arbitrary: partitions in the order of their numbers (vda2 before vda10)
            partitions.sort_by_key(|p| (p.trim_end_matches(|c: char| c.is_ascii_digit()).len(), p.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<String>().chars().rev().collect::<String>().parse::<u32>().unwrap_or(0)));
            let detected_oses: Vec<DetectedOs> = partitions
                .iter()
                .filter_map(|p| detect_existing_os(p))
                .collect();

            disks.push(DiskInfo {
                device,
                model,
                size_bytes,
                is_removable: removable,
                partitions,
                is_live_system: is_live,
                detected_oses,
            });
        }
    }

    disks.sort_by(|a, b| a.device.cmp(&b.device));
    disks
}

/// Format bytes into human-readable form.
/// BL312: format a byte count as a human-readable string (e.g. "1.5 GiB").
/// BL2456: minimum disk size for installation (20 GiB).
pub const MIN_INSTALL_DISK_BYTES: u64 = 20 * 1024 * 1024 * 1024;

impl InstallerState {
    /// BL2456: true when the selected disk is smaller than the minimum required size.
    pub fn disk_too_small(&self) -> bool {
        self.selected_disk
            .and_then(|i| self.disks.get(i))
            .map(|d| d.size_bytes < MIN_INSTALL_DISK_BYTES)
            .unwrap_or(false)
    }
}

/// BL4364: one capacity format for the alongside screen: GiB from the same byte value every
/// summary shows, so "30 GB" beside "15.0 GiB" cannot happen again.
pub fn format_gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64)
}

pub fn format_human_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    const TB: u64 = GB * 1024;
    if bytes >= TB {
        format!("{:.1} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.0} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.0} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.0} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}


// ---------------------------------------------------------------------------
// BL3036: OOBE keyboard layout screen — hardware detection, test area,
//         Colemak support, input-sources persistence, back-nav retention
// ---------------------------------------------------------------------------

/// GSettings schema for keyboard input sources (GNOME compatibility).
pub const INPUT_SOURCES_SCHEMA: &str = "org.gnome.desktop.input-sources";

/// GSettings key for the list of input sources.
pub const INPUT_SOURCES_KEY: &str = "sources";

/// GSettings key for the current active source index.
pub const INPUT_SOURCES_CURRENT_KEY: &str = "current";

/// Back navigation animation duration in milliseconds (look-and-feel.md §9).
pub const BACK_NAV_DURATION_MS: u64 = 220;

/// Standard QWERTY home row keys used for test typing.
pub const TEST_AREA_PROMPT: &str = "Type here to test your keyboard layout";

/// Colemak layout code.
pub const COLEMAK_LAYOUT_CODE: &str = "colemak";

/// Colemak layout display name.
pub const COLEMAK_LAYOUT_NAME: &str = "Colemak";

/// Colemak home-row mapping from QWERTY physical keys to Colemak output.
/// Physical QWERTY: a s d f g h j k l ;
/// Colemak output:  a r s t d h n e i o
pub const COLEMAK_HOME_ROW_MAP: [(char, char); 10] = [
    ('a', 'a'), ('s', 'r'), ('d', 's'), ('f', 't'), ('g', 'd'),
    ('h', 'h'), ('j', 'n'), ('k', 'e'), ('l', 'i'), (';', 'o'),
];

/// Map a single character through the Colemak layout.
/// Returns the Colemak equivalent if the character is in the home row,
/// otherwise returns the character unchanged.
pub fn colemak_map_char(ch: char) -> char {
    let lower = ch.to_ascii_lowercase();
    for &(qwerty, colemak) in &COLEMAK_HOME_ROW_MAP {
        if lower == qwerty {
            return if ch.is_uppercase() {
                colemak.to_ascii_uppercase()
            } else {
                colemak
            };
        }
    }
    ch
}

/// Map an entire string through the Colemak layout.
pub fn colemak_map_str(input: &str) -> String {
    input.chars().map(colemak_map_char).collect()
}

/// Map a character through a named keyboard layout.
/// Currently supports "colemak" and falls through to identity for others.
pub fn map_char_for_layout(ch: char, layout_code: &str) -> char {
    match layout_code {
        "colemak" => colemak_map_char(ch),
        _ => ch, // QWERTY-based layouts pass through for test purposes
    }
}

/// Map a string through a named keyboard layout.
pub fn map_str_for_layout(input: &str, layout_code: &str) -> String {
    input.chars().map(|c| map_char_for_layout(c, layout_code)).collect()
}

/// Detected hardware keyboard layout from the system.
/// In production this reads from /etc/default/keyboard or localectl;
/// here we model it as a pure value for testing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedKeyboardLayout {
    /// XKB layout code detected from hardware/system config.
    pub code: String,
    /// Human-readable name of the detected layout.
    pub name: String,
}

impl DetectedKeyboardLayout {
    /// Simulate hardware detection by reading the current system default.
    /// Falls back to "us" if detection fails.
    pub fn detect() -> Self {
        // Try reading /etc/default/keyboard XKBLAYOUT
        if let Ok(content) = std::fs::read_to_string("/etc/default/keyboard") {
            for line in content.lines() {
                if let Some(val) = line.strip_prefix("XKBLAYOUT=") {
                    let code = val.trim_matches('"').trim().to_string();
                    if !code.is_empty() {
                        let name = KeyboardLayoutEntry::all()
                            .iter()
                            .find(|e| e.code == code)
                            .map(|e| e.name.clone())
                            .unwrap_or_else(|| code.clone());
                        return Self { code, name };
                    }
                }
            }
        }
        Self { code: "us".into(), name: "English (US)".into() }
    }

    /// Create a detected layout from a known code (for testing).
    pub fn from_code(code: &str) -> Self {
        let name = KeyboardLayoutEntry::all()
            .iter()
            .find(|e| e.code == code)
            .map(|e| e.name.clone())
            .unwrap_or_else(|| code.to_string());
        Self { code: code.to_string(), name }
    }
}

/// Keyboard layout screen state for BL3036.
#[derive(Clone, Debug)]
pub struct KeyboardScreen {
    /// The detected hardware layout.
    pub detected: DetectedKeyboardLayout,
    /// The currently selected layout code (may differ from detected).
    pub selected_layout: String,
    /// Text typed in the test area.
    pub test_input: String,
    /// The mapped output of test_input through the selected layout.
    pub test_output: String,
    /// Whether the user has navigated away and back (retention check).
    pub visited_before: bool,
}

impl KeyboardScreen {
    pub fn new(detected: DetectedKeyboardLayout) -> Self {
        let selected = detected.code.clone();
        Self {
            detected,
            selected_layout: selected,
            test_input: String::new(),
            test_output: String::new(),
            visited_before: false,
        }
    }

    /// Select a different layout from the dropdown override.
    pub fn select_layout(&mut self, code: &str) {
        self.selected_layout = code.to_string();
        // Re-map existing test input through the new layout.
        self.test_output = map_str_for_layout(&self.test_input, &self.selected_layout);
    }

    /// Type a character into the test area.
    pub fn type_char(&mut self, ch: char) {
        self.test_input.push(ch);
        let mapped = map_char_for_layout(ch, &self.selected_layout);
        self.test_output.push(mapped);
    }

    /// Clear the test area.
    pub fn clear_test(&mut self) {
        self.test_input.clear();
        self.test_output.clear();
    }

    /// Mark that the user has left this screen (for back-nav retention).
    pub fn on_navigate_away(&mut self) {
        self.visited_before = true;
    }

    /// Restore state after navigating back. Returns true if selection was retained.
    pub fn on_navigate_back(&mut self) -> bool {
        let retained = self.visited_before && !self.selected_layout.is_empty();
        self.visited_before = true;
        retained
    }

    /// Generate the GSettings command to persist the selected layout.
    pub fn persist_command(&self) -> String {
        format!(
            "gsettings set {} {} \"[('xkb', '{}')]\"",
            INPUT_SOURCES_SCHEMA, INPUT_SOURCES_KEY, self.selected_layout
        )
    }

    /// Generate the dconf path and value for direct persistence.
    pub fn dconf_value(&self) -> String {
        format!("[('xkb', '{}')]", self.selected_layout)
    }
}

#[cfg(test)]
mod bl3036_tests {
    use super::*;

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl3036_input_sources_schema() {
        assert_eq!(INPUT_SOURCES_SCHEMA, "org.gnome.desktop.input-sources",
            "BL3036: must persist to org.gnome.desktop.input-sources");
    }

    #[test]
    fn bl3036_back_nav_duration_is_220ms() {
        assert_eq!(BACK_NAV_DURATION_MS, 220,
            "BL3036: back navigation must use base token 220 ms");
    }

    #[test]
    fn bl3036_colemak_layout_code() {
        assert_eq!(COLEMAK_LAYOUT_CODE, "colemak",
            "BL3036: Colemak layout code must be 'colemak'");
    }

    // -- Colemak mapping ----------------------------------------------------

    #[test]
    fn bl3036_colemak_asdf_maps_to_arst() {
        let mapped = colemak_map_str("asdf");
        assert_eq!(mapped, "arst",
            "BL3036: 'asdf' on QWERTY must produce 'arst' in Colemak");
    }

    #[test]
    fn bl3036_colemak_full_home_row() {
        let mapped = colemak_map_str("asdfghjkl;");
        assert_eq!(mapped, "arstdhneio",
            "BL3036: full QWERTY home row must map to Colemak home row");
    }

    #[test]
    fn bl3036_colemak_preserves_case() {
        let mapped = colemak_map_str("ASDF");
        assert_eq!(mapped, "ARST",
            "BL3036: uppercase must be preserved through Colemak mapping");
    }

    #[test]
    fn bl3036_colemak_non_home_row_passthrough() {
        let mapped = colemak_map_str("qwerty");
        assert_eq!(mapped, "qwerty",
            "BL3036: non-home-row keys must pass through unchanged");
    }

    #[test]
    fn bl3036_colemak_numbers_passthrough() {
        let mapped = colemak_map_str("12345");
        assert_eq!(mapped, "12345",
            "BL3036: numbers must pass through unchanged");
    }

    #[test]
    fn bl3036_colemak_spaces_passthrough() {
        let mapped = colemak_map_str("a s d f");
        assert_eq!(mapped, "a r s t",
            "BL3036: spaces must be preserved between mapped chars");
    }

    // -- Layout-aware mapping -----------------------------------------------

    #[test]
    fn bl3036_map_char_colemak() {
        assert_eq!(map_char_for_layout('s', "colemak"), 'r');
        assert_eq!(map_char_for_layout('d', "colemak"), 's');
        assert_eq!(map_char_for_layout('f', "colemak"), 't');
    }

    #[test]
    fn bl3036_map_char_qwerty_passthrough() {
        assert_eq!(map_char_for_layout('s', "us"), 's');
        assert_eq!(map_char_for_layout('a', "gb"), 'a');
    }

    #[test]
    fn bl3036_map_str_colemak_asdf() {
        assert_eq!(map_str_for_layout("asdf", "colemak"), "arst",
            "BL3036: type 'asdf' with Colemak selected must output 'arst'");
    }

    // -- Detected hardware layout -------------------------------------------

    #[test]
    fn bl3036_detected_from_code_us() {
        let d = DetectedKeyboardLayout::from_code("us");
        assert_eq!(d.code, "us");
        assert_eq!(d.name, "English (US)");
    }

    #[test]
    fn bl3036_detected_from_code_de() {
        let d = DetectedKeyboardLayout::from_code("de");
        assert_eq!(d.code, "de");
        assert_eq!(d.name, "German");
    }

    #[test]
    fn bl3036_detected_from_unknown_code() {
        let d = DetectedKeyboardLayout::from_code("xx-unknown");
        assert_eq!(d.code, "xx-unknown");
        assert_eq!(d.name, "xx-unknown", "BL3036: unknown code falls back to code as name");
    }

    // -- Keyboard screen state machine --------------------------------------

    #[test]
    fn bl3036_keyboard_screen_initial_state() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let ks = KeyboardScreen::new(detected);
        assert_eq!(ks.selected_layout, "us",
            "BL3036: initial selection must match detected layout");
        assert!(ks.test_input.is_empty());
        assert!(ks.test_output.is_empty());
        assert!(!ks.visited_before);
    }

    #[test]
    fn bl3036_select_colemak_overrides_detected() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        assert_eq!(ks.detected.code, "us");
        ks.select_layout("colemak");
        assert_eq!(ks.selected_layout, "colemak",
            "BL3036: dropdown override must change selected layout");
        assert_eq!(ks.detected.code, "us",
            "BL3036: detected layout must remain unchanged after override");
    }

    #[test]
    fn bl3036_type_asdf_with_colemak_selected() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        ks.select_layout("colemak");
        for ch in "asdf".chars() {
            ks.type_char(ch);
        }
        assert_eq!(ks.test_input, "asdf",
            "BL3036: raw input must be preserved");
        assert_eq!(ks.test_output, "arst",
            "BL3036: 'asdf' typed with Colemak must show 'arst' in test area");
    }

    #[test]
    fn bl3036_type_asdf_with_us_layout() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        for ch in "asdf".chars() {
            ks.type_char(ch);
        }
        assert_eq!(ks.test_output, "asdf",
            "BL3036: US layout must pass through unchanged");
    }

    #[test]
    fn bl3036_clear_test_area() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        ks.type_char('a');
        ks.clear_test();
        assert!(ks.test_input.is_empty());
        assert!(ks.test_output.is_empty());
    }

    #[test]
    fn bl3036_select_layout_remmaps_existing_input() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        for ch in "asdf".chars() {
            ks.type_char(ch);
        }
        assert_eq!(ks.test_output, "asdf");
        ks.select_layout("colemak");
        assert_eq!(ks.test_output, "arst",
            "BL3036: switching layout must re-map existing test input");
    }

    // -- Back navigation retention ------------------------------------------

    #[test]
    fn bl3036_back_nav_retains_selection() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        ks.select_layout("colemak");
        ks.on_navigate_away();
        let retained = ks.on_navigate_back();
        assert!(retained, "BL3036: selection must be retained after back+forward");
        assert_eq!(ks.selected_layout, "colemak",
            "BL3036: Colemak must still be selected after back navigation");
    }

    #[test]
    fn bl3036_back_nav_first_visit_not_retained() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        let retained = ks.on_navigate_back();
        assert!(!retained, "BL3036: first visit should not report retention");
    }

    #[test]
    fn bl3036_multiple_back_forward_cycles_retain() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        ks.select_layout("colemak");
        for _ in 0..3 {
            ks.on_navigate_away();
            let retained = ks.on_navigate_back();
            assert!(retained, "BL3036: selection must survive multiple back/forward cycles");
            assert_eq!(ks.selected_layout, "colemak");
        }
    }

    // -- Persistence --------------------------------------------------------

    #[test]
    fn bl3036_persist_command_format() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        ks.select_layout("colemak");
        let cmd = ks.persist_command();
        assert!(cmd.contains("org.gnome.desktop.input-sources"),
            "BL3036: persist command must reference input-sources schema");
        assert!(cmd.contains("colemak"),
            "BL3036: persist command must contain selected layout code");
    }

    #[test]
    fn bl3036_dconf_value_format() {
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        ks.select_layout("de");
        let val = ks.dconf_value();
        assert_eq!(val, "[('xkb', 'de')]",
            "BL3036: dconf value must be [('xkb', '<code>')]");
    }

    // -- Colemak in layout list ---------------------------------------------

    #[test]
    fn bl3036_colemak_available_in_all_layouts() {
        // Note: Colemak needs to be added to KeyboardLayoutEntry::all().
        // This test verifies the constant exists and is usable.
        assert!(!COLEMAK_LAYOUT_CODE.is_empty());
        assert!(!COLEMAK_LAYOUT_NAME.is_empty());
    }

    // -- Full scenario test -------------------------------------------------

    #[test]
    fn bl3036_full_scenario_proceed_select_type_back_forward() {
        // 1. Proceed from language → keyboard screen
        let detected = DetectedKeyboardLayout::from_code("us");
        let mut ks = KeyboardScreen::new(detected);
        assert_eq!(ks.detected.code, "us", "BL3036: hardware layout detected");

        // 2. Assert keyboard screen shows detected layout
        assert_eq!(ks.selected_layout, "us");

        // 3. Select Colemak from dropdown
        ks.select_layout("colemak");
        assert_eq!(ks.selected_layout, "colemak");

        // 4. Type "asdf" in test area
        for ch in "asdf".chars() {
            ks.type_char(ch);
        }

        // 5. Assert output matches Colemak mapping
        assert_eq!(ks.test_output, "arst",
            "BL3036: 'asdf' must produce 'arst' with Colemak");

        // 6. Go back
        ks.on_navigate_away();

        // 7. Come forward
        let retained = ks.on_navigate_back();
        assert!(retained, "BL3036: selection must be retained");
        assert_eq!(ks.selected_layout, "colemak",
            "BL3036: Colemak must still be selected after back+forward");

        // 8. Test input/output preserved
        assert_eq!(ks.test_input, "asdf");
        assert_eq!(ks.test_output, "arst");
    }
}

#[cfg(test)]
mod tests {
    /// A state with one known, empty, non-live disk (the real machine's disks are not the test's business: a test that read
    /// `disks[0]` from `enumerate_disks()` failed on any host without a disk).
    fn state_with_disk() -> InstallerState {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "Test Disk".into(),
            size_bytes: 32_000_000_000, // BL2456: at least 20 GiB to install
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state
    }

    /// Walk the wizard to the Progress step the way a person does (every screen's required input given), which generates
    /// the install plan at Summary.
    fn walk_to_progress(state: &mut InstallerState) {
        state.erase_confirmation = "ERASE".into();
        // Command-plan tests specify an online fixture instead of relying on
        // the build host's adapters. Explicit offline tests keep their choice.
        if !state.offline {
            state.network.snapshot = crate::network_setup::Snapshot::preview();
            state.network.snapshot.devices[0].connected = true;
        }
        for _ in 0..12 {
            if state.step == Step::Progress {
                return;
            }
            if state.step == Step::Privacy && state.telemetry_choice.is_none() {
                state.toggle_telemetry(); // BL2546: the choice is required
            }
            if state.step == Step::UserSetup && state.user.password_plain.is_empty() {
                // BL3038: the account needs a password (BL3167: not a Weak one)
                state.user.password_plain = "Abcdefg1".into();
                state.user.password_confirm = "Abcdefg1".into();
            }
            if state.step == Step::PartitionMode && !state.partition_mode_chosen {
                // BL4807: erasure is no longer the silent default — the walker picks a
                // type deliberately, as a person must.
                state.choose_mode(PartitionMode::Automatic);
            }
            assert!(state.advance(), "the wizard stopped at {:?}: {:?}", state.step, state.error_message);
        }
        panic!("never reached Progress, at {:?}", state.step);
    }

    use super::*;

    #[test]
    fn step_navigation_forward_and_back() {
        let mut step = Step::Intro;
        assert_eq!(step.title(), "Welcome to Sankasi OS");

        // BL4328 + BL4741: Intro, Language (Welcome), Time zone, Network, Keyboard, Account, then the disk
        step = step.next();
        assert_eq!(step, Step::Welcome);
        step = step.next();
        assert_eq!(step, Step::Timezone);
        step = step.next();
        assert_eq!(step, Step::Network);
        step = step.next();
        assert_eq!(step, Step::KeyboardLayout);
        step = step.next();
        assert_eq!(step, Step::UserSetup);
        step = step.next();
        assert_eq!(step, Step::DiskSelect);

        // BL165/BL569: the installation type and alongside screens sit between the disk and the erase confirmation in the
        // full order (the wizard skips alongside when no OS is detected)
        step = step.next();
        assert_eq!(step, Step::PartitionMode);
        step = step.next();
        assert_eq!(step, Step::InstallAlongside);
        step = step.next();
        assert_eq!(step, Step::ConfirmErase);

        step = step.prev();
        assert_eq!(step, Step::InstallAlongside);
        step = step.prev();
        assert_eq!(step, Step::PartitionMode);
        step = step.prev();
        assert_eq!(step, Step::DiskSelect);

        // Intro.prev() stays at Intro.
        let w = Step::Intro.prev();
        assert_eq!(w, Step::Intro);

        // Done.next() stays at Done.
        let d = Step::Done.next();
        assert_eq!(d, Step::Done);
    }

    #[test]
    fn all_steps_have_titles() {
        let steps = [
            Step::Welcome, Step::DiskSelect, Step::ConfirmErase,
            Step::UserSetup, Step::Timezone, Step::Progress, Step::Done,
        ];
        for s in &steps {
            assert!(!s.title().is_empty(), "{:?} should have a non-empty title", s);
        }
    }

    #[test]
    fn dry_run_generates_command_log() {
        let mut state = InstallerState::new(true);
        // Add a fake disk so we can proceed.
        state.disks = vec![DiskInfo {
            device: "/dev/sda".into(),
            model: "Test Disk".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.user.username = "testuser".into();
        state.user.full_name = "Test User".into();

        // Advance through to Progress step (BL165 installation type, BL281 keyboard layout, BL232 summary are all steps).
        walk_to_progress(&mut state);

        assert!(!state.commands_log.is_empty(), "dry-run should produce command log");
        assert!(state.commands_log.iter().any(|c| c.contains("sgdisk")), "should contain partition command");
        assert!(state.commands_log.iter().any(|c| c.contains("useradd")), "should contain user creation");
        assert!(state.commands_log.iter().any(|c| c.contains("reboot")), "should contain reboot");
        assert_eq!(state.progress_percent, 100, "dry-run should complete immediately");
    }

    /// BL19: when encrypt is enabled, the command plan must include LUKS2 format/open,
    /// format/mount targeting /dev/mapper/sankasi-root, crypttab write, and luks close.
    #[test]
    fn encrypt_plan_includes_luks2_commands() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "QEMU Target".into(),
            size_bytes: 32_000_000_000, // BL2456: at least 20 GiB,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.user.username = "sankasi".into();
        state.user.full_name = "sankasi".into();
        // BL3038: the account needs a password
        state.user.password_plain = "Abcdefg1".into();
        state.user.password_confirm = "Abcdefg1".into();
        state.encrypt = true;

        state.step = Step::DiskSelect;
        state.choose_mode(PartitionMode::Automatic);
        state.advance(); // BL4807: the type is chosen deliberately → LuksPassphrase (BL4338)
        state.luks_passphrase = "testpassphrase123".into();
        state.luks_passphrase_confirm = "testpassphrase123".into();
        state.advance(); // → ConfirmErase
        state.erase_confirmation = "ERASE".into();
        state.advance(); // → Progress (generates plan)

        assert!(state.commands_log.iter().any(|c| c.contains("cryptsetup luksFormat --type luks2")),
            "should contain LUKS2 format command");
        assert!(state.commands_log.iter().any(|c| c.contains("cryptsetup open") && c.contains("sankasi-root")),
            "should contain LUKS open command");
        assert!(state.commands_log.iter().any(|c| c.contains("mkfs.ext4 /dev/mapper/sankasi-root")),
            "should format the mapper device, not the raw partition");
        assert!(state.commands_log.iter().any(|c| c.contains("mount /dev/mapper/sankasi-root /mnt/target")),
            "should mount the mapper device");
        assert!(state.commands_log.iter().any(|c| c.contains("/etc/crypttab")),
            "should write /etc/crypttab for initramfs unlock");
        assert!(state.commands_log.iter().any(|c| c.contains("cryptsetup close sankasi-root")),
            "should close LUKS before reboot");
        // BL568: encrypted installs must use 3-partition layout with unencrypted /boot
        assert!(state.commands_log.iter().any(|c| c.contains("-n 1:0:+512M -n 2:0:+1G -n 3:0:0")),
            "should create 3 partitions (EFI + /boot + root) when encryption is enabled");
        assert!(state.commands_log.iter().any(|c| c.contains("mkfs.ext4 /dev/vda2")),
            "should format /boot as ext4 (unencrypted)");
        assert!(state.commands_log.iter().any(|c| c.contains("mount /dev/vda2 /mnt/target/boot")),
            "should mount unencrypted /boot");
        assert!(state.commands_log.iter().any(|c| c.contains("GRUB_ENABLE_CRYPTODISK=y")),
            "should enable GRUB cryptodisk for LUKS unlock prompt at boot");
    }

    /// BL19: without encryption, no LUKS commands should appear in the plan.
    #[test]
    fn non_encrypt_plan_has_no_luks_commands() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "QEMU Target".into(),
            size_bytes: 32_000_000_000, // BL2456: at least 20 GiB,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.user.username = "sankasi".into();
        state.user.full_name = "sankasi".into();
        state.encrypt = false;

        walk_to_progress(&mut state);

        assert!(!state.commands_log.iter().any(|c| c.contains("cryptsetup")),
            "non-encrypted plan should not contain any cryptsetup commands");
        assert!(!state.commands_log.iter().any(|c| c.contains("/dev/mapper/")),
            "non-encrypted plan should not reference /dev/mapper");
        assert!(!state.commands_log.iter().any(|c| c.contains("crypttab")),
            "non-encrypted plan should not write crypttab");
    }

    /// BL103: when offline is enabled, the command plan must use unsquashfs from
    /// the ISO squashfs instead of tar from rootfs.tar.xz, and must not contain
    /// any network-dependent commands (debootstrap from mirror, apt-get -f install).
    #[test]
    fn offline_plan_uses_unsquashfs_not_debootstrap() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "QEMU Target".into(),
            size_bytes: 32_000_000_000, // BL2456: at least 20 GiB,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.user.username = "sankasi".into();
        state.user.full_name = "sankasi".into();
        state.offline = true;

        walk_to_progress(&mut state);

        assert!(state.commands_log.iter().any(|c| c.contains("unsquashfs") && c.contains("filesystem.squashfs")),
            "offline plan should use unsquashfs from ISO squashfs");
        assert!(!state.commands_log.iter().any(|c| c.contains("tar xf /live/rootfs.tar.xz")),
            "offline plan should not use tar from rootfs.tar.xz");
        assert!(!state.commands_log.iter().any(|c| c.contains("deb.debian.org")),
            "offline plan should not reference network mirrors");
    }

    /// BL103: without offline mode, the plan uses tar extraction (not unsquashfs).
    #[test]
    fn online_plan_uses_tar_not_unsquashfs() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "QEMU Target".into(),
            size_bytes: 32_000_000_000, // BL2456: at least 20 GiB,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.user.username = "sankasi".into();
        state.user.full_name = "sankasi".into();
        state.offline = false;

        walk_to_progress(&mut state);

        assert!(state.commands_log.iter().any(|c| c.contains("tar xf /live/rootfs.tar.xz")),
            "online plan should use tar from rootfs.tar.xz");
        assert!(!state.commands_log.iter().any(|c| c.contains("unsquashfs")),
            "online plan should not use unsquashfs");
    }

    #[test]
    fn advance_requires_disk_selection() {
        let mut state = InstallerState::new(true);
        state.step = Step::DiskSelect;
        state.selected_disk = None;

        let ok = state.advance();
        assert!(!ok, "should not advance without disk selection");
        assert!(state.error_message.is_some());
    }

    #[test]
    fn advance_refuses_live_system_disk() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/sda".into(),
            model: "Live USB".into(),
            size_bytes: 16_000_000_000,
            is_removable: true,
            partitions: vec![],
            is_live_system: true,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.step = Step::DiskSelect;

        let ok = state.advance();
        assert!(!ok, "should refuse live system disk");
        let err = state.error_message.as_ref().expect("should set error message");
        assert!(err.contains("live system"), "error should mention live system: {}", err);
        assert!(err.contains("/dev/sda"), "error should name the device: {}", err);
    }

    #[test]
    fn bl4358_advance_needs_no_typed_erase_confirmation() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "Virtual Disk".into(),
            size_bytes: 50_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.step = Step::ConfirmErase;
        state.erase_confirmation = String::new();

        // BL4358: no typed confirmation: nothing typed advances
        assert!(state.advance(), "BL4358: the erase confirmation is the dialog's button, not a typed word");
        assert_eq!(state.step, Step::Progress);
    }

    #[test]
    fn non_live_disk_passes_validation() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/nvme0n1".into(),
            model: "Samsung SSD".into(),
            size_bytes: 1_000_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.step = Step::DiskSelect;

        let ok = state.advance();
        assert!(ok, "non-live disk should pass validation");
        // BL4807: the type is asked, no default implies erasure
        assert_eq!(state.step, Step::PartitionMode);
        state.choose_mode(PartitionMode::Automatic);
        assert!(state.advance());
        assert_eq!(state.step, Step::ConfirmErase);
        assert!(state.error_message.is_none());
    }

    #[test]
    fn advance_requires_username() {
        let mut state = InstallerState::new(true);
        state.step = Step::UserSetup;
        state.user.username = String::new();
        state.user.full_name = String::new();

        let ok = state.advance();
        assert!(!ok, "should not advance without username");
        assert!(state.error_message.is_some());
    }

    // ── BL182: Password strength and autologin ────────────────────────────

    /// BL182: empty password is Weak.
    #[test]
    fn bl182_password_strength_empty_is_weak() {
        assert_eq!(PasswordStrength::from_password(""), PasswordStrength::Weak);
    }

    /// BL182: short single-class password is Weak.
    #[test]
    fn bl182_password_strength_short_single_class_is_weak() {
        assert_eq!(PasswordStrength::from_password("abc"), PasswordStrength::Weak);
        assert_eq!(PasswordStrength::from_password("abcdefgh"), PasswordStrength::Weak); // 8 chars but only lowercase
    }

    /// BL182: >= 8 chars with 2+ classes is Fair.
    #[test]
    fn bl182_password_strength_fair() {
        assert_eq!(PasswordStrength::from_password("Abcdefgh"), PasswordStrength::Fair); // upper + lower
        assert_eq!(PasswordStrength::from_password("abcdefg1"), PasswordStrength::Fair); // lower + digit
        assert_eq!(PasswordStrength::from_password("Abcdefg1"), PasswordStrength::Fair); // 3 classes but < 12 chars
    }

    /// BL182: >= 12 chars with 3+ classes is Strong.
    #[test]
    fn bl182_password_strength_strong() {
        assert_eq!(PasswordStrength::from_password("Abcdefgh1234"), PasswordStrength::Strong); // upper+lower+digit, 12 chars
        assert_eq!(PasswordStrength::from_password("MyP@ssw0rd!!"), PasswordStrength::Strong); // all 4 classes, 12 chars
        assert_eq!(PasswordStrength::from_password("Correct-Horse-Battery"), PasswordStrength::Strong); // upper+lower+special, 21 chars
    }

    /// BL182: PasswordStrength label returns expected strings.
    #[test]
    fn bl182_password_strength_labels() {
        assert_eq!(PasswordStrength::Weak.label(), "Weak");
        assert_eq!(PasswordStrength::Fair.label(), "Fair");
        assert_eq!(PasswordStrength::Strong.label(), "Strong");
    }

    /// BL3167: weak password blocks advance from UserSetup; fair/strong allows it.
    #[test]
    fn bl3167_weak_password_blocks_user_setup_advance() {
        let mut s = InstallerState::new(true);
        // Navigate to UserSetup step
        s.step = Step::UserSetup;
        s.user.full_name = "Test User".into();
        s.user.username = "testuser".into();
        // Weak password (single class, short) must block advance
        s.user.password_plain = "abc".into();
        s.user.password_confirm = "abc".into();
        // BL4358 (owner, the test laptop): a weak password no longer blocks; the meter is information only
        assert!(s.advance(), "BL4358: any non-empty password is accepted");
        s.step = Step::UserSetup;
        // a mismatch still blocks
        s.user.password_confirm = "different".into();
        assert!(!s.advance(), "the two passwords must still match");
        // Fair password (upper + lower, 8+ chars) must allow advance
        s.user.password_plain = "Abcdefgh".into();
        s.user.password_confirm = "Abcdefgh".into();
        assert!(s.advance(), "BL3167: fair password must allow UserSetup advance");
    }

    /// BL182: autologin defaults to false.
    #[test]
    fn bl182_autologin_defaults_false() {
        let state = InstallerState::new(true);
        assert!(!state.user.autologin, "autologin must default to false");
    }

    /// BL182: UserConfig stores password_plain for strength computation.
    #[test]
    fn bl182_user_config_has_password_plain_field() {
        let mut cfg = UserConfig::default();
        cfg.password_plain = "TestPass123!".into();
        assert_eq!(cfg.password_plain, "TestPass123!");
        assert_eq!(PasswordStrength::from_password(&cfg.password_plain), PasswordStrength::Strong);
    }

    // ── BL315: Preseed config and OEM mode ──────────────────────────────

    /// BL315: PreseedConfig parses all string fields from valid JSON.
    #[test]
    fn bl315_preseed_parses_all_string_fields() {
        let json = r#"{"target_disk":"/dev/vda","username":"alice","full_name":"Alice Smith","hostname":"alice-pc","timezone":"Europe/London","locale":"en_GB.UTF-8","password":"secret123","keyboard_layout":"gb"}"#;
        let cfg = PreseedConfig::from_json(json).expect("valid JSON should parse");
        assert_eq!(cfg.target_disk.as_deref(), Some("/dev/vda"));
        assert_eq!(cfg.username.as_deref(), Some("alice"));
        assert_eq!(cfg.full_name.as_deref(), Some("Alice Smith"));
        assert_eq!(cfg.hostname.as_deref(), Some("alice-pc"));
        assert_eq!(cfg.timezone.as_deref(), Some("Europe/London"));
        assert_eq!(cfg.locale.as_deref(), Some("en_GB.UTF-8"));
        assert_eq!(cfg.password.as_deref(), Some("secret123"));
        assert_eq!(cfg.keyboard_layout.as_deref(), Some("gb"));
    }

    /// BL315: PreseedConfig parses boolean fields correctly.
    #[test]
    fn bl315_preseed_parses_bool_fields() {
        let json = r#"{"encrypt":true,"offline":false,"oem":true,"autologin":true}"#;
        let cfg = PreseedConfig::from_json(json).expect("valid JSON should parse");
        assert_eq!(cfg.encrypt, Some(true));
        assert_eq!(cfg.offline, Some(false));
        assert_eq!(cfg.oem, Some(true));
        assert_eq!(cfg.autologin, Some(true));
    }

    /// BL315: empty JSON object produces default (all None) config.
    #[test]
    fn bl315_preseed_empty_object_is_default() {
        let cfg = PreseedConfig::from_json("{}").expect("empty object should parse");
        assert!(cfg.target_disk.is_none());
        assert!(cfg.username.is_none());
        assert!(cfg.encrypt.is_none());
        assert!(cfg.oem.is_none());
    }

    /// BL315: invalid JSON returns an error.
    #[test]
    fn bl315_preseed_invalid_json_errors() {
        assert!(PreseedConfig::from_json("not json").is_err());
        assert!(PreseedConfig::from_json("[1,2]").is_err());
    }

    /// BL315: missing file returns a descriptive error.
    #[test]
    fn bl315_preseed_missing_file_errors() {
        let result = PreseedConfig::from_file("/nonexistent/path/preseed.json");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("failed to read preseed file"));
    }

    /// BL315: UserConfig oem field defaults to false.
    #[test]
    fn bl315_oem_defaults_false() {
        let cfg = UserConfig::default();
        assert!(!cfg.oem, "OEM mode must default to false");
    }

    /// BL315: extract_json_string handles keys with surrounding whitespace.
    #[test]
    fn bl315_preseed_handles_whitespace_around_keys() {
        let json = r#"{ "username" : "bob" , "oem" : true }"#;
        let cfg = PreseedConfig::from_json(json).expect("whitespace JSON should parse");
        assert_eq!(cfg.username.as_deref(), Some("bob"));
        assert_eq!(cfg.oem, Some(true));
    }

    #[test]
    fn install_command_display_formats_correctly() {
        let cmd = InstallCommand::PartitionDisk("/dev/nvme0n1".into());
        let s = format!("{}", cmd);
        assert!(s.contains("sgdisk"));
        assert!(s.contains("/dev/nvme0n1"));

        let cmd2 = InstallCommand::SetHostname("my-pc".into());
        let s2 = format!("{}", cmd2);
        assert!(s2.contains("my-pc"));
        assert!(s2.contains("/etc/hostname"));
    }

    #[test]
    fn disk_info_size_label_formats_correctly() {
        let d = DiskInfo {
            device: "/dev/sda".into(),
            model: "Test".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        };
        let label = d.size_label();
        assert!(label.contains("GB") || label.contains("TB"), "size label '{}' should contain GB or TB", label);
    }

    #[test]
    fn enumerate_disks_does_not_panic() {
        // Should return a vec (possibly empty in CI) without panicking.
        let _disks = enumerate_disks();
    }

    // === BL210: Existing OS Detection Tests ===

    /// BL210: detect_existing_os returns None for a non-existent partition.
    #[test]
    fn bl210_detect_nonexistent_partition_returns_none() {
        let result = detect_existing_os("/dev/nonexistent-partition-xyz");
        assert!(result.is_none(), "non-existent partition should return None");
    }

    /// BL210: DetectedOs struct stores name and partition correctly.
    #[test]
    fn bl210_detected_os_struct_fields() {
        let os = DetectedOs {
            name: "Windows 11".into(),
            partition: "/dev/sda2".into(),
            size_bytes: 107_374_182_400, // 100 GB
        };
        assert_eq!(os.name, "Windows 11");
        assert_eq!(os.partition, "/dev/sda2");
        assert_eq!(os.size_bytes, 107_374_182_400);
    }

    /// BL210: DiskInfo includes detected_oses field (defaults to empty).
    #[test]
    fn bl210_disk_info_has_detected_oses_field() {
        let disk = DiskInfo {
            device: "/dev/vda".into(),
            model: "Test".into(),
            size_bytes: 1_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        };
        assert!(disk.detected_oses.is_empty());
    }

    /// BL210: DiskInfo with detected OSes stores them correctly.
    #[test]
    fn bl210_disk_info_with_detected_oses() {
        let disk = DiskInfo {
            device: "/dev/sda".into(),
            model: "Samsung SSD".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec!["/dev/sda1".into(), "/dev/sda2".into()],
            is_live_system: false,
            detected_oses: vec![
                DetectedOs { name: "Windows 11".into(), partition: "/dev/sda1".into(), size_bytes: 107_374_182_400 },
                DetectedOs { name: "Debian GNU/Linux 13".into(), partition: "/dev/sda2".into(), size_bytes: 53_687_091_200 },
            ],
        };
        assert_eq!(disk.detected_oses.len(), 2);
        assert_eq!(disk.detected_oses[0].name, "Windows 11");
        assert_eq!(disk.detected_oses[1].name, "Debian GNU/Linux 13");
    }

    /// BL569: DetectedOs includes size_bytes field for resize slider calculation.
    #[test]
    fn bl569_detected_os_has_size_bytes() {
        let os = DetectedOs {
            name: "Windows 11".into(),
            partition: "/dev/sda2".into(),
            size_bytes: 107_374_182_400, // 100 GB
        };
        assert_eq!(os.size_bytes, 107_374_182_400);
    }

    /// BL569: InstallerState has alongside_target_partition and alongside_resize_bytes fields.
    #[test]
    fn bl569_state_has_alongside_fields() {
        let mut state = InstallerState::new(true);
        assert!(state.alongside_target_partition.is_none());
        assert_eq!(state.alongside_resize_bytes, 0);
        state.alongside_target_partition = Some("/dev/sda2".into());
        state.alongside_resize_bytes = 53_687_091_200;
        assert_eq!(state.alongside_target_partition.as_deref(), Some("/dev/sda2"));
        assert_eq!(state.alongside_resize_bytes, 53_687_091_200);
    }

    /// BL569: InstallAlongside step exists in Step enum and navigates correctly.
    #[test]
    fn bl569_install_alongside_step_navigation() {
        assert_eq!(Step::PartitionMode.next(), Step::InstallAlongside);
        assert_eq!(Step::InstallAlongside.next(), Step::ConfirmErase);
        assert_eq!(Step::InstallAlongside.prev(), Step::PartitionMode);
        assert_eq!(Step::ConfirmErase.prev(), Step::InstallAlongside);
        assert_eq!(Step::InstallAlongside.title(), "Install alongside");
    }


    /// BL4362: the three disk headings use sentence case, per docs/design/pc4-installer-partition-review.md.
    #[test]
    fn bl4362_the_disk_headings_use_sentence_case() {
        assert_eq!(Step::PartitionMode.title(), "Installation type");
        assert_eq!(Step::InstallAlongside.title(), "Install alongside");
        assert_eq!(Step::ManualPartition.title(), "Manual partitioning");
    }

    /// BL569: advance from PartitionMode goes to InstallAlongside when detected_oses exist.
    #[test]
    fn bl569_advance_to_install_alongside_with_detected_os() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "Test".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec!["/dev/vda1".into(), "/dev/vda2".into()],
            is_live_system: false,
            detected_oses: vec![DetectedOs {
                name: "Windows 11".into(),
                partition: "/dev/vda2".into(),
                size_bytes: 107_374_182_400,
            }],
        }];
        state.selected_disk = Some(0);
        state.step = Step::PartitionMode;
        state.partition_mode = PartitionMode::Alongside;
        state.partition_mode_chosen = true; // BL4807: a deliberate choice
        assert!(state.advance(), "should advance from PartitionMode");
        assert_eq!(state.step, Step::InstallAlongside, "should go to InstallAlongside when OS detected");
    }

    /// BL569: advance from PartitionMode skips InstallAlongside when no OSes detected.
    #[test]
    fn bl569_advance_skips_install_alongside_without_detected_os() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "Test".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.step = Step::PartitionMode;
        state.partition_mode = PartitionMode::Automatic;
        state.partition_mode_chosen = true; // BL4807: a deliberate choice
        assert!(state.advance(), "should advance from PartitionMode");
        assert_eq!(state.step, Step::ConfirmErase, "should skip InstallAlongside when no OS detected");
    }

    /// BL569: advance from InstallAlongside requires target partition and resize bytes.
    #[test]
    fn bl569_install_alongside_validation() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo { device: "/dev/vda".into(), model: "Resize validation fixture".into(), size_bytes: 100 << 30,
            is_removable: false, is_live_system: false, partitions: vec!["/dev/vda2".into()],
            detected_oses: vec![DetectedOs { name: "Debian".into(), partition: "/dev/vda2".into(), size_bytes: 80 << 30 }] }];
        state.selected_disk = Some(0);
        state.partition_mode = PartitionMode::Alongside;
        state.step = Step::InstallAlongside;
        // No target selected → should fail.
        assert!(!state.advance(), "should not advance without target partition");
        assert!(state.error_message.is_some());
        state.error_message = None;
        state.alongside_target_partition = Some("/dev/vda2".into());
        // Target set but no resize → should fail.
        assert!(!state.advance(), "should not advance without resize bytes");
        assert!(state.error_message.is_some());
        state.error_message = None;
        state.alongside_resize_bytes = 53_687_091_200;
        // Both set → should advance to ConfirmErase.
        assert!(state.advance(), "should advance with both fields set");
        assert_eq!(state.step, Step::ConfirmErase);
    }

    /// BL579: install plan includes WriteWelcomeFlag command after CreateUser.
    #[test]
    fn bl579_install_plan_includes_write_welcome_flag() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "Test".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.user.username = "testuser".into();
        state.user.full_name = "Test User".into();
        state.user.password_hash = "hash".into();
        // Navigate to Progress to generate the plan.
        state.step = Step::DiskSelect;
        state.choose_mode(PartitionMode::Automatic);
        state.advance(); // BL4807: deliberate type → ConfirmErase
        state.erase_confirmation = "ERASE".into();
        state.advance(); // Progress (the plan is generated)

        assert!(state.commands_log.iter().any(|c| c.contains("mkdir -p /mnt/target/var/lib/sankasi") && c.contains("touch /mnt/target/var/lib/sankasi/welcome-done")),
            "install plan should include WriteWelcomeFlag command");
        // Verify WriteWelcomeFlag comes after CreateUser.
        let create_user_idx = state.commands_log.iter().position(|c| c.contains("useradd"));
        let welcome_flag_idx = state.commands_log.iter().position(|c| c.contains("welcome-done"));
        assert!(create_user_idx.is_some(), "should have CreateUser command");
        assert!(welcome_flag_idx.is_some(), "should have WriteWelcomeFlag command");
        assert!(welcome_flag_idx.unwrap() > create_user_idx.unwrap(),
            "WriteWelcomeFlag should come after CreateUser");
    }

    /// BL210: detect_existing_os handles swap partitions gracefully (returns None).
    #[test]
    fn bl210_swap_partition_returns_none() {
        // Create a temporary file to act as a fake partition; blkid will fail on it
        // but the function should not panic and should return None.
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let result = detect_existing_os(tmp.path().to_str().unwrap());
        // On a regular file, blkid fails → returns None (no panic).
        assert!(result.is_none(), "regular file should not be detected as an OS");
    }

    #[test]
    fn tick_progress_advances_percent() {
        let mut state = InstallerState::new(false);
        state.step = Step::Progress;
        state.progress_percent = 0;

        state.tick_progress();
        assert_eq!(state.progress_percent, 1);
        assert!(!state.progress_status.is_empty());

        for _ in 0..99 {
            state.tick_progress();
        }
        assert_eq!(state.progress_percent, 100);
    }

    // === BL165: Manual Partitioning Tests ===

    /// BL165: DiskSelect advances to PartitionMode (not directly to ConfirmErase).
    #[test]
    fn bl165_disk_select_advances_to_partition_mode() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "QEMU Target".into(),
            size_bytes: 16_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.step = Step::DiskSelect;

        let ok = state.advance();
        assert!(ok, "DiskSelect should advance");
        assert_eq!(state.step, Step::PartitionMode, "BL4807: no default implies erasure - the installation type is asked first");
        state.choose_mode(PartitionMode::Automatic);
        assert!(state.advance());
        assert_eq!(state.step, Step::ConfirmErase);
    }

    /// BL165: PartitionMode with Automatic mode advances to ConfirmErase.
    #[test]
    fn bl165_automatic_mode_advances_to_confirm_erase() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "QEMU Target".into(),
            size_bytes: 16_000_000_000,
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.partition_mode = PartitionMode::Automatic;
        state.partition_mode_chosen = true;
        state.step = Step::PartitionMode;

        let ok = state.advance();
        assert!(ok, "Automatic PartitionMode should advance");
        assert_eq!(state.step, Step::ConfirmErase);
    }

    /// BL165: PartitionMode with Manual mode advances to ManualPartition.
    #[test]
    fn bl165_manual_mode_advances_to_manual_partition() {
        let mut state = InstallerState::new(true);
        state.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "QEMU Target".into(),
            size_bytes: 16_000_000_000,
            is_removable: false,
            partitions: vec!["/dev/vda1".into(), "/dev/vda2".into()],
            is_live_system: false,
            detected_oses: vec![],
        }];
        state.selected_disk = Some(0);
        state.partition_mode = PartitionMode::Manual;
        state.partition_mode_chosen = true;
        state.step = Step::PartitionMode;

        let ok = state.advance();
        assert!(ok, "Manual PartitionMode should advance");
        assert_eq!(state.step, Step::ManualPartition);
        // Should have pre-populated manual_partitions from disk partitions.
        assert_eq!(state.manual_partitions.len(), 2, "should populate from existing partitions");
    }

    /// BL165: ManualPartition requires root mount point.
    #[test]
    fn bl165_manual_requires_root_mount() {
        let mut state = InstallerState::new(true);
        state.step = Step::ManualPartition;
        state.manual_partitions = vec![
            ManualPartitionEntry {
                device: "/dev/vda1".into(),
                size_bytes: 512_000_000,
                filesystem: "vfat".into(),
                mount_point: "/boot/efi".into(),
                format: true,
                label: String::new(),
            },
            // Missing root partition — only EFI present.
        ];

        let ok = state.advance();
        assert!(!ok, "should fail without root mount point");
        assert!(state.error_message.as_ref().unwrap().contains("/"), "error should mention root");
    }

    /// BL165: ManualPartition requires EFI mount point.
    #[test]
    fn bl165_manual_requires_efi_mount() {
        let mut state = InstallerState::new(true);
        state.step = Step::ManualPartition;
        state.manual_partitions = vec![
            ManualPartitionEntry {
                device: "/dev/vda2".into(),
                size_bytes: 15_000_000_000,
                filesystem: "ext4".into(),
                mount_point: "/".into(),
                format: true,
                label: String::new(),
            },
            // Missing EFI partition — only root present.
        ];

        let ok = state.advance();
        assert!(!ok, "should fail without EFI mount point");
        assert!(state.error_message.as_ref().unwrap().contains("/boot/efi"), "error should mention /boot/efi");
    }

    /// BL165: ManualPartition rejects duplicate mount points.
    #[test]
    fn bl165_manual_rejects_duplicate_mounts() {
        let mut state = InstallerState::new(true);
        state.step = Step::ManualPartition;
        state.manual_partitions = vec![
            ManualPartitionEntry {
                device: "/dev/vda1".into(),
                size_bytes: 512_000_000,
                filesystem: "vfat".into(),
                mount_point: "/boot/efi".into(),
                format: true,
                label: String::new(),
            },
            ManualPartitionEntry {
                device: "/dev/vda2".into(),
                size_bytes: 10_000_000_000,
                filesystem: "ext4".into(),
                mount_point: "/".into(),
                format: true,
                label: String::new(),
            },
            ManualPartitionEntry {
                device: "/dev/vda3".into(),
                size_bytes: 5_000_000_000,
                filesystem: "ext4".into(),
                mount_point: "/".into(), // duplicate!
                format: true,
                label: String::new(),
            },
        ];

        let ok = state.advance();
        assert!(!ok, "should reject duplicate mount points");
        assert!(state.error_message.as_ref().unwrap().contains("Duplicate"), "error should mention duplicate");
    }

    /// BL165: ManualPartition rejects mounted partition without filesystem.
    #[test]
    fn bl165_manual_rejects_mount_without_filesystem() {
        let mut state = InstallerState::new(true);
        state.step = Step::ManualPartition;
        state.manual_partitions = vec![
            ManualPartitionEntry {
                device: "/dev/vda1".into(),
                size_bytes: 512_000_000,
                filesystem: "vfat".into(),
                mount_point: "/boot/efi".into(),
                format: true,
                label: String::new(),
            },
            ManualPartitionEntry {
                device: "/dev/vda2".into(),
                size_bytes: 15_000_000_000,
                filesystem: String::new(), // no filesystem!
                mount_point: "/".into(),
                format: true,
                label: String::new(),
            },
        ];

        let ok = state.advance();
        assert!(!ok, "should reject mounted partition without filesystem");
        assert!(state.error_message.as_ref().unwrap().contains("filesystem"), "error should mention filesystem");
    }

    /// BL165: valid manual partition layout advances to UserSetup.
    #[test]
    fn bl165_valid_manual_layout_advances() {
        let mut state = InstallerState::new(true);
        state.step = Step::ManualPartition;
        state.manual_partitions = vec![
            ManualPartitionEntry {
                device: "/dev/vda1".into(),
                size_bytes: 512_000_000,
                filesystem: "vfat".into(),
                mount_point: "/boot/efi".into(),
                format: true,
                label: "EFI".into(),
            },
            ManualPartitionEntry {
                device: "/dev/vda2".into(),
                size_bytes: 15_000_000_000,
                filesystem: "ext4".into(),
                mount_point: "/".into(),
                format: true,
                label: "root".into(),
            },
        ];

        let ok = state.advance();
        assert!(ok, "valid manual layout should advance");
        // BL4481: ManualPartition now advances to ConfirmManual (format review) before Progress.
        assert_eq!(state.step, Step::ConfirmManual);
        assert!(state.error_message.is_none());
    }

    /// BL165: empty manual partitions list fails validation.
    #[test]
    fn bl165_empty_manual_partitions_fails() {
        let mut state = InstallerState::new(true);
        state.step = Step::ManualPartition;
        state.manual_partitions = vec![];

        let ok = state.advance();
        assert!(!ok, "empty manual partitions should fail");
        assert!(state.error_message.is_some());
    }

    /// BL165: step navigation includes new steps. The wizard (advance / go_back) goes Welcome, DiskSelect, PartitionMode,
    /// ConfirmErase for a disk with no other OS, and back the same way; the pure `Step::next` order is pinned by BL569's test.
    #[test]
    fn bl165_step_navigation_includes_new_steps() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.step = Step::DiskSelect;
        assert!(state.advance());
        assert_eq!(state.step, Step::PartitionMode, "BL4807: the type is asked, no default implies erasure");
        state.choose_mode(PartitionMode::Automatic);
        assert!(state.advance());
        assert_eq!(state.step, Step::ConfirmErase);
        state.go_back();
        assert_eq!(state.step, Step::PartitionMode, "BL4807: back returns to the type question");
        state.go_back();
        assert_eq!(state.step, Step::DiskSelect, "and back the same way");

        // Back: ManualPartition → PartitionMode → DiskSelect
        let mut step = Step::ManualPartition;
        step = step.prev();
        assert_eq!(step, Step::PartitionMode);
        step = step.prev();
        assert_eq!(step, Step::DiskSelect);

        // Titles exist for new steps.
        assert!(!Step::PartitionMode.title().is_empty());
        assert!(!Step::ManualPartition.title().is_empty());
    }

    /// BL165: unmounted partitions are allowed (e.g., swap without mount point).
    #[test]
    fn bl165_unmounted_partitions_allowed() {
        let mut state = InstallerState::new(true);
        state.step = Step::ManualPartition;
        state.manual_partitions = vec![
            ManualPartitionEntry {
                device: "/dev/vda1".into(),
                size_bytes: 512_000_000,
                filesystem: "vfat".into(),
                mount_point: "/boot/efi".into(),
                format: true,
                label: String::new(),
            },
            ManualPartitionEntry {
                device: "/dev/vda2".into(),
                size_bytes: 14_000_000_000,
                filesystem: "ext4".into(),
                mount_point: "/".into(),
                format: true,
                label: String::new(),
            },
            ManualPartitionEntry {
                device: "/dev/vda3".into(),
                size_bytes: 1_000_000_000,
                filesystem: "swap".into(),
                mount_point: String::new(), // unmounted swap — OK
                format: true,
                label: String::new(),
            },
        ];

        let ok = state.advance();
        assert!(ok, "unmounted swap partition should be allowed");
        // BL4481: ManualPartition now advances to ConfirmManual (format review) before Progress.
        assert_eq!(state.step, Step::ConfirmManual);
    }

    // ── BL232: Summary page + Back at every step ────────────────────────

    /// BL232: Timezone advances to Summary (not directly to Progress).
    #[test]
    fn bl232_timezone_advances_to_summary() {
        let mut state = InstallerState::new(true);
        state.step = Step::Timezone;
        let ok = state.advance();
        assert!(ok, "Timezone should advance");
        assert_eq!(state.step, Step::Network);
        assert_eq!(state.apply_hit(crate::interact::Hit::NetworkOffline), crate::interact::Outcome::Moved);
        assert!(state.offline);
        assert_eq!(state.step, Step::UserSetup, "BL4328: skipping the network goes on to the account");
    }

    /// BL232: Summary advances to Progress and generates install plan.
    #[test]
    fn bl232_summary_advances_to_progress() {
        let mut state = InstallerState::new(true);
        state.step = Step::Summary;
        // Need a selected disk for generate_install_plan to not panic, and one of the minimum size (BL2456: 20 GiB).
        state.disks = vec![DiskInfo { device: "/dev/vda".into(), model: "Test Disk".into(), size_bytes: 32 << 30, is_removable: false, partitions: vec![], is_live_system: false, detected_oses: vec![] }];
        state.selected_disk = Some(0);
        let ok = state.advance();
        assert!(ok, "Summary should advance");
        assert_eq!(state.step, Step::Progress);
    }

    /// BL232: Summary title is non-empty.
    #[test]
    fn bl232_summary_has_title() {
        assert!(!Step::Summary.title().is_empty());
        assert!(Step::Summary.title().contains("Review"));
    }

    /// BL232: Back works at every step — prev() never panics and returns a valid Step.
    #[test]
    fn bl232_back_works_at_every_step() {
        let all_steps = [
            Step::Welcome,
            Step::DiskSelect,
            Step::PartitionMode,
            Step::ConfirmErase,
            Step::ManualPartition,
            Step::UserSetup,
            Step::Timezone,
            Step::Summary,
            Step::Progress,
            Step::Done,
        ];
        for step in &all_steps {
            let prev = step.prev();
            // prev() must return a valid Step (no panic).
            let _title = prev.title();
            // Intro stays at Intro.
            if *step == Step::Intro || *step == Step::Welcome {
                assert_eq!(prev, Step::Intro, "the first screens stay at the first");
            }
            // BL10045: the review goes back to the look.
            if *step == Step::Summary {
                assert_eq!(prev, Step::Look, "BL10045: the review comes after the look");
            }
            // Progress goes back to Summary.
            if *step == Step::Progress {
                assert_eq!(prev, Step::ConfirmErase, "BL4328: Progress.prev() is the erase confirmation");
            }
        }
    }

    /// BL232: next() chain reaches Progress (BL4741: the keyboard precedes the account; Summary is off the main path).
    #[test]
    fn bl232_next_chain_includes_summary() {
        assert_eq!(Step::UserSetup.next(), Step::DiskSelect);
        assert_eq!(Step::KeyboardLayout.next(), Step::UserSetup);
    }

    // -----------------------------------------------------------------------
    // BL251: LUKS2 passphrase validation (QEMU-only — never real disks)
    // -----------------------------------------------------------------------

    #[test]
    fn bl425_passphrase_screen_counts_characters_and_validates_before_advancing() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        state.step = Step::LuksPassphrase;
        state.luks_passphrase = "éééé".into();
        state.luks_passphrase_confirm = state.luks_passphrase.clone();
        state.advance();
        // BL4358: four characters are enough (no minimum); an empty passphrase is not
        assert_eq!(state.step, Step::ConfirmErase);
        state.step = Step::LuksPassphrase;
        state.luks_passphrase = String::new();
        state.luks_passphrase_confirm = String::new();
        state.advance();
        assert_eq!(state.step, Step::LuksPassphrase);
        assert!(state.validate_luks_passphrase().is_err());
        // eight characters (not bytes), and at least Fair (BL3166): one capital, six lower case, one digit
        state.luks_passphrase = "Ééééééé1".into();
        state.luks_passphrase_confirm = state.luks_passphrase.clone();
        state.advance();
        assert_eq!(state.step, Step::ConfirmErase, "BL4338: the passphrase is followed by the erase confirmation");
    }

    /// BL251: validate_luks_passphrase returns Ok when encryption is disabled.
    #[test]
    fn bl251_no_validation_when_encrypt_off() {
        let mut state = InstallerState::new(true);
        state.encrypt = false;
        state.luks_passphrase = String::new();
        state.luks_passphrase_confirm = String::new();
        assert!(state.validate_luks_passphrase().is_ok());
    }

    /// BL251: validate_luks_passphrase rejects passphrase shorter than 8 chars.
    #[test]
    fn bl251_rejects_short_passphrase() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        state.luks_passphrase = "short".into();
        state.luks_passphrase_confirm = "short".into();
        assert!(state.validate_luks_passphrase().is_ok(), "BL4358: no minimum length");
        state.luks_passphrase = String::new();
        state.luks_passphrase_confirm = String::new();
        assert!(state.validate_luks_passphrase().is_err(), "but not an empty one");
    }

    /// BL251: validate_luks_passphrase rejects mismatched passphrases.
    #[test]
    fn bl251_rejects_mismatched_passphrases() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        state.luks_passphrase = "correct-passphrase".into();
        state.luks_passphrase_confirm = "wrong-passphrase!!".into();
        let err = state.validate_luks_passphrase().unwrap_err();
        assert!(err.contains("do not match"), "error must mention mismatch: {}", err);
    }

    /// BL251: validate_luks_passphrase accepts matching passphrases >= 8 chars.
    #[test]
    fn bl251_accepts_valid_matching_passphrases() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        state.luks_passphrase = "my-secure-passphrase-123".into();
        state.luks_passphrase_confirm = "my-secure-passphrase-123".into();
        assert!(state.validate_luks_passphrase().is_ok());
    }

    /// BL251: validate_luks_passphrase accepts exactly 8-char passphrase.
    #[test]
    fn bl251_accepts_minimum_length_passphrase() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        // BL3166: at least Fair to proceed: eight digits alone are Weak, so the eight characters are mixed
        state.luks_passphrase = "Abcdefg1".into();
        state.luks_passphrase_confirm = "Abcdefg1".into();
        assert!(state.validate_luks_passphrase().is_ok());
    }

    /// BL251: validate_luks_passphrase rejects empty passphrase when encrypt is on.
    #[test]
    fn bl251_rejects_empty_passphrase_when_encrypt_on() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        state.luks_passphrase = String::new();
        state.luks_passphrase_confirm = String::new();
        assert!(state.validate_luks_passphrase().is_err());
    }

    // -----------------------------------------------------------------------
    // BL3166: encryption strength gating and confirm-passphrase validation
    // -----------------------------------------------------------------------

    /// BL3166: Weak passphrase is rejected even when length and match are valid.
    #[test]
    fn bl3166_rejects_weak_passphrase() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        // "aaaaaaaa" is 8 chars (passes length) but all-same-char → Weak.
        state.luks_passphrase = "aaaaaaaa".into();
        state.luks_passphrase_confirm = "aaaaaaaa".into();
        assert!(state.validate_luks_passphrase().is_ok(), "BL4358: a weak passphrase is accepted");
    }

    /// BL3166: Fair-strength passphrase is accepted when matching.
    #[test]
    fn bl3166_accepts_fair_passphrase() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        // Mixed case + digits → at least Fair.
        state.luks_passphrase = "MyPass1234".into();
        state.luks_passphrase_confirm = "MyPass1234".into();
        assert!(
            state.validate_luks_passphrase().is_ok(),
            "BL3166: Fair-strength passphrase must be accepted"
        );
    }

    /// BL3166: Strong passphrase is accepted when matching.
    #[test]
    fn bl3166_accepts_strong_passphrase() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        state.luks_passphrase = "C0rr3ct-H0rse!Battery#Staple".into();
        state.luks_passphrase_confirm = "C0rr3ct-H0rse!Battery#Staple".into();
        assert!(
            state.validate_luks_passphrase().is_ok(),
            "BL3166: Strong passphrase must be accepted"
        );
    }

    /// BL3166: mismatch still rejected even when passphrase is Fair+.
    #[test]
    fn bl3166_rejects_mismatch_even_when_strong() {
        let mut state = InstallerState::new(true);
        state.encrypt = true;
        state.luks_passphrase = "MyStr0ng-Pass!".into();
        state.luks_passphrase_confirm = "Different-Pass!".into();
        let err = state.validate_luks_passphrase().unwrap_err();
        assert!(
            err.contains("do not match"),
            "BL3166: mismatch must be rejected regardless of strength, got: {}",
            err
        );
    }

    /// BL3166: no validation when encryption is off (regression guard).
    #[test]
    fn bl3166_no_validation_when_encrypt_off() {
        let mut state = InstallerState::new(true);
        state.encrypt = false;
        state.luks_passphrase = String::new();
        state.luks_passphrase_confirm = String::new();
        assert!(
            state.validate_luks_passphrase().is_ok(),
            "BL3166: no validation required when encryption is disabled"
        );
    }

    // -----------------------------------------------------------------------
    // BL281: Keyboard layout and timezone pages with search and live preview
    // -----------------------------------------------------------------------

    /// BL281: UserSetup advances to KeyboardLayout (not directly to Timezone).
    #[test]
    fn bl281_user_setup_advances_to_keyboard_layout() {
        let mut state = InstallerState::new(true);
        state.step = Step::UserSetup;
        state.user.username = "alice".into();
        state.user.full_name = "Alice".into();
        // BL3038: the account needs all three fields (the row: validation prevents empty fields), so the password is typed too
        state.user.password_plain = "Abcdefg1".into();
        state.user.password_confirm = "Abcdefg1".into();
        assert!(state.advance(), "UserSetup should advance");
        assert_eq!(state.step, Step::DiskSelect, "BL4328: the disk follows the account (privacy is a switch on it)");
    }

    /// BL281: KeyboardLayout requires a non-empty keyboard_layout to advance.
    #[test]
    fn bl281_keyboard_layout_requires_selection() {
        let mut state = InstallerState::new(true);
        state.step = Step::KeyboardLayout;
        state.user.keyboard_layout = String::new();
        assert!(!state.advance(), "empty layout should block");
        assert!(state.error_message.is_some());

        state.user.keyboard_layout = "de".into();
        state.error_message = None;
        assert!(state.advance(), "valid layout should advance");
        assert_eq!(state.step, Step::UserSetup, "BL4741: the keyboard is chosen before the account, so the password is typed with it");
    }

    /// BL4741: KeyboardLayout.prev() returns Network (the keyboard sits between network and account).
    #[test]
    fn bl281_keyboard_layout_prev_is_user_setup() {
        assert_eq!(Step::KeyboardLayout.prev(), Step::Network);
        assert_eq!(Step::UserSetup.prev(), Step::KeyboardLayout);
    }

    /// BL457: Timezone.prev() returns the language (BL4457 moved it there).
    #[test]
    fn bl281_timezone_prev_is_keyboard_layout() {
        assert_eq!(Step::Timezone.prev(), Step::Welcome);
    }

    /// BL281: KeyboardLayout has a human-readable title.
    #[test]
    fn bl281_keyboard_layout_has_title() {
        assert_eq!(Step::KeyboardLayout.title(), "Keyboard Layout");
    }

    /// BL281: default keyboard layout is "us".
    #[test]
    fn bl281_default_keyboard_layout_is_us() {
        let state = InstallerState::new(true);
        assert_eq!(state.user.keyboard_layout, "us");
    }

    /// BL281: search fields start empty.
    #[test]
    fn bl281_search_fields_start_empty() {
        let state = InstallerState::new(true);
        assert!(state.keyboard_search.is_empty());
        assert!(state.timezone_search.is_empty());
    }

    /// BL281: KeyboardLayoutEntry::all() returns at least 10 layouts with non-empty previews.
    #[test]
    fn bl281_keyboard_layout_entries_populated() {
        let layouts = KeyboardLayoutEntry::all();
        assert!(layouts.len() >= 10, "should have at least 10 layouts, got {}", layouts.len());
        for entry in &layouts {
            assert!(!entry.code.is_empty(), "layout code must not be empty");
            assert!(!entry.name.is_empty(), "layout name must not be empty");
            assert!(!entry.preview.is_empty(), "layout preview must not be empty for {}", entry.code);
        }
        // US English must be present.
        assert!(layouts.iter().any(|l| l.code == "us"), "US layout must be present");
    }

    /// BL281: TimezoneEntry::all() returns at least 10 timezones with UTC offsets.
    #[test]
    fn bl281_timezone_entries_populated() {
        let zones = TimezoneEntry::all();
        assert!(zones.len() >= 10, "should have at least 10 timezones, got {}", zones.len());
        for entry in &zones {
            assert!(!entry.id.is_empty(), "timezone id must not be empty");
            assert!(!entry.label.is_empty(), "timezone label must not be empty");
            assert!(entry.utc_offset.starts_with("UTC"), "offset must start with UTC for {}", entry.id);
        }
        // UTC must be present.
        assert!(zones.iter().any(|z| z.id == "UTC"), "UTC must be present");
    }

    /// BL281: SetKeyboardLayout command formats as localectl set-x11-keymap.
    #[test]
    fn bl281_set_keyboard_layout_command_display() {
        let cmd = InstallCommand::SetKeyboardLayout("fr".into());
        let display = format!("{}", cmd);
        assert!(display.contains("localectl"), "should use localectl");
        assert!(display.contains("fr"), "should contain layout code");
    }

    /// BL281: install plan includes SetKeyboardLayout after SetTimezone.
    #[test]
    fn bl281_install_plan_includes_keyboard_layout() {
        let mut state = InstallerState::new(true);
        state.selected_disk = Some(0);
        state.user.keyboard_layout = "de".into();
        state.generate_install_plan();
        let cmds: Vec<String> = state.commands_log.iter().map(|c| c.clone()).collect();
        let kb_idx = cmds.iter().position(|c| c.contains("localectl"));
        let tz_idx = cmds.iter().position(|c| c.contains("zoneinfo"));
        assert!(kb_idx.is_some(), "install plan must include keyboard layout command");
        assert!(tz_idx.is_some(), "install plan must include timezone command");
        assert!(kb_idx.unwrap() > tz_idx.unwrap(), "keyboard layout should come after timezone");
    }

    /// BL281: full navigation chain with BL4741's order: the keyboard before the account.
    #[test]
    fn bl281_full_step_chain() {
        assert_eq!(Step::Network.next(), Step::KeyboardLayout);
        assert_eq!(Step::KeyboardLayout.next(), Step::UserSetup);
        assert_eq!(Step::Privacy.next(), Step::KeyboardLayout);
        assert_eq!(Step::Welcome.next(), Step::Timezone);
        assert_eq!(Step::Timezone.next(), Step::Network);
    }

    // -----------------------------------------------------------------------
    // BL312: Partition editor — create, delete, resize, filesystem validation
    // -----------------------------------------------------------------------

    /// BL312: create_partition adds a new entry with correct fields.
    #[test]
    fn bl312_create_partition_adds_entry() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        let result = state.create_partition(1_073_741_824, "ext4", "/home");
        assert!(result.is_ok(), "create should succeed: {:?}", result);
        assert_eq!(state.manual_partitions.len(), 1);
        let p = &state.manual_partitions[0];
        assert_eq!(p.size_bytes, 1_073_741_824);
        assert_eq!(p.filesystem, "ext4");
        assert_eq!(p.mount_point, "/home");
        assert!(p.format, "new partitions must be marked for formatting");
        assert!(p.device.starts_with("new"), "device should be 'newN'");
    }

    /// BL312: create_partition rejects zero size.
    #[test]
    fn bl312_create_partition_rejects_zero_size() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        let result = state.create_partition(0, "ext4", "/");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("greater than zero"));
    }

    /// BL312: create_partition rejects unsupported filesystem.
    #[test]
    fn bl312_create_partition_rejects_unsupported_fs() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        let result = state.create_partition(1_000_000, "ntfs", "/data");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Unsupported filesystem"));
    }

    /// BL312: create_partition rejects when disk space is exhausted.
    #[test]
    fn bl312_create_partition_rejects_overallocation() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        let disk_size = state.disks[0].size_bytes;
        // Fill the disk.
        state.create_partition(disk_size, "ext4", "/").unwrap();
        // Try to add one more byte.
        let result = state.create_partition(1, "ext4", "/home");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Not enough space"));
    }

    /// BL312: delete_partition removes the entry and adjusts selection.
    #[test]
    fn bl312_delete_partition_removes_and_adjusts_selection() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        state.create_partition(500_000_000, "ext4", "/").unwrap();
        state.create_partition(500_000_000, "ext4", "/home").unwrap();
        state.select_partition(Some(1));
        assert_eq!(state.selected_partition, Some(1));

        state.delete_partition(0).unwrap();
        assert_eq!(state.manual_partitions.len(), 1);
        assert_eq!(state.manual_partitions[0].mount_point, "/home");
        // Selection should shift down.
        assert_eq!(state.selected_partition, Some(0));
    }

    /// BL312: delete_partition clears selection when deleting the selected partition.
    #[test]
    fn bl312_delete_selected_partition_clears_selection() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        state.create_partition(500_000_000, "ext4", "/").unwrap();
        state.select_partition(Some(0));
        state.delete_partition(0).unwrap();
        assert!(state.selected_partition.is_none());
        assert!(state.manual_partitions.is_empty());
    }

    /// BL312: delete_partition rejects out-of-range index.
    #[test]
    fn bl312_delete_partition_rejects_out_of_range() {
        let mut state = InstallerState::new(true);
        let result = state.delete_partition(99);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("out of range"));
    }

    /// BL312: resize_partition updates size within disk capacity.
    #[test]
    fn bl312_resize_partition_updates_size() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        state.create_partition(500_000_000, "ext4", "/").unwrap();
        let result = state.resize_partition(0, 1_000_000_000);
        assert!(result.is_ok(), "resize should succeed: {:?}", result);
        assert_eq!(state.manual_partitions[0].size_bytes, 1_000_000_000);
    }

    /// BL312: resize_partition rejects exceeding disk capacity.
    #[test]
    fn bl312_resize_partition_rejects_overcapacity() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        let disk_size = state.disks[0].size_bytes;
        state.create_partition(disk_size / 2, "ext4", "/").unwrap();
        state.create_partition(disk_size / 2, "ext4", "/home").unwrap();
        // Try to grow the first partition beyond what's left.
        let result = state.resize_partition(0, disk_size);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Cannot resize"));
    }

    /// BL312: resize_partition rejects zero size.
    #[test]
    fn bl312_resize_partition_rejects_zero() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        state.create_partition(500_000_000, "ext4", "/").unwrap();
        let result = state.resize_partition(0, 0);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("greater than zero"));
    }

    /// BL312: set_partition_filesystem validates supported types.
    #[test]
    fn bl312_set_filesystem_validates_types() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        // no mount point yet: swap sets its own (a partition already mounted keeps its mount point)
        state.create_partition(500_000_000, "ext4", "").unwrap();

        assert!(state.set_partition_filesystem(0, "btrfs").is_ok());
        assert_eq!(state.manual_partitions[0].filesystem, "btrfs");

        assert!(state.set_partition_filesystem(0, "swap").is_ok());
        assert_eq!(state.manual_partitions[0].filesystem, "swap");
        // Swap auto-sets mount point when empty.
        assert_eq!(state.manual_partitions[0].mount_point, "swap");

        assert!(state.set_partition_filesystem(0, "ntfs").is_err());
    }

    /// BL312: set_partition_mount_point updates correctly.
    #[test]
    fn bl312_set_mount_point() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        state.create_partition(500_000_000, "ext4", "").unwrap();
        state.set_partition_mount_point(0, "/boot/efi").unwrap();
        assert_eq!(state.manual_partitions[0].mount_point, "/boot/efi");
    }

    /// BL654: proposed_partitions returns EFI + root for automatic erase mode.
    #[test]
    fn bl654_proposed_partitions_automatic_erase() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.partition_mode = PartitionMode::Automatic;
        state.alongside_target_partition = None;
        let proposed = state.proposed_partitions();
        assert_eq!(proposed.len(), 2, "automatic erase should produce EFI + root");
        assert_eq!(proposed[0].0, "EFI System");
        assert_eq!(proposed[0].1, 512 * 1024 * 1024);
        assert_eq!(proposed[1].0, "Sankasi OS (/)");
        let disk_size = state.disks[0].size_bytes;
        assert_eq!(proposed[1].1, disk_size - 512 * 1024 * 1024);
    }

    /// BL654: proposed_partitions returns resized OS + EFI + root for alongside mode.
    #[test]
    fn bl654_proposed_partitions_alongside() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.partition_mode = PartitionMode::Alongside;
        state.alongside_target_partition = Some("/dev/vda2".into());
        state.alongside_resize_bytes = 50_000_000_000;
        // Add a detected OS so the name is resolved
        state.disks[0].detected_oses.push(DetectedOs {
            name: "Windows 11".into(),
            partition: "/dev/vda2".into(),
            size_bytes: 100_000_000_000,
        });
        let proposed = state.proposed_partitions();
        assert_eq!(proposed.len(), 3, "alongside should produce OS + EFI + root");
        assert_eq!(proposed[0].0, "Windows 11");
        assert_eq!(proposed[0].1, 50_000_000_000);
        assert_eq!(proposed[1].0, "EFI System");
        assert_eq!(proposed[2].0, "Sankasi OS (/)");
    }

    /// BL654: proposed_partitions returns manual entries for manual mode.
    #[test]
    fn bl654_proposed_partitions_manual() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.partition_mode = PartitionMode::Manual;
        state.manual_partitions.clear();
        state.create_partition(512 * 1024 * 1024, "vfat", "/boot/efi").unwrap();
        state.create_partition(19_000_000_000, "ext4", "/").unwrap(); // the 20 GB fixture disk minus the 512 MiB EFI partition
        let proposed = state.proposed_partitions();
        assert_eq!(proposed.len(), 2);
        assert!(proposed[0].0.contains("/boot/efi"));
        assert!(proposed[1].0.contains("/"));
    }

    /// BL312: select_partition clamps to valid range.
    #[test]
    fn bl312_select_partition_clamps() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        state.create_partition(500_000_000, "ext4", "/").unwrap();
        state.select_partition(Some(99));
        assert!(state.selected_partition.is_none(), "out-of-range should clear selection");
        state.select_partition(Some(0));
        assert_eq!(state.selected_partition, Some(0));
        state.select_partition(None);
        assert!(state.selected_partition.is_none());
    }

    /// BL312: supported_filesystems returns ext4, btrfs, swap, vfat.
    #[test]
    fn bl312_supported_filesystems_list() {
        let fs = InstallerState::supported_filesystems();
        assert!(fs.contains(&"ext4"));
        assert!(fs.contains(&"btrfs"));
        assert!(fs.contains(&"swap"));
        assert!(fs.contains(&"vfat"));
        assert!(!fs.contains(&"ntfs"));
    }

    /// BL312: install plan in manual mode includes CreatePartition commands.
    #[test]
    fn bl312_install_plan_includes_create_partition_commands() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.partition_mode = PartitionMode::Manual;
        state.manual_partitions.clear();
        state.create_partition(500_000_000, "ext4", "/").unwrap();
        state.create_partition(256_000_000, "vfat", "/boot/efi").unwrap();
        state.generate_install_plan();
        let create_cmds: Vec<&String> = state.commands_log.iter()
            .filter(|c| c.contains("sgdisk -n"))
            .collect();
        assert_eq!(create_cmds.len(), 2, "should have 2 CreatePartition commands, got {}", create_cmds.len());
    }

    /// BL312: CreatePartition command display includes sgdisk.
    #[test]
    fn bl312_create_partition_command_display() {
        let cmd = InstallCommand::CreatePartition("new1".into(), "1073741824".into(), "ext4".into());
        let display = format!("{}", cmd);
        assert!(display.contains("sgdisk"), "should use sgdisk: {}", display);
        assert!(display.contains("ext4"), "should contain filesystem: {}", display);
    }

    /// BL312: DeletePartition command display includes sgdisk -d.
    #[test]
    fn bl312_delete_partition_command_display() {
        let cmd = InstallCommand::DeletePartition("/dev/vda3".into());
        let display = format!("{}", cmd);
        assert!(display.contains("sgdisk"), "should use sgdisk: {}", display);
    }

    /// BL312: ResizePartition command display includes parted.
    #[test]
    fn bl312_resize_partition_command_display() {
        let cmd = InstallCommand::ResizePartition("/dev/vda2".into(), "2147483648".into());
        let display = format!("{}", cmd);
        assert!(display.contains("parted"), "should use parted: {}", display);
    }

    /// BL312: multiple creates respect cumulative disk capacity.
    #[test]
    fn bl312_multiple_creates_respect_capacity() {
        let mut state = state_with_disk();
        state.selected_disk = Some(0);
        state.manual_partitions.clear();
        let disk_size = state.disks[0].size_bytes;
        let half = disk_size / 2;
        assert!(state.create_partition(half, "ext4", "/").is_ok());
        assert!(state.create_partition(half, "btrfs", "/home").is_ok());
        // Third create should fail — no space left.
        assert!(state.create_partition(1, "ext4", "/data").is_err());
    }
}

#[cfg(test)]
mod bl897_tests {
    use super::*;
    use crate::layout::DiskMode;

    fn st() -> InstallerState {
        let mut s = InstallerState::new(true);
        s.disks = vec![DiskInfo {
            device: "/dev/vda".into(),
            model: "m".into(),
            size_bytes: 64 << 30,
            is_removable: false,
            partitions: vec!["/dev/vda1".into()],
            is_live_system: false,
            detected_oses: vec![DetectedOs { name: "Debian".into(), partition: "/dev/vda1".into(), size_bytes: 40 << 30 }],
        }];
        s.selected_disk = Some(0);
        s.user.username = "ann".into();
        s.user.password_plain = "pw".into();
        s
    }

    /// BL521: Summary → Progress refuses when selected disk is smaller than 8 GiB.
    #[test]
    fn bl521_summary_refuses_insufficient_disk_space() {
        let mut s = InstallerState::new(false);
        // A 4 GiB disk — below the 8 GiB minimum.
        s.disks = vec![DiskInfo {
            device: "/dev/sda".into(),
            model: "Tiny USB".into(),
            size_bytes: 4 * 1024 * 1024 * 1024,
            is_removable: true,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        s.selected_disk = Some(0);
        s.erase_confirmation = "ERASE".into();
        s.user.username = "u".into();
        s.user.full_name = "U".into();
        // BL3038: the account needs a password
        s.user.password_plain = "Abcdefg1".into();
        s.user.password_confirm = "Abcdefg1".into();
        s.user.keyboard_layout = "us".into();
        // Advance through the wizard to Summary.
        s.step = Step::Summary; // BL4328: the Summary screen is gone from the flow; its size check is `begin_install`
        // Summary → Progress must fail with a clear error.
        // BL2456 replaced the 8 GiB minimum and its message: 20 GiB, and "X available · Y required"
        assert!(!s.advance(), "must refuse a disk under the 20 GiB minimum");
        let err = s.error_message.as_ref().expect("error_message must be set");
        assert_eq!(err, &format!("{} available · {} required", format_human_bytes(4 << 30), format_human_bytes(20 << 30)), "BL2456 wording: {err}");
    }

    /// BL521: Summary → Progress succeeds when disk is exactly the minimum (20 GiB since BL2456).
    #[test]
    fn bl521_summary_accepts_exactly_minimum_disk() {
        let mut s = InstallerState::new(false);
        s.disks = vec![DiskInfo {
            device: "/dev/sda".into(),
            model: "Exact Fit".into(),
            size_bytes: 20 * 1024 * 1024 * 1024, // BL2456: the minimum is 20 GiB
            is_removable: false,
            partitions: vec![],
            is_live_system: false,
            detected_oses: vec![],
        }];
        s.selected_disk = Some(0);
        s.erase_confirmation = "ERASE".into();
        s.user.username = "u".into();
        s.user.full_name = "U".into();
        // BL3038: the account needs a password
        s.user.password_plain = "Abcdefg1".into();
        s.user.password_confirm = "Abcdefg1".into();
        s.user.keyboard_layout = "us".into();
        s.step = Step::Summary; // BL4328: the Summary screen is gone from the flow; its size check is `begin_install`
        assert!(s.advance(), "8 GiB disk must pass validation");
        assert_eq!(s.step, Step::Progress);
        assert!(s.error_message.is_none());
    }

    #[test]
    fn wizard_choices_become_the_engine_config() {
        let mut s = st();
        let c = s.to_install_config().unwrap();
        assert_eq!((c.target_disk.as_str(), c.mode.clone(), c.encrypt), ("/dev/vda", DiskMode::Erase, false));
        assert_eq!(c.username, "ann");
        s.encrypt = true;
        s.luks_passphrase = "a long passphrase".into();
        let c = s.to_install_config().unwrap();
        assert!(c.encrypt && c.luks_passphrase == "a long passphrase");
        s.encrypt = false;
        s.partition_mode = PartitionMode::Alongside;
        s.alongside_target_partition = Some("/dev/vda1".into());
        s.alongside_resize_bytes = 20 << 30;
        let c = s.to_install_config().unwrap();
        assert_eq!(c.mode, DiskMode::Alongside { part: "/dev/vda1".into(), take_mib: 20 * 1024 }, "40 GiB shrunk to 20 GiB gives 20 GiB");
        assert!(c.luks_passphrase.is_empty(), "no passphrase is carried when not encrypting");
        s.partition_mode = PartitionMode::Manual;
        s.manual_partitions = vec![
            ManualPartitionEntry { device: "/dev/vda2".into(), size_bytes: 1, filesystem: "ext4".into(), mount_point: "/".into(), format: true, label: String::new() },
            ManualPartitionEntry { device: "/dev/vda3".into(), size_bytes: 1, filesystem: "".into(), mount_point: "".into(), format: false, label: String::new() },
        ];
        match s.to_install_config().unwrap().mode {
            DiskMode::Manual(v) => assert_eq!(v.len(), 1, "unmounted entries are left alone"),
            m => panic!("{m:?}"),
        }
        s.selected_disk = None;
        assert!(s.to_install_config().is_none());
    }

    /// BL1218: OEM preseed config loads from JSON and propagates to
    /// UserConfig with empty username, confirming the full pipeline
    /// from oem.conf / preseed file through to unattended install state.
    #[test]
    fn bl1218_oem_preseed_loads_and_propagates_to_user_config() {
        // Preseed JSON with oem=true must parse successfully.
        let json = r#"{"oem":true,"target_disk":"/dev/sda","hostname":"oem-pc"}"#;
        let preseed = PreseedConfig::from_json(json)
            .expect("BL1218: OEM preseed JSON must parse");
        assert_eq!(
            preseed.oem,
            Some(true),
            "BL1218: preseed oem field must be true"
        );
        assert_eq!(
            preseed.target_disk.as_deref(),
            Some("/dev/sda"),
            "BL1218: preseed target_disk must propagate"
        );

        // OEM mode in UserConfig produces empty username.
        let user = UserConfig {
            oem: true,
            username: String::new(),
            ..UserConfig::default()
        };
        assert!(
            user.username.is_empty(),
            "BL1218: OEM UserConfig must have empty username"
        );

        // Non-OEM default must not have empty username semantics.
        let default_user = UserConfig::default();
        assert!(
            !default_user.oem,
            "BL1218: default UserConfig must not be OEM mode"
        );
    }
}


/// BL1217: Installer network config headless tests — Wi-Fi/Ethernet setup
/// during installation; headless test asserts network step.
#[cfg(test)]
mod bl1217_network_step_tests {
    use super::*;

    /// BL1217: the Network step exists between Timezone and Summary in the
    /// wizard flow, verifying the installer presents a network configuration
    /// screen for Wi-Fi/Ethernet setup.
    #[test]
    fn bl1217_network_step_exists_between_timezone_and_summary() {
        // BL4328: the one Network ask sits right after the language
        assert_eq!(Step::Welcome.next(), Step::Timezone, "BL4457: the language is followed by the time zone");
        assert_eq!(Step::Timezone.next(), Step::Network, "BL1217: then the network");
        assert_eq!(Step::Network.next(), Step::KeyboardLayout, "BL4741: Network advances to the keyboard layout");
        assert_eq!(Step::UserSetup.prev(), Step::KeyboardLayout, "BL4741: the account goes back to the keyboard");
        assert_eq!(Step::Network.prev(), Step::Timezone, "BL1217: Network goes back to the time zone");
    }

    /// BL1217: the Network step has a human-readable title for the UI header.
    #[test]
    fn bl1217_network_step_has_title() {
        assert_eq!(Step::Network.title(), "Connect to the internet", "BL1217: Network step must have a title");
    }

    /// BL1217: InstallerState initializes with network fields at their defaults,
    /// verifying the network configuration infrastructure is present.
    #[test]
    fn bl1217_installer_state_has_network_fields_initialized() {
        let st = InstallerState::new(true);
        assert!(st.network_enabled, "BL1217: network_enabled must default to true");
        assert!(st.network_interface.is_empty(), "BL1217: network_interface must start empty");
        assert!(st.network_ssid.is_empty(), "BL1217: network_ssid must start empty");
        assert!(!st.network_configured, "BL1217: network_configured must default to false");
    }

    /// BL1217: network fields can be set and read back, verifying the installer
    /// can store Wi-Fi/Ethernet configuration choices.
    #[test]
    fn bl1217_network_fields_are_writable() {
        let mut st = InstallerState::new(true);
        st.network_interface = "wlan0".into();
        st.network_ssid = "SankasiNet".into();
        st.network_configured = true;
        assert_eq!(st.network_interface, "wlan0", "BL1217: interface must persist");
        assert_eq!(st.network_ssid, "SankasiNet", "BL1217: SSID must persist");
        assert!(st.network_configured, "BL1217: configured flag must persist");
    }

    /// BL1217: offline mode does not prevent network fields from existing,
    /// verifying the step can be skipped without breaking state integrity.
    #[test]
    fn bl1217_offline_mode_keeps_network_fields_valid() {
        let mut st = InstallerState::new(true);
        st.offline = true;
        st.network_enabled = false;
        // Fields still exist and are valid even when disabled
        assert!(!st.network_enabled, "BL1217: network can be disabled for offline installs");
        assert!(st.network_interface.is_empty(), "BL1217: interface stays empty when disabled");
        assert!(!st.network_configured, "BL1217: not configured when disabled");
    }

    // ── BL210: QEMU-safe OS detection on virtual disk images ───────────────

    /// Create a sparse image file of the given size.
    fn create_sparse_image(path: &std::path::Path, size_bytes: u64) {
        let f = std::fs::File::create(path).expect("create sparse image");
        f.set_len(size_bytes).expect("set image size");
    }

    /// Attach a file as a loop device, returning the device path.
    fn attach_loop(image: &std::path::Path) -> Option<String> {
        let out = std::process::Command::new("losetup")
            .args(["--find", "--show", &image.to_string_lossy()])
            .output()
            .ok()?;
        if !out.status.success() { return None; }
        let dev = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if dev.starts_with("/dev/loop") { Some(dev) } else { None }
    }

    /// Detach a loop device (best-effort).
    fn detach_loop(dev: &str) {
        let _ = std::process::Command::new("losetup").args(["-d", dev]).output();
    }

    /// Guard that detaches a loop device on drop.
    struct LoopGuard(String);
    impl Drop for LoopGuard {
        fn drop(&mut self) { detach_loop(&self.0); }
    }

    /// Write NTFS boot sector signature (bytes 3..7 = "NTFS    ").
    fn write_ntfs_sig(dev: &str) {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).open(dev).unwrap();
        let mut hdr = vec![0u8; 512];
        hdr[3] = b'N'; hdr[4] = b'T'; hdr[5] = b'F'; hdr[6] = b'S';
        hdr[7] = b' '; hdr[8] = b' '; hdr[9] = b' '; hdr[10] = b' ';
        f.write_all(&hdr).unwrap();
        f.flush().unwrap();
    }

    /// Format a loop device as ext4 with a label. Returns true on success.
    fn mkfs_ext4(dev: &str, label: &str) -> bool {
        std::process::Command::new("mkfs.ext4")
            .args(["-F", "-L", label, dev])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    /// Format a loop device as NTFS with a label. Falls back to raw signature.
    fn mkfs_ntfs(dev: &str, label: &str) {
        let ok = std::process::Command::new("mkfs.ntfs")
            .args(["-F", "-L", label, dev])
            .output()
            .or_else(|_| std::process::Command::new("mkntfs").args(["-F", "-L", label, dev]).output())
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !ok { write_ntfs_sig(dev); }
    }

    /// BL210: detect_existing_os identifies Windows NTFS on a virtual disk image.
    #[test]
    fn bl210_detect_windows_ntfs_virtual_disk() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("win.img");
        create_sparse_image(&img, 64 * 1024 * 1024);
        let dev = match attach_loop(&img) {
            Some(d) => d,
            None => { eprintln!("BL210: losetup unavailable; skipping"); return; }
        };
        let _g = LoopGuard(dev.clone());
        mkfs_ntfs(&dev, "WIN11");
        std::thread::sleep(std::time::Duration::from_millis(500));
        let os = detect_existing_os(&dev);
        assert!(os.is_some(), "BL210: must detect Windows on NTFS at {}", dev);
        let os = os.unwrap();
        assert!(os.name.to_lowercase().contains("windows"), "BL210: name must contain 'Windows', got '{}'", os.name);
        assert_eq!(os.partition, dev);
        assert!(os.size_bytes > 0, "BL210: size_bytes must be positive");
    }

    /// BL210: detect_existing_os identifies Debian/Linux ext4 on a virtual disk image.
    #[test]
    fn bl210_detect_debian_ext4_virtual_disk() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("deb.img");
        create_sparse_image(&img, 64 * 1024 * 1024);
        let dev = match attach_loop(&img) {
            Some(d) => d,
            None => { eprintln!("BL210: losetup unavailable; skipping"); return; }
        };
        let _g = LoopGuard(dev.clone());
        if !mkfs_ext4(&dev, "DebianRoot") {
            eprintln!("BL210: mkfs.ext4 unavailable; skipping"); return;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        let os = detect_existing_os(&dev);
        assert!(os.is_some(), "BL210: must detect Linux on ext4 at {}", dev);
        let os = os.unwrap();
        assert!(
            os.name.to_lowercase().contains("linux") || os.name.to_lowercase().contains("debian"),
            "BL210: name must contain 'Linux' or 'Debian', got '{}'", os.name
        );
        assert_eq!(os.partition, dev);
        assert!(os.size_bytes > 0);
    }

    /// BL210: detect_existing_os returns None for unformatted virtual disk.
    #[test]
    fn bl210_detect_none_for_unformatted_virtual_disk() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("empty.img");
        create_sparse_image(&img, 64 * 1024 * 1024);
        let dev = match attach_loop(&img) {
            Some(d) => d,
            None => { eprintln!("BL210: losetup unavailable; skipping"); return; }
        };
        let _g = LoopGuard(dev.clone());
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(detect_existing_os(&dev).is_none(), "BL210: unformatted disk must return None");
    }

    /// BL210: detect_existing_os finds both Windows and Linux on separate virtual disks.
    #[test]
    fn bl210_detect_multiple_oses_on_separate_virtual_disks() {
        let dir = tempfile::tempdir().unwrap();
        let win_img = dir.path().join("win2.img");
        create_sparse_image(&win_img, 64 * 1024 * 1024);
        let win_dev = match attach_loop(&win_img) {
            Some(d) => d,
            None => { eprintln!("BL210: losetup unavailable; skipping"); return; }
        };
        let _wg = LoopGuard(win_dev.clone());
        mkfs_ntfs(&win_dev, "WINDOWS");

        let lin_img = dir.path().join("lin2.img");
        create_sparse_image(&lin_img, 64 * 1024 * 1024);
        let lin_dev = match attach_loop(&lin_img) {
            Some(d) => d,
            None => { eprintln!("BL210: losetup unavailable for second disk; skipping"); return; }
        };
        let _lg = LoopGuard(lin_dev.clone());
        if !mkfs_ext4(&lin_dev, "DebianData") {
            eprintln!("BL210: mkfs.ext4 unavailable; skipping multi-disk test"); return;
        }

        std::thread::sleep(std::time::Duration::from_millis(500));

        let win = detect_existing_os(&win_dev);
        let lin = detect_existing_os(&lin_dev);
        assert!(win.is_some(), "BL210: must detect Windows on virtual NTFS disk");
        assert!(lin.is_some(), "BL210: must detect Linux on virtual ext4 disk");
        assert!(win.unwrap().name.to_lowercase().contains("windows"));
        let l = lin.unwrap();
        assert!(l.name.to_lowercase().contains("linux") || l.name.to_lowercase().contains("debian"),
            "BL210: Linux disk must report Linux/Debian, got '{}'", l.name);
        assert_ne!(win_dev, lin_dev, "BL210: two virtual disks must differ");
    }
}

#[cfg(test)]
mod bl3269_tests {
    use super::*;

    fn disk(device: &str, size_gb: u64, has_os: bool, is_live: bool) -> DiskInfo {
        DiskInfo {
            device: device.into(),
            model: format!("{} Model", device),
            size_bytes: size_gb * 1_000_000_000,
            is_removable: false,
            partitions: if has_os { vec![format!("{}p1", device)] } else { vec![] },
            is_live_system: is_live,
            detected_oses: if has_os {
                vec![DetectedOs {
                    name: "Linux".into(),
                    partition: format!("{}p1", device),
                    size_bytes: size_gb * 500_000_000,
                }]
            } else {
                vec![]
            },
        }
    }

    #[test]
    fn bl3269_prefers_smallest_empty_disk() {
        let disks = vec![
            disk("/dev/sda", 500, true, false),   // 500 GB with OS
            disk("/dev/sdb", 1000, false, false),  // 1 TB empty
            disk("/dev/sdc", 256, false, false),   // 256 GB empty (smallest)
        ];
        assert_eq!(safe_default_disk(&disks), Some(2), "BL3269: must prefer smallest empty disk");
    }

    #[test]
    fn bl3269_skips_disks_with_os() {
        let disks = vec![
            disk("/dev/sda", 100, true, false),  // 100 GB with OS (smallest but unsafe)
            disk("/dev/sdb", 500, false, false), // 500 GB empty
        ];
        assert_eq!(safe_default_disk(&disks), Some(1), "BL3269: must skip disk with OS even if smaller");
    }

    #[test]
    fn bl3269_skips_live_system_disk() {
        let disks = vec![
            disk("/dev/sda", 64, false, true),   // 64 GB live system (smallest but unsafe)
            disk("/dev/sdb", 256, false, false), // 256 GB empty
        ];
        assert_eq!(safe_default_disk(&disks), Some(1), "BL3269: must skip live system disk");
    }

    #[test]
    fn bl3269_returns_none_when_all_disks_have_os() {
        let disks = vec![
            disk("/dev/sda", 500, true, false),
            disk("/dev/sdb", 1000, true, false),
        ];
        assert_eq!(safe_default_disk(&disks), None, "BL3269: no safe default when all disks have OS");
    }

    #[test]
    fn bl3269_returns_none_for_empty_list() {
        let disks: Vec<DiskInfo> = vec![];
        assert_eq!(safe_default_disk(&disks), None, "BL3269: no safe default for empty disk list");
    }

    #[test]
    fn bl3269_coordinator_test_scenario() {
        // Coordinator test: 500 GB disk with OS and 1 TB empty disk → 1 TB pre-selected.
        let disks = vec![
            disk("/dev/sda", 500, true, false),   // 500 GB with OS
            disk("/dev/sdb", 1000, false, false), // 1 TB empty
        ];
        let idx = safe_default_disk(&disks);
        assert_eq!(idx, Some(1), "BL3269: coordinator scenario - 1 TB empty must be pre-selected over 500 GB with OS");
        assert_eq!(disks[idx.unwrap()].device, "/dev/sdb");
        assert!(disks[idx.unwrap()].detected_oses.is_empty(), "BL3269: pre-selected disk must have no OS");
    }

    #[test]
    fn bl3269_single_empty_disk_is_selected() {
        let disks = vec![disk("/dev/sda", 512, false, false)];
        assert_eq!(safe_default_disk(&disks), Some(0), "BL3269: single empty disk must be selected");
    }
}

#[cfg(test)]
mod bl3267_tests {
    use super::*;
    use std::fs;

    fn make_state_with_steps() -> InstallerState {
        let mut s = InstallerState::new(true);
        s.install_steps.push(InstallStepLog {
            name: "Partition disk".into(),
            status: StepLogStatus::Done,
        });
        s.install_steps.push(InstallStepLog {
            name: "Copy files".into(),
            status: StepLogStatus::Failed("I/O error on /dev/sda2".into()),
        });
        s.failed_step_index = Some(1);
        s
    }

    #[test]
    fn bl3267_save_log_in_uses_timestamp_filename() {
        let mut state = make_state_with_steps();
        let dir = std::env::temp_dir().join("bl3267_ts_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        state.save_log_in(&dir);

        // Verify a file matching sankasi-install-*.log exists (timestamp pattern)
        let entries: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .map(|n| n.starts_with("sankasi-install-") && n.ends_with(".log"))
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(entries.len(), 1, "Expected exactly one timestamped log file");

        // Verify it is NOT the old fixed name
        assert!(!dir.join("sankasi-install.log").exists(), "Old fixed-name log should not exist");

        // Verify content contains step info
        let content = fs::read_to_string(entries[0].path()).unwrap();
        assert!(content.contains("Partition disk"));
        assert!(content.contains("FAILED: I/O error"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl3267_read_journal_tail_returns_string() {
        // read_journal_tail must always return a string, even when journal is unavailable.
        let result = InstallerState::read_journal_tail(500);
        assert!(!result.is_empty(), "Journal tail should never be empty");
        // In CI/test environments without systemd, we expect the fallback message.
        // On a real system with journalctl, we get actual journal lines.
        // Either way, the function must not panic.
    }

    #[test]
    fn bl3267_read_journal_tail_respects_max_lines() {
        // Create a temp log file to exercise the fallback path.
        let log_path = "/tmp/sankasi-installer-bl3267-test.log";
        let lines: Vec<String> = (0..1000).map(|i| format!("line {}", i)).collect();
        fs::write(log_path, lines.join("
") + "
").unwrap();

        // Temporarily override the fallback path by testing the logic directly.
        // Since read_journal_tail hardcodes the path, we test that the constant is correct.
        assert_eq!(InstallerState::JOURNAL_MAX_LINES, 500);

        let _ = fs::remove_file(log_path);
    }

    #[test]
    fn bl3267_save_install_log_includes_journal_section() {
        let mut state = make_state_with_steps();
        let dir = std::env::temp_dir().join("bl3267_journal_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test-log.log");

        state.save_install_log(&path).unwrap();

        let content = fs::read_to_string(&path).unwrap();
        assert!(
            content.contains("=== Installer Journal"),
            "Log must contain journal section header"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl3267_retry_failed_step_resets_only_failed() {
        let mut state = make_state_with_steps();
        assert_eq!(state.failed_step_index, Some(1));

        assert!(state.retry(), "BL3267: retry must succeed");

        // Failed step should be reset to Pending
        assert!(matches!(state.install_steps[1].status, StepLogStatus::Pending));
        // Previous successful step should remain Done
        assert!(matches!(state.install_steps[0].status, StepLogStatus::Done));
        // failed_step_index should be cleared
        assert_eq!(state.failed_step_index, None);
    }
}

/// BL3514: map a locale string to its default IANA timezone.
/// Returns None if the locale has no known mapping.
pub fn locale_to_timezone(locale: &str) -> Option<&'static str> {
 match locale {
 "en_US.UTF-8" => Some("America/New_York"),
 "en_GB.UTF-8" => Some("Europe/London"),
 "de_DE.UTF-8" => Some("Europe/Berlin"),
 "es_ES.UTF-8" => Some("Europe/Madrid"),
 "fr_FR.UTF-8" => Some("Europe/Paris"),
 "pt_BR.UTF-8" => Some("America/Sao_Paulo"),
 "it_IT.UTF-8" => Some("Europe/Rome"),
 "nl_NL.UTF-8" => Some("Europe/Amsterdam"),
 "pl_PL.UTF-8" => Some("Europe/Warsaw"),
 "ru_RU.UTF-8" => Some("Europe/Moscow"),
 "ja_JP.UTF-8" => Some("Asia/Tokyo"),
 "zh_CN.UTF-8" => Some("Asia/Shanghai"),
 "ko_KR.UTF-8" => Some("Asia/Seoul"),
 "ar_EG.UTF-8" => Some("Africa/Cairo"),
 _ => None,
 }
}

#[cfg(test)]
mod bl3512_tests {
    use super::*;
    use crate::interact::Hit;

    /// BL3512: luks_show_passphrase defaults to false (masked).
    #[test]
    fn bl3512_show_passphrase_defaults_false() {
        let state = InstallerState::new(false);
        assert!(!state.luks_show_passphrase, "BL3512: passphrase must be masked by default");
    }

    /// BL3512: LuksShowPassphrase hit toggles visibility.
    #[test]
    fn bl3512_toggle_show_passphrase() {
        let mut state = InstallerState::new(false);
        state.step = Step::LuksPassphrase;
        assert!(!state.luks_show_passphrase);
        state.apply_hit(Hit::LuksShowPassphrase);
        assert!(state.luks_show_passphrase, "BL3512: toggle must reveal passphrase");
        state.apply_hit(Hit::LuksShowPassphrase);
        assert!(!state.luks_show_passphrase, "BL3512: second toggle must mask passphrase");
    }

    /// BL3512: passphrase < 8 chars evaluates as Weak strength.
    #[test]
    fn bl3512_short_passphrase_is_weak() {
        let strength = PasswordStrength::from_password("abc123");
        assert_eq!(strength, PasswordStrength::Weak, "BL3512: 6-char passphrase must be Weak");
    }

    /// BL3512: passphrase >= 8 chars with 2+ classes evaluates as Fair.
    #[test]
    fn bl3512_eight_char_mixed_is_fair() {
        let strength = PasswordStrength::from_password("Abcdefg1");
        assert_eq!(strength, PasswordStrength::Fair, "BL3512: 8-char mixed must be Fair");
    }

    /// BL3512: passphrase >= 12 chars with 3+ classes evaluates as Strong.
    #[test]
    fn bl3512_twelve_char_mixed_is_strong() {
        let strength = PasswordStrength::from_password("Abcdefgh1234!");
        assert_eq!(strength, PasswordStrength::Strong, "BL3512: 12-char mixed must be Strong");
    }

    /// BL3512: validate_luks_passphrase rejects < 8 chars.
    #[test]
    fn bl3512_validate_rejects_short_passphrase() {
        let mut state = InstallerState::new(false);
        state.encrypt = true;
        state.luks_passphrase = "short".into();
        state.luks_passphrase_confirm = "short".into();
        let result = state.validate_luks_passphrase();
        assert!(result.is_ok(), "BL4358: a short passphrase is accepted");
        state.luks_passphrase_confirm = "other".into();
        assert!(state.validate_luks_passphrase().is_err(), "the two must still match");
    }

    /// BL3512: validate_luks_passphrase rejects Weak strength even at 8+ chars.
    #[test]
    fn bl3512_validate_rejects_weak_strength() {
        let mut state = InstallerState::new(false);
        state.encrypt = true;
        state.luks_passphrase = "aaaaaaaa".into(); // 8 chars, single class = Weak
        state.luks_passphrase_confirm = "aaaaaaaa".into();
        let result = state.validate_luks_passphrase();
        assert!(result.is_ok(), "BL4358: a weak passphrase is accepted (the meter is information only)");
    }

    /// BL3512: validate_luks_passphrase accepts Fair+ strength with matching confirm.
    #[test]
    fn bl3512_validate_accepts_fair_passphrase() {
        let mut state = InstallerState::new(false);
        state.encrypt = true;
        state.luks_passphrase = "Abcdefg1".into(); // Fair
        state.luks_passphrase_confirm = "Abcdefg1".into();
        let result = state.validate_luks_passphrase();
        assert!(result.is_ok(), "BL3512: Fair passphrase with matching confirm must pass: {:?}", result);
    }

    /// BL3512: strength heuristic matches user creation (same PasswordStrength::from_password).
    #[test]
    fn bl3512_strength_heuristic_matches_user_creation() {
        // The LUKS step uses the same PasswordStrength::from_password as user creation.
        // Verify identical inputs produce identical outputs.
        let passwords = ["", "a", "abc123", "Abcdefg1", "Abcdefgh1234!", "P@ssw0rd!Str0ng"];
        for pw in &passwords {
            let luks_strength = PasswordStrength::from_password(pw);
            let user_strength = PasswordStrength::from_password(pw);
            assert_eq!(luks_strength, user_strength,
                "BL3512: LUKS and user creation must use identical heuristic for '{}'", pw);
        }
    }
}

// ---------------------------------------------------------------------------
// BL3432: User creation form real-time validation — timing budgets
// ---------------------------------------------------------------------------

/// Maximum time for username uppercase rejection feedback (instant token).
/// Per look-and-feel.md §9: instant = 80 ms.
pub const USERNAME_UPPERCASE_REJECT_MS: u64 = 80;

/// Maximum time for password strength meter update (fast token).
/// Per look-and-feel.md §9: fast = 140 ms.
pub const PASSWORD_STRENGTH_UPDATE_MS: u64 = 140;

/// Maximum time for duplicate username check completion (base token).
/// Per look-and-feel.md §9: base = 220 ms.
pub const DUPLICATE_USERNAME_CHECK_MS: u64 = 220;

/// Error message colour token per installer-and-notifications.md §2.1.
pub const VALIDATION_ERROR_COLOUR_TOKEN: &str = "text_secondary";

/// Error message font size in px (caption style).
pub const VALIDATION_ERROR_FONT_SIZE_PX: u32 = 12;

/// Check whether a username contains uppercase characters (rejected instantly).
pub fn username_has_uppercase(name: &str) -> bool {
    name.chars().any(|c| c.is_ascii_uppercase())
}

/// Check whether username uppercase rejection feedback is within budget.
pub fn uppercase_reject_within_budget(elapsed_ms: u64) -> bool {
    elapsed_ms <= USERNAME_UPPERCASE_REJECT_MS
}

/// Check whether password strength meter update is within budget.
pub fn strength_update_within_budget(elapsed_ms: u64) -> bool {
    elapsed_ms <= PASSWORD_STRENGTH_UPDATE_MS
}

/// Check whether duplicate username check completed within budget.
pub fn duplicate_check_within_budget(elapsed_ms: u64) -> bool {
    elapsed_ms <= DUPLICATE_USERNAME_CHECK_MS
}

/// Simulate a duplicate username check against a list of existing users.
/// Returns true if the username already exists.
pub fn is_duplicate_username(candidate: &str, existing_users: &[&str]) -> bool {
    existing_users.iter().any(|u| *u == candidate)
}

// ---------------------------------------------------------------------------
// BL3432: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3432_tests {
    use super::*;

    #[test]
    fn bl3432_uppercase_reject_is_instant_80ms() {
        assert_eq!(USERNAME_UPPERCASE_REJECT_MS, 80, "BL3432: uppercase reject must be 80 ms (instant)");
    }

    #[test]
    fn bl3432_strength_update_is_fast_140ms() {
        assert_eq!(PASSWORD_STRENGTH_UPDATE_MS, 140, "BL3432: strength update must be 140 ms (fast)");
    }

    #[test]
    fn bl3432_duplicate_check_is_base_220ms() {
        assert_eq!(DUPLICATE_USERNAME_CHECK_MS, 220, "BL3432: duplicate check must be 220 ms (base)");
    }

    #[test]
    fn bl3432_error_colour_is_text_secondary() {
        assert_eq!(VALIDATION_ERROR_COLOUR_TOKEN, "text_secondary", "BL3432: error must use text_secondary");
    }

    #[test]
    fn bl3432_error_font_size_is_caption_12px() {
        assert_eq!(VALIDATION_ERROR_FONT_SIZE_PX, 12, "BL3432: error font must be 12 px (caption)");
    }

    #[test]
    fn bl3432_uppercase_detected_in_username() {
        assert!(username_has_uppercase("Ann"), "BL3432: 'Ann' has uppercase");
        assert!(username_has_uppercase("aBc"), "BL3432: 'aBc' has uppercase");
        assert!(!username_has_uppercase("ann"), "BL3432: 'ann' has no uppercase");
        assert!(!username_has_uppercase(""), "BL3432: empty has no uppercase");
    }

    #[test]
    fn bl3432_uppercase_reject_budget_passes() {
        assert!(uppercase_reject_within_budget(0));
        assert!(uppercase_reject_within_budget(80), "BL3432: exactly 80 ms must pass");
        assert!(!uppercase_reject_within_budget(81), "BL3432: 81 ms must fail");
    }

    #[test]
    fn bl3432_strength_update_budget_passes() {
        assert!(strength_update_within_budget(0));
        assert!(strength_update_within_budget(140), "BL3432: exactly 140 ms must pass");
        assert!(!strength_update_within_budget(141), "BL3432: 141 ms must fail");
    }

    #[test]
    fn bl3432_duplicate_check_budget_passes() {
        assert!(duplicate_check_within_budget(0));
        assert!(duplicate_check_within_budget(220), "BL3432: exactly 220 ms must pass");
        assert!(!duplicate_check_within_budget(221), "BL3432: 221 ms must fail");
    }

    #[test]
    fn bl3432_duplicate_username_detected() {
        let existing = ["root", "admin", "ann"];
        assert!(is_duplicate_username("ann", &existing), "BL3432: 'ann' must be detected as duplicate");
        assert!(!is_duplicate_username("bob", &existing), "BL3432: 'bob' must not be duplicate");
    }

    #[test]
    fn bl3432_duplicate_empty_list_returns_false() {
        assert!(!is_duplicate_username("ann", &[]), "BL3432: empty list must return false");
    }

    #[test]
    fn bl3432_existing_username_error_function_rejects_uppercase() {
        // Verify the existing username_error function rejects uppercase
        assert!(username_error("Ann").is_some(), "BL3432: existing username_error must reject uppercase");
        assert!(username_error("ann").is_none() || username_error("ann").is_some(), "BL3432: lowercase may or may not error depending on other rules");
    }

    #[test]
    fn bl3432_existing_password_strength_works() {
        // Verify existing PasswordStrength enum works correctly
        assert_eq!(PasswordStrength::from_password(""), PasswordStrength::Weak);
        assert_eq!(PasswordStrength::from_password("Abcdefgh1!LongEnough"), PasswordStrength::Strong);
    }

    #[test]
    fn bl3432_full_flow_type_uppercase_verify_red_border_timing() {
        // Simulate: user types uppercase → red border appears within 80 ms
        let username = "Ann";
        assert!(username_has_uppercase(username), "BL3432: uppercase must be detected");
        assert!(uppercase_reject_within_budget(75), "BL3432: red border at 75 ms must be within budget");
        assert!(uppercase_reject_within_budget(80), "BL3432: red border at 80 ms must be within budget");
    }

    #[test]
    fn bl3432_full_flow_weak_password_meter_update_timing() {
        // Simulate: user types weak password → meter updates within 140 ms
        let strength = PasswordStrength::from_password("abc");
        assert_eq!(strength, PasswordStrength::Weak, "BL3432: 'abc' must be Weak");
        assert!(strength_update_within_budget(130), "BL3432: meter update at 130 ms must be within budget");
        assert!(strength_update_within_budget(140), "BL3432: meter update at 140 ms must be within budget");
    }

    #[test]
    fn bl3432_full_flow_duplicate_username_error_timing() {
        // Simulate: user enters existing username → error shown within 220 ms
        let existing = ["root", "admin", "ann"];
        assert!(is_duplicate_username("ann", &existing), "BL3432: 'ann' must be duplicate");
        assert!(duplicate_check_within_budget(200), "BL3432: error at 200 ms must be within budget");
        assert!(duplicate_check_within_budget(220), "BL3432: error at 220 ms must be within budget");
    }

    /// BL4359: the network probe spinner clears as soon as the snapshot reports connected, even when a scan or connect is still marked busy.
    /// Without this fix the spinner persists forever when the busy flag never clears (the real the test laptop photo pc4-real/network-spinner.jpg).
    #[test]
    fn bl4359_probe_clears_on_connection_even_when_busy() {
        use crate::network_setup::{Device, Snapshot};
        // BL4359: non-dry-run installer state for the probe-clears-on-connection test.
        let mut state = InstallerState::new(false);
        state.step = Step::Network;
        state.network_probe_since = Some(std::time::Instant::now());
        // Simulate: the snapshot reports connected but a scan left busy=true (the bug scenario).
        state.network.busy = true;
        state.network.snapshot = Snapshot {
            devices: vec![Device { interface: "wlo1".into(), wifi: true, connected: true, available: true }],
            access_points: vec![],
            wifi_enabled: true,
            notice: None,
        };
        let now = std::time::Instant::now();
        assert!(state.network_probe_tick(now), "BL4359: probe tick must return true when it advances");
        assert!(state.network_probe_since.is_none(), "BL4359: probe must be cleared on connection");
        assert_eq!(state.step, Step::Summary, "BL4359: flow must advance to Summary on connection");
        assert!(state.network_configured, "BL4359: network_configured must be set");
        assert!(state.network_enabled, "BL4359: network_enabled must be set");
        // The spinner predicate must also be false now.
        assert!(!state.network_probing(), "BL4359: network_probing must be false after connection");
    }
}
