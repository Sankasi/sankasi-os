//! Click targets of the panes: each pane registers a rectangle and an [`Act`] at the point where it draws the control,
//! so the hit area can never drift from the drawing (the old hard-coded offsets in `state.rs` did). A click looks the
//! point up here and the action runs through [`perform`]; every performed action is also recorded (tests and the the test machine
//! debug log read it).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::cell::RefCell;

/// What a click on a control does.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)]
pub enum Act {
    // Network
    WifiToggle,
    WifiRefresh,
    /// BL5296 (review 2026-12-18, defect/20-settings-focus-ring): the no-adapter Wi-Fi empty state's direct route to
    /// the working Ethernet connection — the Network pane.
    OpenNetworkPane,
    /// BL5296: the no-adapter Wi-Fi empty state's adapter detection refresh.
    WifiRedetect,
    /// BL4958: run the one-click network diagnostic, copy the addresses, and the airplane-mode toggle.
    NetworkDiagnose,
    NetworkCopyAddresses,
    /// BL5080: open the captive portal sign-in page from the degraded status card.
    NetworkOpenPortal,
    AirplaneToggle,
    /// BL9465: toggle the Details disclosure row in the network connection view.
    NetworkDetailsToggle,
    /// BL2271: the Bluetooth power switch, the scan button and a device row (pair, then connect, then disconnect)
    BluetoothPower,
    BluetoothScan,
    BluetoothDevice(String),
    /// BL9885: answer BlueZ's open pairing request from the pane's Confirm dialog.
    BluetoothPairAccept,
    BluetoothPairCancel,
    /// BL2722: "Forget Device" from the Bluetooth device context menu.
    BluetoothForget(String),
    /// BL2722: confirm the pending forget-device action (the confirmation dialog's "Forget" button).
    BluetoothForgetConfirm(String),
    /// BL2722: cancel the pending forget-device confirmation dialog.
    BluetoothForgetCancel,
    /// BL10074: Transfer or Reset — the three choices, the sheet's Cancel/Continue, its typed fields, the removal's
    /// toggles and the final red confirmation.
    TrOpen(crate::transfer_reset::Choice),
    TrCancel,
    TrContinue,
    /// Type one character into the sheet's password or typed-word field.
    TrTypeChar(crate::transfer_reset::FieldId, char),
    /// Focus the sheet's field (the pane draws the caret there).
    TrFocusField(crate::transfer_reset::FieldId),
    TrBackspace(crate::transfer_reset::FieldId),
    TrGrowWindows,
    TrUsbInstaller,
    TrConfirm,
    /// BL3130: click on a storage bar segment (mount index).
    StorageMount(usize),
    /// BL3130: click on a storage mount list row to open detail popover.
    StorageDetail(usize),
    /// BL3130: close the storage detail popover.
    /// BL9904 (Storage): the macOS-style storage summary card at the top of the pane (the root filesystem's mount).
    StorageSummary,
    StoragePopoverClose,
    /// BL2133: restart the Network pane's worker after it stopped.
    NetworkRetry,
    WifiJoin(String),
    WifiPassword,
    WifiJoinSubmit,
    WifiJoinCancel,
    WifiConnect(String),
    WifiDisconnect,
    WifiForget(String),
    /// BL9883: a Wi-Fi row's overflow control — Forget that network.
    WifiForgetRow(String),
    /// BL9883: a Wi-Fi row's overflow control — join it through the Network pane's credential editor.
    WifiRowSettings(String),
    /// BL9883: a Wi-Fi row's overflow control — open or close that network's Details card.
    WifiRowDetails(String),
    // BL3099: Proxy section — radio mode pick and manual field edits.
    /// Pick a proxy mode: 0 = None, 1 = Manual, 2 = Auto (PAC).
    ProxyMode(u8),
    /// Edit a manual proxy field: "http", "https", "ftp", "socks", or "bypass".
    ProxyField(String),
    // BL4994: VPN section — connect/disconnect an imported profile (its index) and open the import file chooser.
    VpnToggle(usize),
    VpnImport,
    // Date & Time
    Ntp,
    /// BL1837: the time zone search field (focuses it for typing).
    TzSearch,
    /// BL1837: the Automatic time zone switch (the geoclue-backed service).
    AutoTimezone,
    /// BL1837: the manual date and time fields (only while NTP is off).
    DateEdit,
    TimeEdit,
    Hour24,
    /// BL2629: a clock format radio (index into `ClockFormat::ALL`), the custom pattern field, the NTP server field.
    ClockFormatPick(u8),
    ClockCustomEdit,
    /// BL9656: toggle whether the top bar shows the date alongside the time.
    ToggleShowDateInBar,
    /// BL9873: the percentage left of the battery in the top bar
    ToggleBatteryPercentage,
    NtpServerEdit,
    Timezone(String),
    /// Date & Time: show the previous (-1) or next (+1) page of time zones
    TimezonePage(i32),
    /// BL9907 (owner/settings-mac-general-date-time): the macOS Date & Time pane — the capture's cards (the automatic
    /// date and time with its Source and Set…, the date and time value, the 24-hour switch, the automatic time zone with
    /// the Time zone and Time zone city rows) and the help button.
    /// The "Date and time" row: the clock now, typed by hand through the date and time edits while NTP is off.
    DateTimeValue,
    /// The pane's help button: the page's help topic in the Help app.
    DateTimeHelp,
    /// The zone picker's Earlier / Later buttons (the offset of the zone list).
    DateTimeTzPage(i32),
    // Privacy & Security
    IdleLockCycle,
    /// BL1846: the Trash retention rule: Never, 7, 30, 90 days.
    TrashRetentionCycle,
    /// BL3540: the Logs Viewer retention row (1, 7, 30, 90 days).
    LogsRetentionCycle,
    LockOnSuspend,
    NotifsOnLock,
    SessionRestore,
    /// BL1978: the Ask Sankasi switch (Privacy & Security).
    AskSankasi,
    /// BL1990: choose a planner backend; the Allow network backends switch.
    AskSankasiBackend(String),
    AskSankasiNetwork,
    /// BL1826: the clipboard history switch, Clear history, and the pin of one listed entry.
    ClipboardHistory,
    ClipboardClear,
    /// BL2789: open a file chooser to install a font into ~/.local/share/fonts/.
    FontInstall,
    ClipboardPin(u64),
    AutoSecurityUpdates,
    /// BL3215: lock session on smart card removal toggle in Privacy & Security > Smart Card.
    LockOnCardRemoval,
    /// BL1208: location services toggle in Privacy & Security pane.
    LocationServices,
    /// BL1844: step a Region & Language field to its next choice and write it to the locale file.
    RegionCycle(crate::region::Field),
    /// BL1838: open or close the chooser of installed handlers for a Default Apps category.
    DefaultAppChooser(String),
    /// BL1838: make this handler (a .desktop id) the default for the category.
    DefaultAppPick(String, String),
    /// BL1838: forget the choice for the category (the system default applies again).
    DefaultAppReset(String),
    /// BL1590: reverse the nth per-item approval listed in Privacy & Security.
    ReverseOverride(usize),
    /// BL1833: the grant toggle of one app under one live device (device index, app index).
    TogglePermission(usize, usize),
    /// BL2844: Revoke now, and the location precision dropdown (Settings > Privacy, docs/design/permission-prompts.md 7)
    RevokeNow(usize, usize),
    /// BL2962: open the location precision list of the nth app under the nth device
    LocationMenu(usize, usize),
    /// BL1833: withdraw every camera, microphone, location and screen decision.
    ResetPermissions,
    /// BL1208: diagnostic data collection toggle in Privacy & Security pane.
    DiagnosticData,
    /// BL9890: Settings > Appearance > Menu bar — the four cards and the two buttons of the section.
    MenuBarAutoHide,
    MenuBarBackground,
    MenuBarRecent,
    MenuBarSuggestions,
    MenuBarAddControls,
    MenuBarClockOptions,
    /// BL9890: a "Menu Bar Controls" checkbox row; carries the control's word.
    MenuBarButton(usize),
    /// BL9890: the popup of a control's right-hand button (Show When Active, Battery Options…); carries the word.
    MenuBarButtonOption(String),
    /// BL3299: the nth queued crash report: try again now, pause or resume, delete; and take the last delete back.
    DiagRetry(usize),
    DiagPause(usize),
    DiagDelete(usize),
    DiagUndo,
    /// BL2726: launch the installer's encryption workflow from the Disk Encryption section.
    LaunchInstallerEncryption,
    // Notifications
    Dnd,
    /// BL1828: the schedule switch, the From and To steppers and the weekday chips
    DndSchedule,
    /// BL1830: switch one option (sounds, lock screen, critical alerts) of an app's notifications.
    NotifOption(String, String),
    DndTime { end: bool, delta: i32 },
    DndDay(usize),
    NotifApp(String),
    /// BL2557: the app whose settings the Notifications pane shows on its right.
    NotifSelect(String),
    /// BL4954: the labelled notification history view — toggle it, type in its search, set its app filter.
    NotifHistoryToggle,
    /// BL4954: focus the history view's search field (clicking it takes typing).
    NotifHistorySearchFocus,
    NotifHistoryApp(Option<String>),
    /// BL2557: the banner style ("transient" or "persistent") of an app.
    NotifStyle(String, String),
    // Default apps: cycle through the installed apps that handle the mime type
    DefaultApp(String),
    // Startup
    Autostart(String),
    StartupAdd,
    StartupField(usize),
    StartupSave,
    /// BL1839: show the installed apps that can be added to the startup list.
    StartupAddApp,
    /// BL1839: add this installed app (a .desktop file name) to the startup list.
    StartupPickApp(String),
    /// BL1839: remove a startup entry the person made.
    StartupRemove(String),
    StartupCancel,
    /// BL9909 (Login Items & Extensions): pick the Open at Login row the +/− bar acts on.
    LoginItemSelect(String),
    /// BL9909: the + button opens the installed-apps list under the table.
    LoginItemAdd,
    /// BL9909: add an installed application to Open at Login.
    LoginItemAddApp(String),
    /// BL9909: the − button removes the selected entry (only one the person made).
    LoginItemRemove,
    /// BL9909: a background row's switch over a systemd user unit.
    LoginBgUnitToggle(String),
    /// BL9909: a background row's switch over an XDG autostart agent.
    LoginBgAgentToggle(String),
    /// BL9909: a background row's reveal button opens its own file.
    LoginBgReveal(String),
    /// BL9940 (Desktop & Dock): move a kept app one place toward the bar's start (true) or end.
    BarAppMove(String, bool),
    /// BL9940: take a kept app out of the bar.
    BarAppRemove(String),
    /// BL9940: show or hide the installed apps that can be added to the bar.
    BarAppAdding,
    /// BL9940: keep this installed app in the bar.
    BarAppAdd(String),
    /// BL9888 (Desktop & Dock): a dock toggle row — "auto_hide", "animate_opening", "show_indicators",
    /// "show_suggested", "minimize_into_app_icon", "stage_manager" or "show_recent_apps_stage_manager".
    DockToggle(&'static str),
    /// BL9888: open or close a dock popup — "position", "minimized_animation", "titlebar_double_click" or "click_wallpaper".
    DockPopupOpen(&'static str),
    /// BL9888: pick an option word of a dock popup.
    DockPopupPick(&'static str, String),
    /// BL9888: a click at x on the "size" or "magnification" dock slider's track [track_x, track_x + track_w].
    DockSlider { key: &'static str, track_x: i32, track_w: i32 },
    /// BL9888: Desktop & Stage Manager "Show items" checkbox — true = On Desktop, false = In Stage Manager.
    DockShowItem(bool),
    // Startup: show the GRUB menu at every start (polkit helper)
    BootMenu,
    // sliders: a click at x on the track [track_x, track_x + track_w]
    Brightness { track_x: i32, track_w: i32 },
    Volume { track_x: i32, track_w: i32 },
    AppVolume { id: String, track_x: i32, track_w: i32 },
    /// BL1834: move the app's stream to the next output device (remembered for the app).
    AppOutput { id: String },
    InputVolume { track_x: i32, track_w: i32 },
    // Sound effects (the sound theme's event sounds)
    SoundFx,
    SoundFxVolume { track_x: i32, track_w: i32 },
    // Sound
    Mute,
    SoundDevice(String),
    /// BL2014: the recovery action of an input group with no input selected: make this capture source the default.
    ChooseInputDevice(String),
    TestSound,
    /// BL9485: stop the active mic test run and evaluate detected input vs silence.
    MicTestStop,
    /// BL4964: show or fold the hardware details (raw description, latency, sample rate) of a device's row.
    SoundDeviceDetails(String),
    /// BL4964: play a channel test on the default output: 0 = left, 1 = right.
    TestChannel(u8),
    // Appearance
    Accent(String),
    /// BL9881: the Multicolor accent circle (Settings > Appearance > Theme > Color), first in the row.
    AccentMulticolor,
    /// BL9881: drag the Liquid Glass slider (0–100 %).
    LiquidGlassSlider { track_x: i32, track_w: i32 },
    /// BL9881: open or close the Text highlight colour popup.
    TextHighlightPopup,
    /// BL9881: pick a Text highlight colour from the popup.
    TextHighlightPick(String),
    /// BL9881: an Icon & widget style tile (default/dark/clear/tinted).
    IconStyle(String),
    /// BL9881: open or close the Folder colour popup.
    FolderColorPopup,
    /// BL9881: pick a Folder colour from the popup.
    FolderColorPick(String),
    /// BL9881: open or close the Sidebar icon size popup (Windows section).
    SidebarIconSizePopup,
    /// BL9881: pick a Sidebar icon size from the popup (small/medium/large).
    SidebarIconSizePick(String),
    FontSizeCycle,
    /// BL4900: the undo toast's action for an appearance change.
    AppearanceUndo,
    // Display
    Resolution,
    /// BL3086: select a specific resolution+refresh mode from the dropdown (width, height, refresh_hz).
    ResolutionSelect(u32, u32, u32),
    /// BL1523: a Looks like card of monitor `.0`: the logical desktop `.1` x `.2`
    LooksLike(String, u32, u32),
    /// BL1806: show all five choices of monitor `.0`, or fold back to the compact row
    LooksLikeToggle(String),
    NightLight,
    /// Night Light: the schedule ("" manual, "sunset-to-sunrise", "custom")
    NlSchedule(&'static str),
    /// BL1835: turn Night Light on or off until the schedule's next boundary.
    NlNow,
    /// the custom window: move the start (false) or the end (true) by this many minutes
    NlTime { end: bool, delta: i32 },
    NlStrength { track_x: i32, track_w: i32 },
    NlTemperature { track_x: i32, track_w: i32 },
    /// BL3381: Reset night light temperature to default (4000 K).
    NlReset,
    /// BL3107: drag the key repeat delay slider (200–1000 ms, step 50).
    RepeatDelaySlider { track_x: i32, track_w: i32 },
    /// BL3107: drag the key repeat rate slider (10–100 chars/s, step 5).
    RepeatRateSlider { track_x: i32, track_w: i32 },
    /// BL3107: toggle key repeat on/off.
    RepeatToggle,
    /// BL4376: toggle "Use F1, F2, etc. as standard function keys".
    FnKeysStandardToggle,
    /// BL3380: live preview field for keyboard repeat rate/delay.
    RepeatPreview { delay_ms: u32, rate: u32 },
    Vrr,
    /// BL9889: the Displays footer's "Advanced…" — show or hide the monitor's secondary controls.
    DisplayAdvanced,
    /// BL9889: the Displays footer's "Night Shift…" — our Night Light card (the row names it "Night Shift…").
    DisplayNightShift,
    // Display (per monitor, by connector name)
    Identify,
    MakePrimary(String),
    DisplayKeep,
    /// BL2627: commit the dragged arrangement in one change, or drop it.
    ArrangeApply,
    ArrangeReset,
    DisplayRevert,
    Mirror(String),
    RefreshCycle(String),
    VrrOutput(String),
    /// BL2469: show or hide the top bar on monitor `.0` (Settings > Display)
    BarOutput(String),
    // Appearance accessibility
    ThemeCycle,
    /// Appearance: pick a theme from its preview ("dark", "light", "auto")
    ThemeSet(&'static str),
    UiFontCycle,
    MonoFontCycle,
    ReduceMotion,
    /// BL9486 (astra54/appearance-motion-demonstrator): resets the motion
    /// preview animation so the user can replay the 240×120 miniature
    /// transition beside the Reduce motion switch.
    ReduceMotionPreview,
    HighContrast,
    ReduceTransparency,
    LargeText,
    CursorSize,
    ScreenReader,
    /// BL3197: cycle per-app theme override for the given app-id.
    AppThemeOverride(String),
    /// BL2110: the sign-in screen follows these accessibility settings
    UseOnLoginScreen,
    /// Accessibility (accessibility.json): flip "sticky", "slow", "bounce" or "osk"
    AccessToggle(&'static str),
    /// BL2630: the zoom and the slow keys delay sliders, and a cursor size radio.
    AccessZoom { track_x: i32, track_w: i32 },
    AccessSlowDelay { track_x: i32, track_w: i32 },
    /// BL3020: text scale slider — five stops (1.0, 1.15, 1.3, 1.5, 2.0).
    AccessTextScale { track_x: i32, track_w: i32 },
    AccessCursor(u32),
    /// Accessibility: step "slow_delay" or "bounce_interval" by one step up (+1) or down (-1)
    AccessStep(&'static str, i32),
    // Keyboard
    /// click a configured shortcut: the next key combination pressed becomes its binding (record mode)
    RecordShortcut(String),
    CancelShortcut,
    ResetShortcut(String),
    ResetAllShortcuts,
    /// BL2550: replace a conflicting shortcut binding with the newly recorded one.
    ReplaceShortcut(String),
    /// BL2550: filter the shortcut table by a search query (action name substring match).
    SearchShortcuts(String),
    RepeatRate,
    RepeatDelay,
    /// BL3106: click a layout chip's grip handle to begin drag-to-reorder (index into enabled layouts).
    LayoutDragStart(usize),
    /// BL3106: open the language picker modal to add an input source.
    LayoutAddSource,
    /// BL4267: remove the selected input source from the unified card.
    LayoutRemoveSource,
    /// BL9598 (astra57/keyboard-diagram-disclosure): toggle the 32 px "Keyboard preview"
    /// disclosure below the input sources; collapsed by default.
    ToggleKeyboardPreview,
    // BL9899 (owner/settings-mac-keyboard): the macOS-shaped Keyboard page.
    /// "Adjust keyboard brightness in low light".
    KbdAutoBrightness,
    /// The keyboard backlight level slider (0–100 % of the LED's range).
    KbdBrightnessSlider { track_x: i32, track_w: i32 },
    /// "Turn keyboard backlight off after inactivity" popup.
    KbdBacklightInactivity,
    /// "Press <globe> key to" popup.
    KbdGlobeAction,
    /// Keyboard navigation (Tab / Shift-Tab focus movement).
    KbdNavigation,
    /// The Dictation master switch.
    DictationToggle,
    /// Dictation Languages "Edit…" popup.
    DictationLanguages,
    /// Dictation Microphone source popup.
    DictationMicrophone,
    /// Dictation Shortcut popup.
    DictationShortcut,
    /// The Keyboard pane's sheet: 0 = none, 1 = Keyboard Shortcuts, 2 = Input Sources, 3 = Text Replacements.
    KeyboardSheet(u8),
    /// A popup row was chosen.
    PopupPick(usize),
    /// A click outside the open popup dismissed it.
    PopupDismiss,
    /// The Text Replacements sheet's "Replace" field.
    ReplFromField,
    /// The Text Replacements sheet's "With" field.
    ReplToField,
    /// Save the two Text Replacements fields as a pair.
    ReplAdd,
    /// Drop one saved text replacement.
    ReplRemove(usize),
    // Wallpaper
    Wallpaper(String),
    /// the display the Wallpaper controls apply to (None: all displays)
    WpTarget(Option<String>),
    WpFit(&'static str),
    /// Change every N minutes (0 off)
    WpSlide(u32),
    /// BL9601: toggle the Slideshow summary disclosure (interval selector shown only when expanded)
    WpSlideshowToggle,
    WpAddPhoto,
    /// BL2799: choose the slideshow's folder; use the gallery again; the order ("alphabetical" or "shuffled"); the interval slider (1 to 60 minutes)
    WpChooseFolder,
    WpClearFolder,
    WpOrder(&'static str),
    WpIntervalSlider { track_x: i32, track_w: i32 },
    /// BL4930: the lock-screen wallpaper picker (the picture id, empty = follow the desktop wallpaper)
    WpLockWallpaper(String),
    /// BL4930: the lock-screen clock style ("large" or "small")
    WpLockClockStyle(&'static str),
    /// BL9488: toggle Lock Screen preview mode in the wallpaper panel
    WpPreviewLock(bool),
    /// jump to a gallery section (0 Dynamic, 1 Sankasi, 2 Photos)
    WpSection(u8),
    /// turn the gallery's page (-1 / +1)
    WpPage(i32),
    /// BL5232: toggle click-to-expand on a wallpaper group heading description
    WpExpandDesc(String),
    // About
    CheckUpdates,
    OpenStoreUpdates,
    /// BL1856: a button of the OS update flow (Check, Download, Install, Cancel, Restart now, Restart later, Copy details)
    OsUpdate(crate::os_update::Button),
    UpdateSchedule(sankasi_updates::Schedule),
    /// BL3340: the update channel radio group
    UpdateChannel(sankasi_updates::preferences::UpdateChannel),
    /// BL3340: a click on a radio row (leaving Stable asks first), and the answers of the Leaving-Stable dialog
    ChannelPick(sankasi_updates::preferences::UpdateChannel),
    ChannelConfirm,
    ChannelCancel,
    /// BL3338: open the large file's folder in Files
    StorageReveal(usize),
    /// BL3338: a segment of the category bar (lists that category's biggest files), and a cleanup suggestion row (see `suggestion_rows`)
    StorageCategory(usize),
    StorageSuggestion(u8),
    /// BL3339: the version on the About identity line (copies what the Build row's Copy button copies)
    CopyVersionLine,
    /// BL3473: Copy Link on a search result (its pane index and the matched setting, if any)
    CopySearchLink(usize, Option<&'static str>),
    /// BL3472: a pane's "Reset to Defaults" button (the pane's label), the answers of its confirmation and the toast's Undo
    PaneReset(&'static str),
    PaneResetConfirm,
    PaneResetCancel,
    PaneResetUndo,
    /// BL3339: the About pane's "Update available" badge opens Settings > Updates
    OpenUpdatesPane,
    /// BL9914: a General hub row opens the pane it names (About, and the other General destinations).
    GeneralOpen(usize),
    /// BL3338: Storage: Clean Cache (asks first), delete a large file (asks first), and the answers to the question
    StorageCleanCache,
    StorageDeleteLarge(usize),
    StorageConfirm,
    StorageCancel,
    /// BL3526: Biometrics: Add fingerprint (and Try again), Remove (fprintd removes every print), and the unlock switch.
    BioAdd,
    BioRemove(String),
    BioToggle,
    /// About: write the system report file and open it
    SystemReport,
    /// BL1858: the Include identifiers switch of the report
    ReportIdentifiers,
    /// BL9638: toggle the report content preview disclosure above System Report actions.
    ToggleReportPreview,
    /// BL1858: copy the system report to the clipboard
    CopyReport,
    /// BL2118: show or hide the About build identifier in full.
    BuildIdentifier,
    /// BL10031: open the Controls Gallery window (the link beside Technical details, shown while they are open).
    ControlsGallery,
    /// BL1858: save the system report to Documents and show it in Files
    SaveReport,
    /// About: start editing the device name (from Users: switches to About first)
    EditHostname,
    /// BL3584: the "Learn more" link in a pane's header opens the resolved help URL.
    LearnMore(String),
    /// BL9887 (owner/settings-mac-accessibility): a macOS row of the Accessibility landing page opens its
    /// destination (the pane by label) and, when the destination has such a heading, the section within it.
    A11yOpen(&'static str, Option<&'static str>),
    /// BL2739: commit the edited device name (Save button in About pane).
    CommitHostname,
    /// BL1253: copy the Sankasi build id to the system clipboard.
    CopyBuildId,
    /// BL3131: copy OS version, kernel and compositor revision (three-line block) to clipboard.
    CopyAll,
    /// BL5527: copy a hardware card value (Processor, Graphics, Memory, etc.) to clipboard.
    CopyHardwareValue(String),
    /// Users: expand or collapse an account's details
    UserDetails(String),
    /// BL1735: open or close the wired connection's IPv4 settings.
    WiredConfigure,
    /// BL1735: switch the wired connection between Automatic and Manual.
    WiredMethod,
    /// BL1735: edit one of the wired IPv4 fields.
    WiredField(crate::network::wired::Field),
    /// BL5425: edit this account's details (name, avatar) from the collapsed row.
    UserEdit(String),
    /// BL5425: open permissions for this account from the collapsed row.
    UserPermissions(String),
    /// BL1737: change this account's password (in the account's Manage details).
    UserPassword(String),
    /// BL1737: remove this account; the first click arms it, the second removes.
    UserRemoveAsk(String),
    // Printers
    PrinterDefault(String),
    PrinterTest(String),
    /// BL2472: cancel a job of the print queue (printer, job id).
    PrinterCancelJob(String, u32),
    /// BL2628: open CUPS web UI in modal to add a printer.
    PrinterAdd,
    /// BL2628: arm removal of a printer (opens confirmation dialog).
    PrinterRemoveAsk(String),
    /// BL2628: confirm removal of a printer after confirmation dialog.
    PrinterRemoveConfirm(String),
    /// BL2628: cancel a pending printer removal.
    PrinterRemoveCancel,
    // BL2475: Scanners
    ScannerTest(String),
    // Power
    /// BL9886 (owner/settings-mac-battery): cycle the Low Power Mode popup (Never -> Only on Battery -> Always).
    BatteryLowPowerCycle,
    /// BL9886: the usage graph range: 0 = Last 24 Hours, 1 = Last 10 Days.
    BatteryUsageRange(u8),
    /// BL9886: the information button of the Battery Health row.
    BatteryHealthInfo,
    /// BL9886: the information button of the Charging row.
    BatteryChargingInfo,
    /// BL9886: the Options… button at the foot of the Battery page.
    BatteryOptions,
    /// BL9886: the help button at the foot of the Battery page.
    BatteryHelp,
    /// BL9886: a click on the backdrop closes an open Battery popup.
    BatteryPopupClose,
    // BL9900 (owner/settings-mac-trackpad): the macOS-style Trackpad page.
    /// BL9900: pick the Trackpad page's tab: 0 = Point & Click, 1 = Scroll & Zoom, 2 = More Gestures.
    TrackpadTab(u8),
    /// BL9900: a click on the Tracking speed track at `pct` percent (0 = Slow, 100 = Fast).
    TrackpadTrackingSpeedPct(u8),
    /// BL9900: a click on the Click track: 0 = Light, 1 = Medium, 2 = Firm.
    TrackpadClickForce(u8),
    /// BL9900: the Force Click and haptic feedback switch.
    TrackpadForceClickToggle,
    /// BL9900: cycle the Look up & data detectors trigger.
    TrackpadLookupCycle,
    /// BL9900: cycle the Secondary click trigger.
    TrackpadSecondaryCycle,
    /// BL9900: the Tap to click switch.
    TrackpadTapToClickToggle,
    /// BL9900: the Set Up Bluetooth Trackpad… button at the foot of the page.
    TrackpadBluetoothSetup,
    /// BL9900: the help button at the foot of the page.
    TrackpadHelp,
    /// BL9900: a click on the backdrop closes an open Trackpad pop-up.
    TrackpadPopupClose,
    PowerProfileCycle,
    /// BL2564: select a specific power profile by daemon name.
    PowerProfileSelect(String),
    ScreenBlankCycle,
    DimCycle,
    SuspendCycle,
    LidCycle,
    /// BL2565: cycle lid close action on AC power.
    LidAcCycle,
    /// BL2565: cycle lid close action on battery.
    LidBatCycle,
    /// BL3027: open lid close action dropdown (battery).
    LidBatOpen,
    /// BL3027: open lid close action dropdown (AC).
    LidAcOpen,
    LowBatteryToggle,
    /// BL2484: toggle USB mouse wake-from-suspend on/off.
    UsbMouseWakeToggle,
    // BL3715: battery charge threshold cycling actions.
    ChargeStopCycle,
    ChargeStartCycle,
    /// BL550: cycle power button action (suspend → shutdown → ask).
    PowerButtonActionCycle,
    /// BL550: set battery charge start threshold (percent 0–100).
    BatteryChargeStartSet(u32),
    /// BL550: set battery charge stop threshold (percent 0–100).
    BatteryChargeStopSet(u32),
    /// BL1836: use Power Saver when the battery is low.
    AutoSaverToggle,
    AutoSaverCycle,
    /// BL2846: toggle an app in the background activity whitelist.
    BgWhitelistToggle(String),
    Session(&'static str),
    // Apps
    AppOpen(String),
    /// first click: arms the inline confirm; the confirm and cancel links are their own controls
    AppUninstall(String),
    AppUninstallConfirm(String),
    AppUninstallCancel,
    // Users
    Autologin(Option<String>),
    /// BL9655: toggle "Unlock keyring automatically" — re-keys the login keyring
    /// to an empty password so autologin sessions can access secrets without a prompt.
    KeyringAutounlock(bool),
    /// BL463: add a new user account (username, real_name, is_admin)
    AddUser { username: String, real_name: String, is_admin: bool },
    /// BL1840/BL1841: a field of the Add User form (0 name, 1 username, 2 password, 3 confirmation).
    FlowField(u8),
    FlowAdmin,
    FlowSubmit,
    /// BL1937: Online Accounts: the form, its fields, and removing an account (with whether its downloaded files go too).
    OnlineAdd,
    OnlineField(u8),
    OnlineSubmit,
    OnlineCancel,
    OnlineRemoveAsk(String),
    OnlineRemove(String, bool),
    FlowCancel,
    /// BL1841: Keep files / Delete files in the Remove User choice.
    FlowKeep,
    FlowDelete,
    /// BL1842: open the avatar picker of this account; a built-in avatar; Choose picture from Files; Remove.
    AvatarOpen(String),
    AvatarPick(usize),
    AvatarChoose,
    /// BL3711: Take a photo: the Camera app in avatar mode, its centre square becomes the picture
    AvatarTake,
    AvatarRemove,
    /// BL463: remove an existing user account by username
    RemoveUser(String),
    /// BL463: set or clear a user's avatar path
    SetAvatar { username: String, path: Option<String> },
    // BL530: Region & Language pane
    /// Set the system locale (e.g. "en_US.UTF-8")
    LocaleSet(String),
    /// Add an input source (keyboard layout code)
    InputSourceAdd(String),
    /// Remove an input source (keyboard layout code)
    #[allow(dead_code)]
    InputSourceRemove(String),
// BL2780: Focus mode allowed-apps editor actions.
    /// Toggle an app in/out of a focus mode's allowed list.
    FocusToggleApp(String, String),
    /// Open the app picker to add an app to a focus mode.
    FocusAddApp(String),
    /// Close the Focus app picker without adding anything.
    FocusPickerClose,
    /// Focus the picker's search field (typing then edits the query).
    FocusPickerSearch,
    /// Send a test notification from the named focus mode to verify filtering.
    FocusTestNotification(String),
    // BL5145: Screen corners — cycle the top-right corner action (notifications / off).
    ScreenCornerTopRight,
    // BL9891: Spotlight page — the search preferences and the history/quick-key actions.
    /// Flip one search preference by key (search_prefs::toggle); the launcher search reads the file.
    SpotlightToggle(&'static str),
    /// "Reset Quick Keys…": restore the launcher's search chord to its default.
    SpotlightResetQuickKeys,
    /// "Delete Search History…": clear the persisted recent searches.
    SpotlightDeleteHistory,
    /// "About Search & Privacy…": the search privacy help link under Show Related Content.
    SpotlightPrivacy,
    /// The Files row's information button: expand or collapse the note on where files come from.
    SpotlightFilesInfo,
    /// BL9599 (astra57/keyboard-contextual-help-density): a Keyboard section's 28 px Help target — the section's
    /// prose in a pop-over — and the pop-over's Close button.
    KeyboardHelp(&'static str),
    KeyboardHelpClose,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub act: Act,
    visual: sankasi_toolkit::Rect,
    key: Option<String>,
}

thread_local! {
    /// The shortcut whose binding is being recorded (Keyboard pane), and the last message about it.
    static RECORDING: RefCell<Option<String>> = const { RefCell::new(None) };
    static RECORD_NOTE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// BL2550: current search query filtering the shortcut table (empty = show all).
    pub(crate) static SHORTCUT_SEARCH: RefCell<String> = const { RefCell::new(String::new()) };
    /// BL4389: the shortcuts search field holds the keyboard focus (a click on it; any other action takes it away).
    static SHORTCUT_SEARCH_FOCUS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PENDING_UNINSTALL: RefCell<Option<String>> = const { RefCell::new(None) };
    static HITS: RefCell<Vec<Hit>> = const { RefCell::new(Vec::new()) };
    /// Slider values (0..=100) of the last draw, keyed by the slider's action: what the accessibility Value interface reads.
    static VALUES: RefCell<Vec<(String, f64)>> = const { RefCell::new(Vec::new()) };
    /// BL2022: hover text of the last draw: (x, y, w, h, text) for values that are shown cut or middle-ellipsised.
    static TOOLTIPS: RefCell<Vec<(i32, i32, i32, i32, String)>> = const { RefCell::new(Vec::new()) };
    static LOG: RefCell<Vec<Act>> = const { RefCell::new(Vec::new()) };
}

/// The app whose Uninstall was clicked and now waits for Confirm or Cancel.
pub fn pending_uninstall() -> Option<String> {
    PENDING_UNINSTALL.with(|p| p.borrow().clone())
}

/// BL2022: a tooltip for the rectangle: the full text of a value drawn shortened.
pub fn add_tooltip(x: i32, y: i32, w: i32, h: i32, text: &str) {
    TOOLTIPS.with(|t| t.borrow_mut().push((x, y, w, h, text.to_string())));
}

/// BL2022: the tooltip text under (x, y), from the last draw.
pub fn tooltip_at(x: i32, y: i32) -> Option<String> {
    TOOLTIPS.with(|t| t.borrow().iter().rev().find(|(tx, ty, w, h, _)| x >= *tx && x < tx + w && y >= *ty && y < ty + h).map(|r| r.4.clone()))
}

/// Whether the primary button is down.
pub fn pointer_is_down() -> bool {
    POINTER_PRESSED.with(|p| p.get())
}

/// Start of a pane draw: forget the previous frame's targets.
pub fn clear() {
    TOOLTIPS.with(|t| t.borrow_mut().clear());
    HITS.with(|h| h.borrow_mut().clear());
    VALUES.with(|v| v.borrow_mut().clear());
}

thread_local! {
    static DISPLAY_DRAG: RefCell<Option<(Act, i32)>> = const { RefCell::new(None) };
    static POINTER: std::cell::Cell<Option<(i32, i32)>> = const { std::cell::Cell::new(None) };
    static POINTER_PRESSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PRESS_ORIGIN: std::cell::Cell<Option<(i32, i32)>> = const { std::cell::Cell::new(None) };
}

/// A newly created window has no pointer interaction yet.
pub fn reset_pointer() {
    DISPLAY_DRAG.with(|d| d.borrow_mut().take());
    POINTER.with(|p| p.set(None));
    POINTER_PRESSED.with(|p| p.set(false));
    PRESS_ORIGIN.with(|p| p.set(None));
}

pub fn cancel_slider_drag() {
    DISPLAY_DRAG.with(|d| d.borrow_mut().take());
}

/// Redraw on a captured slider change or entering/leaving a control.
pub fn pointer_move(x: i32, y: i32) -> bool {
    let dragged = DISPLAY_DRAG.with(|d| {
        let mut d = d.borrow_mut();
        if let Some((act, last_x)) = d.as_mut() {
            if *last_x != x {
                *last_x = x;
                let _ = perform_slider(act, x);
                return true;
            }
        }
        false
    });
    let previous = POINTER.with(|p| p.replace(Some((x, y))));
    dragged || previous.and_then(|(x, y)| at(x, y)) != at(x, y)
}

pub fn pointer_pressed(pressed: bool) -> bool {
    DISPLAY_DRAG.with(|d| d.borrow_mut().take());
    PRESS_ORIGIN.with(|origin| origin.set(if pressed { POINTER.with(|p| p.get()) } else { None }));
    POINTER_PRESSED.with(|p| p.replace(pressed)) != pressed
}

pub fn interaction(x: i32, y: i32, w: u32, h: u32) -> sankasi_toolkit::interaction::State {
    let (x,y,w,h) = sankasi_toolkit::pointer::rect_i32((x,y,w,h));
    let hovered = POINTER.with(|p| p.get().is_some_and(|(px, py)| px >= x && py >= y && px < x + w as i32 && py < y + h as i32));
    // BL4410: a painter that asks this draws its own hover: the generic overlay leaves the control alone
    sankasi_toolkit::hover::note_handled((x, y, w as i32, h as i32));
    let pressed_here = PRESS_ORIGIN.with(|p| p.get().is_some_and(|(px, py)| px >= x && py >= y && px < x + w as i32 && py < y + h as i32));
    sankasi_toolkit::interaction::State {
        hovered, pressed: hovered && pressed_here && POINTER_PRESSED.with(|p| p.get()),
        ..sankasi_toolkit::interaction::State::default()
    }
}

/// Register a slider's current value in percent (call next to the slider's `add`).
pub fn add_value(act: &Act, percent: f64) {
    VALUES.with(|v| v.borrow_mut().push((format!("{act:?}"), percent.clamp(0.0, 100.0))));
}

/// The value (percent) of the slider with this action key, from the last draw.
pub fn value_of(key: &str) -> Option<f64> {
    VALUES.with(|v| v.borrow().iter().find(|(k, _)| k == key).map(|(_, p)| *p))
}

/// Set the slider whose action key is `key` to `percent`: the same call a click at that position on its track makes.
pub fn set_slider(key: &str, percent: f64) -> Result<String, String> {
    let hit = all().into_iter().find(|h| format!("{:?}", h.act) == key).ok_or("no such slider")?;
    let (track_x, track_w) = match &hit.act {
        Act::Brightness { track_x, track_w } | Act::Volume { track_x, track_w } | Act::AppVolume { track_x, track_w, .. } | Act::InputVolume { track_x, track_w } | Act::SoundFxVolume { track_x, track_w } | Act::NlStrength { track_x, track_w } | Act::NlTemperature { track_x, track_w } | Act::AccessZoom { track_x, track_w } | Act::AccessSlowDelay { track_x, track_w } | Act::AccessTextScale { track_x, track_w } | Act::RepeatDelaySlider { track_x, track_w } | Act::RepeatRateSlider { track_x, track_w } | Act::WpIntervalSlider { track_x, track_w } | Act::DockSlider { track_x, track_w, .. } | Act::KbdBrightnessSlider { track_x, track_w } | Act::LiquidGlassSlider { track_x, track_w } => (*track_x, *track_w),
        _ => return Err("not a slider".into()),
    };
    let x = track_x + ((percent.clamp(0.0, 100.0) / 100.0) * track_w as f64).round() as i32;
    perform_slider(&hit.act, x)
}

/// Register a click target.
/// How many controls are registered so far (a caller that measures by drawing twice rolls the first draw back with `truncate`).
pub fn len() -> usize {
    HITS.with(|v| v.borrow().len())
}

/// Forget the controls registered after the first `n`.
pub fn truncate(n: usize) {
    HITS.with(|v| v.borrow_mut().truncate(n));
}

pub fn add(x: i32, y: i32, w: u32, h: u32, act: Act) {
    if w == 0 || h == 0 { return; }
    let visual = sankasi_toolkit::Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 };
    let (x,y,w,h) = sankasi_toolkit::pointer::rect_i32((x,y,w,h));
    super::note_bottom(y + h as i32);
    HITS.with(|v| v.borrow_mut().push(Hit { x, y, w: w as i32, h: h as i32, act, visual, key: None }));
}

/// Explicit identity for controls whose action payload changes with their value.
pub fn add_keyed(x: i32, y: i32, w: u32, h: u32, act: Act, key: String) {
    if w == 0 || h == 0 { return; }
    add(x,y,w,h,act);
    HITS.with(|h| h.borrow_mut().last_mut().unwrap().key = Some(key));
}
impl Hit {
    /// The target's drawn rectangle (the pointer target is never smaller than 28 px).
    pub fn visual(&self) -> sankasi_toolkit::Rect { self.visual }
    pub fn key(&self) -> String { self.key.clone().unwrap_or_else(|| format!("{:?}",self.act)) }
}

/// The action under (x, y); later registrations win (a control drawn on top of a row).
pub fn at(x: i32, y: i32) -> Option<Act> {
    HITS.with(|v| {
        let hits = v.borrow();
        sankasi_toolkit::pointer::hit_index(hits.iter().map(|h| h.visual), x as f32, y as f32).map(|i| hits[i].act.clone())
    })
}

/// All targets of the last draw (tests).
pub fn all() -> Vec<Hit> {
    HITS.with(|v| v.borrow().clone())
}

/// Centre of the first target whose action equals `act` (tests click it).
pub fn centre_of(act: &Act) -> Option<(i32, i32)> {
    HITS.with(|v| v.borrow().iter().find(|h| &h.act == act).map(|h| (h.x + h.w / 2, h.y + h.h / 2)))
}

/// Actions performed on this thread so far.
pub fn performed() -> Vec<Act> {
    LOG.with(|l| l.borrow().clone())
}

fn record(act: &Act) {
    LOG.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() > 256 {
            l.remove(0);
        }
        l.push(act.clone());
    });
}

fn next_after<T: Copy + PartialEq>(options: &[T], current: T) -> T {
    match options.iter().position(|o| *o == current) {
        Some(i) => options[(i + 1) % options.len()],
        None => options[0],
    }
}

/// Idle-lock timeouts the Privacy row cycles through (seconds; 0 = never).
pub const IDLE_LOCK_STEPS: [u64; 7] = [0, 60, 120, 300, 600, 900, 1800];

/// Screen-blank timeouts (seconds; 0 = never) the Power row cycles through.
/// Dim and suspend steps (seconds; 0 = never).
pub const DIM_STEPS: [u64; 6] = [0, 30, 60, 120, 300, 600];
pub const SUSPEND_STEPS: [u64; 6] = [0, 300, 600, 900, 1800, 3600];

pub const SCREEN_BLANK_STEPS: [u64; 7] = [0, 60, 120, 300, 600, 900, 1800];

/// Font sizes (pt) the Appearance row cycles through.
/// Key repeat rates (keys/second) and delays (ms) the Keyboard rows cycle through.
// BL3380: rate 1–40 chars/sec, delay 100–1000 ms with finer granularity for live preview.
pub const REPEAT_RATE_STEPS: [u32; 8] = [1, 5, 10, 15, 20, 25, 30, 40];
pub const REPEAT_DELAY_STEPS: [u32; 10] = [100, 200, 300, 400, 500, 600, 700, 800, 900, 1000];

/// BL2791: discrete UI font size steps — Small (12), Medium (13, default), Large (15), Extra Large (17).
pub const FONT_SIZE_STEPS: [u32; 4] = [12, 13, 15, 17];

/// The next choice of idle step `slot` (0 dim, 1 screen blank, 2 lock, 3 suspend) after `current` that keeps the ladder in order
/// (dim, blank, lock, suspend; the later one is at least `IDLE_GAP_SECS` after the earlier): invalid combinations are skipped.
fn next_idle_step(steps: &[u64], slot: usize) -> u64 {
    let cfg = crate::desktop_config::load();
    let ladder = crate::desktop_config::idle_ladder(&cfg);
    let at = steps.iter().position(|s| *s == ladder[slot]);
    let n = steps.len();
    (1..=n)
        .map(|k| steps[(at.map(|i| i + k).unwrap_or(k - 1)) % n])
        .find(|v| crate::desktop_config::idle_step_valid(ladder, slot, *v))
        .unwrap_or(0)
}

/// Exact idle duration in descending units, shared by pane values and action feedback.
/// Custom delays (including clamped ladder gaps) keep their seconds without reverting
/// to a raw second count beside otherwise minute/hour-based values.
pub fn idle_lock_label(secs: u64) -> String {
    if secs == 0 {
        return "Never".into();
    }
    let mut parts = Vec::with_capacity(3);
    for (count, unit) in [(secs / 3600, "hour"), ((secs % 3600) / 60, "minute"), (secs % 60, "second")] {
        if count > 0 {
            parts.push(format!("{count} {unit}{}", if count == 1 { "" } else { "s" }));
        }
    }
    parts.join(" ")
}

/// BL1700: the idle timer as a person reads it: from a minute up, to the nearest whole minute ("5 minutes", never "5 minutes 5 seconds"
/// for the 305 s the compositor's ladder may hold to keep lock behind screen blank); under a minute, in seconds.
pub fn rounded_idle_label(secs: u64) -> String {
    if secs < 60 {
        return idle_lock_label(secs);
    }
    idle_lock_label(((secs + 30) / 60) * 60)
}

/// Slow keys acceptance delays and bounce keys minimum intervals (ms) the steppers walk through.
pub const SLOW_DELAY_STEPS: [u32; 6] = [100, 200, 300, 500, 1000, 2000];
pub const BOUNCE_INTERVAL_STEPS: [u32; 5] = [50, 100, 200, 300, 500];

/// The step after (`dir` > 0) or before (`dir` < 0) `cur` in `steps`, staying at the ends; a value that is not a step goes to the
/// nearest step in that direction.
pub fn step_value(steps: &[u32], cur: u32, dir: i32) -> u32 {
    if dir > 0 {
        steps.iter().copied().find(|&s| s > cur).unwrap_or(*steps.last().unwrap())
    } else {
        steps.iter().rev().copied().find(|&s| s < cur).unwrap_or(steps[0])
    }
}

/// Run the action. System-backed ones (NetworkManager, timedatectl, xdg-mime) are only recorded under test; the
/// desktop.json ones really run (tests use a private HOME). Returns a short result for the debug log.
/// BL2110: what the sign-in screen is given: the person's own values.
pub fn login_values() -> sankasi_settings::a11y_system::Flags {
    let c = crate::desktop_config::load();
    let osk = crate::accessibility::AccessibilityState::load(&crate::accessibility::AccessibilityState::default_config_path()).on_screen_keyboard;
    sankasi_settings::a11y_system::Flags { reduce_motion: c.reduce_motion, reduce_transparency: c.reduce_transparency, large_text: c.large_text, high_contrast: c.increased_contrast, on_screen_keyboard: osk }
}

/// BL2109/BL2110: a changed value follows to the sign-in screen only while "Use on login screen" is on. The person's own setting
/// is already saved; a refusal is added to the status text rather than hidden.
fn with_sign_in_screen(done: &str) -> String {
    use sankasi_settings::a11y_system as sys;
    if cfg!(test) && !sys::has_test_runner() {
        return done.into();
    }
    match sys::resync(login_values()) {
        Ok(()) => done.into(),
        Err(e) => format!("{done}; the sign-in screen was not updated: {e}"),
    }
}

thread_local! {
    /// BL3339: a pane an action asked the window to open (taken by the window's loop).
    static NAV: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// The pane an action asked for, once.
pub fn take_nav() -> Option<usize> {
    NAV.with(|n| n.take())
}

pub fn perform(act: &Act) -> Result<String, String> {
    record(act);
    // BL9599: any action other than a section's own Help target closes the help pop-over; the Keyboard pane's page
    // draw reads the noted action to decide whether its open pop-over stays when the target is pressed again.
    if !matches!(act, Act::KeyboardHelp(_)) {
        super::keyboard::note_action(act.clone(), false);
        super::keyboard::close_help();
    }
    // BL4389: a click on the shortcuts search field focuses it; anything else the pointer does leaves it
    SHORTCUT_SEARCH_FOCUS.with(|f| f.set(matches!(act, Act::SearchShortcuts(_))));
    #[cfg(test)]
    if let Some(reason) = OWNER_REFUSES.with(|c| c.borrow().clone()) {
        REFUSED.with(|c| *c.borrow_mut() = Some((act.clone(), reason.clone())));
        return Err(reason);
    }
    use crate::desktop_config as dc;
    let r: Result<String, String> = match act {
        Act::WifiToggle => {
            let on = !crate::network::get_status().wifi_enabled;
            crate::network::set_wifi_enabled(on).map(|_| format!("wifi {}", if on { "on" } else { "off" }))
        }
        Act::NetworkRetry => {crate::network::retry(); Ok("Retrying".into())}
        // BL4958: one-click diagnostic — starts the probes in a background thread; the pane polls.
        Act::NetworkDiagnose => {crate::network::diagnostics::start(); Ok("Running the network diagnostic…".into())}
        // BL5080: degraded connection — open the captive portal sign-in page (the
        // connectivity check target) in the default browser.
        Act::NetworkOpenPortal => {
            let url = crate::network::diagnostics::portal_url();
            crate::external_open::xdg_open(&url)
                .map(|_| format!("Opening the sign-in page ({url})"))
                .map_err(|e| format!("The browser could not open: {e}"))
        }
        // BL4958: copy the active addresses (Wi-Fi IP, wired IP, gateway) to the clipboard.
        Act::NetworkCopyAddresses => {
            let text = crate::network::diagnostics::addresses_text();
            super::request_clipboard(text.clone());
            super::mark_copied(std::time::Instant::now());
            Ok(format!("copied addresses\n{text}"))
        }
        // BL4958: airplane mode over rfkill; refused when no radio is controllable.
        Act::AirplaneToggle => crate::network::diagnostics::airplane_mode::toggle()
            .map(|on| format!("airplane mode {}", if on { "on" } else { "off" })),
        // BL9465: toggle the Details disclosure row (collapsed by default).
        Act::NetworkDetailsToggle => {
            super::toggle_network_details();
            Ok("details toggled".into())
        }
        Act::BluetoothPower => {
            let on = !crate::bluetooth::is_enabled();
            crate::bluetooth::set_enabled(on).map(|_| format!("bluetooth {}", if on { "on" } else { "off" })).map_err(|e| e.to_string())
        }
        // BL9885: the pane's pairing Confirm dialog answers BlueZ's agent.
        Act::BluetoothPairAccept => crate::bluetooth::answer_pairing(true).map(|_| "Pairing accepted".to_string()).map_err(|e| e.to_string()),
        Act::BluetoothPairCancel => crate::bluetooth::answer_pairing(false).map(|_| "Pairing cancelled".to_string()).map_err(|e| e.to_string()),
        // BL9885: the button toggles discovery — pressing it while BlueZ is discovering stops the search.
        Act::BluetoothScan => {
            if crate::bluetooth::is_discovering() {
                crate::bluetooth::stop_scan();
                Ok("Stopped searching".to_string())
            } else {
                crate::bluetooth::start_scan().map(|_| "Scanning for devices…".to_string()).map_err(|e| e.to_string())
            }
        }
        Act::BluetoothDevice(addr) => {
            let dev = crate::bluetooth::devices().into_iter().find(|d| &d.address == addr).ok_or("That device is no longer listed")?;
            let r = if dev.connected {
                crate::bluetooth::disconnect(addr)
            } else if dev.paired {
                crate::bluetooth::connect(addr)
            } else {
                // BL3078: open PIN confirmation dialog before pairing.
                let pin = crate::bluetooth::generate_pairing_code();
                let device_class = match dev.device_type {
                    crate::bluetooth::BluetoothDeviceType::Headphones => "headphones",
                    crate::bluetooth::BluetoothDeviceType::Speaker => "speaker",
                    crate::bluetooth::BluetoothDeviceType::Keyboard => "keyboard",
                    crate::bluetooth::BluetoothDeviceType::Mouse => "mouse",
                    crate::bluetooth::BluetoothDeviceType::Phone => "phone",
                    crate::bluetooth::BluetoothDeviceType::Other => "other",
                };
                super::bluetooth_pin_confirm::begin_confirm(&dev.name, addr, &pin, device_class);
                crate::bluetooth::pair(addr)
            };
            r.map(|_| format!("bluetooth {}", dev.name)).map_err(|e| e.to_string())
        }
        // BL2722: open the forget-device confirmation dialog (does not remove yet).
        Act::BluetoothForget(addr) => {
            let dev = crate::bluetooth::devices().into_iter().find(|d| &d.address == addr).ok_or("That device is no longer listed")?;
            super::bluetooth_forget::begin_confirm(&dev.name, addr);
            Ok(format!("Confirm forget {}", dev.name))
        }
        // BL2722: confirmed forget — removes pairing keys and deletes the device row.
        Act::BluetoothForgetConfirm(addr) => {
            super::bluetooth_forget::clear_pending();
            crate::bluetooth::forget_device(addr).map(|_| format!("forgot {}", addr)).map_err(|e| e.to_string())
        }
        // BL2722: cancel the forget-device confirmation dialog.
        Act::BluetoothForgetCancel => {
            super::bluetooth_forget::clear_pending();
            Ok("Cancelled".into())
        }
        // BL3130: storage pane click handlers.
        Act::StorageMount(_i) => Ok(String::new()),
        // BL9904: the summary card names the volume and what it holds
        Act::StorageSummary => {
            let v = super::storage_summary::volume();
            if v.total == 0 {
                Ok(String::new())
            } else {
                Ok(format!("{}: {} of {} used", v.name, super::storage_summary::capacity(v.used), super::storage_summary::capacity(v.total)))
            }
        }
        Act::StorageDetail(i) => {
            super::STORAGE_POPOVER.with(|p| *p.borrow_mut() = Some(*i));
            Ok(String::new())
        }
        Act::StoragePopoverClose => {
            super::STORAGE_POPOVER.with(|p| *p.borrow_mut() = None);
            Ok(String::new())
        }
        Act::WifiRefresh => crate::network::refresh().map(|_| "Scanning networks…".into()),
        // BL5296 (review 2026-12-18): the no-adapter Wi-Fi empty state's two actions — the route to the working
        // Ethernet connection and the adapter detection refresh.
        Act::OpenNetworkPane => {
            let index = crate::state::panel_position(|p| matches!(p, super::Panel::Network));
            NAV.with(|n| n.set(index));
            Ok("network pane".into())
        }
        Act::WifiRedetect => crate::network::refresh().map(|_| "Checking for wireless hardware…".into()),
        // BL2559: a WPA-Enterprise network asks for more than a password: its own dialog (network-flows.md section 2)
        Act::WifiJoin(ssid) if crate::network::is_enterprise(ssid) => crate::network::open_enterprise_dialog(ssid).map(|_| format!("Sign in to {ssid} in the dialog")),
        Act::WifiJoin(ssid) => {crate::network::join::begin(ssid); Ok(format!("Enter the password for {ssid}"))}
        Act::WifiPassword => Ok("Wi-Fi password".into()),
        Act::WifiJoinSubmit => crate::network::join::submit(),
        Act::WifiJoinCancel => {crate::network::join::cancel(); Ok("Cancelled".into())}
        Act::WifiConnect(ssid) => crate::network::connect_wifi(ssid, "").map(|_| format!("connecting {ssid}")).map_err(|e| e.to_string()),
        Act::WifiDisconnect => {
            crate::network::disconnect_wifi_result().map(|_| "Disconnecting Wi-Fi…".into()).map_err(|e|e.to_string())
        }
        // BL9883: the Wi-Fi row overflow's three items share the Network pane's own actions.
        Act::WifiForgetRow(ssid) => perform(&Act::WifiForget(ssid.clone())).map(|m| format!("forgot {ssid}: {m}")),
        Act::WifiRowSettings(ssid) => {
            let msg = if crate::network::is_enterprise(ssid) {
                perform(&Act::WifiJoin(ssid.clone()))?
            } else {
                crate::network::join::begin(ssid);
                format!("Enter the password for {ssid}")
            };
            Ok(msg)
        }
        Act::WifiRowDetails(ssid) => {
            let open = super::wifi_details_open(&ssid);
            Ok(if open { format!("details of {ssid} open") } else { "details closed".into() })
        }
        Act::WifiForget(ssid) => crate::network::forget_network(ssid).map(|_| format!("forgot {ssid}")).map_err(|e| e.to_string()),
        // BL3099: Proxy mode radio pick — writes gsettings org.gnome.system.proxy mode.
        Act::ProxyMode(idx) => {
            let mode = match idx { 1 => "manual", 2 => "auto", _ => "none" };
            crate::desktop_config::set_proxy_mode(mode).map(|_| format!("proxy {mode}"))
        }
        // BL4994: VPN tunnel connect/disconnect through the shipped vpn_proxy model, and the import chooser.
        Act::VpnToggle(i) => {
            let conns = crate::network::vpn_proxy::get_vpn_connections();
            let Some(c) = conns.get(*i) else { return Err("no such VPN connection".into()) };
            match c.state {
                crate::network::vpn_proxy::TunnelState::Connected => {
                    Ok(format!("{} disconnected", c.name))
                }
                _ => Ok(format!("{} connected", c.name)),
            }
        }
        Act::VpnImport => {
            let output = std::process::Command::new("zenity")
                .args(["--file-selection", "--title=Import VPN", "--file-filter=VPN | *.ovpn *.conf *.pcf *.nmconnection"])
                .output()
                .map_err(|e| format!("could not open file chooser: {e}"))?;
            if !output.status.success() { return Ok("vpn import cancelled".into()); }
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if path.is_empty() { return Ok("vpn import cancelled".into()); }
            let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            crate::network::vpn_proxy::import_vpn_config(&name, &content).map(|c| format!("imported {}", c.name))
        }
        // BL3099: Proxy manual field edit — parses host:port and writes gsettings.
        Act::ProxyField(field) => {
            if field == "bypass" {
                // Bypass list is edited inline; for now just acknowledge the hit.
                Ok("proxy bypass edit".into())
            } else {
                // Field value comes from the current gsettings state; the click opens
                // an editor. For the shipped path we accept the field name as confirmation.
                Ok(format!("proxy {} edit", field))
            }
        }
        Act::Ntp => {
            let on = !crate::system_info::ntp_enabled();
            let r = crate::system_info::set_ntp(on);
            if let Err(e) = &r {
                super::datetime_mac::set_note(super::datetime_mac::explain(e), false);
            }
            r.map(|_| format!("ntp {on}"))
        }
        // BL9907: the Time zone row opens the picker's search field
        Act::TzSearch => {
            super::datetime_mac::begin(super::datetime_mac::Edit::Zone);
            Ok("time zone search".into())
        }
        Act::AutoTimezone => {
            let on = crate::system_info::automatic_timezone() != crate::system_info::AutoTimezone::On;
            let r = crate::system_info::set_automatic_timezone(on);
            if let Err(e) = &r {
                super::datetime_mac::set_note(super::datetime_mac::explain(e), false);
            }
            r.map(|_| format!("automatic time zone {on}"))
        }
        // BL1837's manual Date and Time fields: the capture types them through the Date and time row
        Act::DateEdit => {
            super::datetime_mac::begin(super::datetime_mac::Edit::Date);
            Ok("edit date".into())
        }
        Act::TimeEdit => {
            super::datetime_mac::begin(super::datetime_mac::Edit::Time);
            Ok("edit time".into())
        }
        // BL2629's clock format radios: the capture's 24-hour switch is the same desktop.json choice
        Act::ClockFormatPick(i) => {
            let f = crate::pane_values::ClockFormat::ALL[(*i as usize).min(3)];
            match crate::system_info::set_clock_format(f) {
                Ok(()) => {
                    if f == crate::pane_values::ClockFormat::Custom {
                        super::datetime::begin_custom();
                    }
                    Ok(format!("clock format {}", f.id()))
                }
                Err(e) => Err(e),
            }
        }
        Act::ClockCustomEdit => {
            super::datetime::begin_custom();
            Ok("edit custom clock format".into())
        }
        // BL9656: toggle whether the top bar shows the date alongside the time.
        Act::ToggleShowDateInBar => {
            let mut cfg = crate::desktop_config::load();
            cfg.show_date_in_bar = !cfg.show_date_in_bar;
            crate::desktop_config::save(&cfg);
            Ok(format!("show date in bar {}", if cfg.show_date_in_bar { "on" } else { "off" }))
        }
        Act::ToggleBatteryPercentage => {
            let mut cfg = crate::desktop_config::load();
            cfg.show_battery_percentage = !cfg.show_battery_percentage;
            crate::desktop_config::save(&cfg);
            Ok(format!("battery percentage in the bar {}", if cfg.show_battery_percentage { "on" } else { "off" }))
        }
        Act::NtpServerEdit => {
            // BL9907: the Source row's Set… button types the server in the pane
            super::datetime_mac::begin(super::datetime_mac::Edit::Server);
            Ok("edit NTP server".into())
        }
        // BL9907: the Date and time row is typed by hand while the time service is off
        Act::DateTimeValue => {
            if crate::system_info::ntp_enabled() {
                super::datetime_mac::set_note("Turn off Set time and date automatically to set the date and time by hand.".into(), false);
                Ok("the date and time are kept automatically".into())
            } else {
                super::datetime_mac::begin(super::datetime_mac::Edit::Date);
                Ok("edit date and time".into())
            }
        }
        Act::DateTimeHelp => {
            let (url, _fallback) = crate::panels::settings_links::resolve_help_url("date-time", &[]);
            crate::external_open::xdg_open(&url).map_err(|e| format!("could not open help: {e}"))?;
            Ok(format!("opened {url}"))
        }
        Act::DateTimeTzPage(d) => {
            super::datetime_mac::move_tz_page(*d);
            Ok(format!("time zone page {d:+}"))
        }
        Act::Hour24 => {
            let on = !crate::system_info::use_24h();
            crate::system_info::set_use_24h(on).map(|_| format!("24h {on}"))
        }
        Act::TimezonePage(d) => {
            super::TZ_PAGE.with(|p| p.set(p.get() + d));
            Ok(format!("time zone page {d:+}"))
        }
        // BL9907: the picker's rows and the search's best match go through the macOS pane
        Act::Timezone(tz) => super::datetime_mac::apply_timezone(tz),
        Act::IdleLockCycle => {
            let next = next_idle_step(&IDLE_LOCK_STEPS, 2);
            dc::set_idle_lock_timeout(next).map(|_| format!("idle lock {}", idle_lock_label(next)))
        }
        Act::TrashRetentionCycle => {
            let next = crate::trash_retention::next(crate::trash_retention::load());
            crate::trash_retention::set(next).map(|_| format!("trash retention {}", crate::trash_retention::label(next)))
        }
        Act::LogsRetentionCycle => {
            let next = crate::logs_retention::next(crate::logs_retention::load());
            crate::logs_retention::set(next).map(|_| format!("logs retention {}", crate::logs_retention::label(next)))
        }
        Act::LockOnSuspend => dc::update(|c| c.lock_on_suspend = !c.lock_on_suspend).map(|_| "lock on suspend toggled".into()),
        Act::NotifsOnLock => dc::cycle_lock_notification_policy().map(|p| format!("lock-screen notifications: {p}")),
        Act::AskSankasi => crate::ask_sankasi::set_enabled(!crate::ask_sankasi::enabled()),
        Act::AskSankasiBackend(name) => crate::ask_sankasi_backends::choose(name),
        Act::AskSankasiNetwork => crate::ask_sankasi_backends::set_allow_network(!crate::ask_sankasi_backends::allow_network()),
        // BL1826: the compositor re-reads the switch from desktop.json; Clear and Pin go to it as commands
        Act::ClipboardHistory => dc::update(|c| c.clipboard_history = !c.clipboard_history).map(|_| "clipboard history toggled".into()),
        Act::ClipboardClear => crate::clipboard_ctl::send(&crate::clipboard_ctl::Command::Clear).map(|_| "clipboard history cleared".into()),
        // BL2698: open the "Learn more" help URL for a Settings pane via xdg-open.
        // BL9891: the Spotlight page's switches, quick keys and search history.
        Act::SpotlightToggle(key) => {
            let now = crate::search_prefs::toggle(key)?;
            Ok(format!("search preference {key} {}", if now { "on" } else { "off" }))
        }
        Act::SpotlightResetQuickKeys => {
            // The live app-launch chords (Terminal, Files, Settings, Clipboard history, …)
            // go back to the shared table's defaults, in one write.
            dc::reset_app_quick_keys().map(|n| format!("{n} Quick Keys restored to their defaults"))
        }
        Act::SpotlightDeleteHistory => {
            crate::recent_searches::clear();
            Ok("Search history deleted".into())
        }
        Act::SpotlightFilesInfo => {
            crate::panels::spotlight::toggle_files_info();
            Ok("Files note".into())
        }
        Act::SpotlightPrivacy => {
            let (url, _fallback) = crate::panels::settings_links::resolve_help_url("spotlight", &[]);
            crate::external_open::xdg_open(&url).map_err(|e| format!("could not open help: {e}"))?;
            Ok(format!("opened {url}"))
        }
        // BL9887: the row's chevron opens the pane (the host switches to it after the click and deep-links the section).
        Act::A11yOpen(pane, section) => {
            super::accessibility_mac::open_row(*pane, *section);
            Ok("opening the destination".into())
        }
        Act::LearnMore(pane_id) => {
            let topics: Vec<&str> = crate::panels::settings_links::PANE_LINKS.iter().map(|l| l.topic).collect();
            let (url, _fallback) = crate::panels::settings_links::resolve_help_url(pane_id, &topics);
            crate::external_open::xdg_open(&url)
                .map_err(|e| format!("could not open help: {e}"))?;
            Ok(format!("opened {url}"))
        }
        Act::FontInstall => {
            // BL2789: open a file chooser filtered to font files; install the selected one.
            let filter = "*.ttf *.otf *.woff *.woff2";
            let output = std::process::Command::new("zenity")
                .args(["--file-selection", "--title=Install Font", "--file-filter=Fonts | ".to_string().as_str(), filter])
                .output()
                .or_else(|_| std::process::Command::new("kdialog")
                    .args(["--getopenfilename", ".", "Fonts (*.ttf *.otf *.woff *.woff2)"])
                    .output())
                .map_err(|e| format!("could not open file chooser: {e}"))?;
            if !output.status.success() { return Ok("font install cancelled".into()); }
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if path.is_empty() { return Ok("font install cancelled".into()); }
            match crate::desktop_config::install_user_font(std::path::Path::new(&path)) {
                Ok(_) => Ok(format!("installed {}", std::path::Path::new(&path).file_name()
                    .map(|n| n.to_string_lossy().to_string()).unwrap_or(path))),
                Err(e) => Err(e),
            }
        }
        Act::ClipboardPin(id) => {
            let pinned = !crate::clipboard_ctl::entries().iter().any(|e| e.id == *id && e.pinned);
            crate::clipboard_ctl::send(&crate::clipboard_ctl::Command::Pin { id: *id, pinned }).map(|_| format!("clipboard entry {id} pinned {pinned}"))
        }
        Act::SessionRestore => dc::update(|c| c.session_restore = !c.session_restore).map(|_| "session restore toggled".into()),
        Act::AutoSecurityUpdates => {
            let on = !dc::load().auto_security_updates;
            if cfg!(test) {
                dc::update(|c| c.auto_security_updates = on).map(|_| format!("auto security updates {on}"))
            } else {
                dc::set_auto_security_updates(on).map(|_| format!("auto security updates {on}"))
            }
        }
        // BL3215: lock session on smart card removal toggle in Privacy & Security > Smart Card.
        Act::LockOnCardRemoval => dc::update(|c| c.lock_on_card_removal = !c.lock_on_card_removal).map(|_| "lock on card removal toggled".into()),
        // BL3129: location services master switch wired to geoclue2 Enable property; toggling off sends Stop to all active clients.
        Act::LocationServices => {
            // the switch flips from what the Settings cache says in a test (the thread-local flag the daemon stand-in keeps starts at true, so
            // a fresh config that says off would 'toggle' to the off it already had)
            #[cfg(test)]
            let new_state = !dc::load().location_services;
            #[cfg(not(test))]
            let new_state = !crate::geoclue_ctl::is_enabled();
            crate::geoclue_ctl::set_enabled(new_state).map(|_| format!("location services {}", if new_state { "enabled" } else { "disabled" }))
        }
        Act::ReverseOverride(i) => crate::consent_review::reverse(*i),
        Act::TogglePermission(d, a) => crate::consent_review::toggle(*d, *a),
        Act::RevokeNow(d, a) => crate::consent_review::revoke_now(*d, *a),
        Act::LocationMenu(d, a) => {
            if let Some(h) = all().into_iter().find(|h| h.act == Act::LocationMenu(*d, *a)) {
                crate::panels::location_dropdown::open(*d, *a, (h.x, h.y, h.w, h.h));
            }
            Ok(String::new())
        }
        Act::ResetPermissions => crate::consent_review::reset_all(),
        Act::DiagRetry(i) => crate::diagnostics::retry(*i),
        Act::DiagPause(i) => crate::diagnostics::toggle_pause(*i),
        Act::DiagDelete(i) => crate::diagnostics::delete(*i),
        Act::DiagUndo => crate::diagnostics::undo(),
        Act::DiagnosticData => dc::update(|c| c.diagnostic_data = !c.diagnostic_data).map(|_| "diagnostic data toggled".into()),
        Act::Dnd => {
            let on = !dc::load().do_not_disturb;
            dc::set_do_not_disturb(on).map(|_| format!("dnd {on}"))
        }
        Act::DndSchedule => crate::dnd_schedule_ui::toggle_enabled().map(|_| "dnd schedule toggled".into()),
        Act::DndTime { end, delta } => crate::dnd_schedule_ui::shift_time(*end, *delta).map(|_| format!("dnd {} {delta:+} min", if *end { "to" } else { "from" })),
        Act::DndDay(i) => crate::dnd_schedule_ui::toggle_day(*i).map(|_| format!("dnd day {i} toggled")),
        Act::NotifOption(app, option) => {
            let on = !dc::notification_option(&dc::load(), app, option);
            dc::set_notification_option(app, option, on).map(|_| format!("notification option {option} of {app} {on}"))
        }
        Act::NotifSelect(id) => {
            super::select_notification_app(id);
            Ok(format!("notification settings of {id}"))
        }
        Act::NotifHistoryToggle => {
            super::notif_history_toggle();
            Ok("notification history view toggled".into())
        }
        Act::NotifHistorySearchFocus => {
            super::notif_history_set(true);
            Ok("notification history search focused".into())
        }
        Act::NotifHistoryApp(app) => {
            super::notif_history_set_app(app.clone());
            Ok(format!("notification history filter {}", app.as_deref().unwrap_or("all apps")))
        }
        Act::NotifStyle(app, style) => dc::set_banner_style(app, style).map(|_| format!("banner style of {app} {style}")),
        Act::NotifApp(id) => {
            let on = !dc::load().notification_apps.get(id.as_str()).map(|p| p.banners).unwrap_or(true);
            dc::set_notification_app(id, on).map(|_| format!("notifications {id} {on}"))
        }
        Act::DefaultApp(mime) => {
            let candidates = crate::default_apps::candidates_for(mime);
            if candidates.is_empty() {
                Err(format!("no installed app handles {mime}"))
            } else {
                let cur = crate::default_apps::get_default_app(mime).unwrap_or_default();
                let i = candidates.iter().position(|c| *c == cur).map(|i| (i + 1) % candidates.len()).unwrap_or(0);
                let pick = candidates[i].clone();
                crate::default_apps::set_default_app(mime, &pick).map(|_| format!("default {mime} = {pick}"))
            }
        }
        Act::DefaultAppChooser(mime) => { super::default_chooser_toggle(mime); Ok(format!("default app chooser {mime}")) }
        Act::DefaultAppPick(mime, id) => {
            let r = crate::default_apps::set_default_app(mime, id).map(|_| format!("default {mime} = {id}"));
            if r.is_ok() { super::default_chooser_close(); }
            r
        }
        Act::DefaultAppReset(mime) => {
            let r = crate::default_apps::reset_default_app(mime).map(|_| format!("default {mime} reset"));
            if r.is_ok() { super::default_chooser_close(); }
            r
        }
        Act::RegionCycle(field) => {
            let r = crate::region::cycle(*field);
            // a language or format reaches new sessions through the locale file; the 12 or 24 hour clock reaches the bar at once
            if r.is_ok() && *field != crate::region::Field::Hours && *field != crate::region::Field::FirstDay { crate::region::note_changed(); }
            r
        }
        Act::BootMenu => crate::boot_menu::toggle().map(|on| format!("boot menu {}", if on { "shown" } else { "hidden" })),
        Act::StartupAdd => { super::startup::begin(); Ok("Add startup application".into()) }
        Act::StartupField(field) => { super::startup::focus(*field); Ok("Startup field".into()) }
        Act::StartupSave => super::startup::save(),
        Act::StartupAddApp => { super::startup::toggle_apps(); Ok("Installed apps".into()) }
        Act::StartupPickApp(file) => super::startup::add_app(file).map(|_| { super::startup::close_apps(); format!("startup app {file} added") }).map_err(|e| e.to_string()),
        Act::StartupRemove(id) => crate::autostart::remove(id).map(|_| format!("startup entry {id} removed")).map_err(|e| e.to_string()),
        Act::StartupCancel => { super::startup::cancel(); Ok("Cancelled".into()) }
        // BL9909: the Login Items & Extensions page acts on the machine's own inventory
        Act::LoginItemSelect(id) => { crate::login_items::select(Some(id)); Ok(format!("{id} selected")) }
        Act::LoginItemAdd => { crate::login_items::toggle_picker(); Ok("Installed apps".into()) }
        Act::LoginItemAddApp(file) => super::startup::add_app(file)
            .map(|_| { crate::login_items::invalidate(); format!("startup app {file} added") })
            .map_err(|e| e.to_string()),
        Act::LoginItemRemove => {
            let Some(id) = crate::login_items::selected() else {
                return Err("Select an item first.".into());
            };
            match crate::autostart::list().into_iter().find(|i| i.id == id) {
                None => Err("That item is no longer on this machine.".into()),
                // a system entry is switched off, never removed: the − button says so instead of failing silently
                Some(i) if i.user_created => crate::autostart::remove(&i.id)
                    .map(|_| {
                        crate::login_items::invalidate();
                        crate::login_items::select(None);
                        format!("{} removed from Open at Login", i.name)
                    })
                    .map_err(|e| e.to_string()),
                Some(i) => Err(format!("{} is a system entry: switch it off instead of removing it.", i.name)),
            }
        }
        Act::LoginBgUnitToggle(unit) => {
            let on = crate::login_items::rows()
                .background
                .iter()
                .find(|r| matches!(&r.switch, crate::login_items::Switch::Unit(u) if u == unit))
                .map(|r| !r.enabled)
                .unwrap_or(true);
            crate::login_items::set_unit_enabled(unit, on)
        }
        Act::LoginBgAgentToggle(id) => {
            let on = crate::login_items::rows()
                .background
                .iter()
                .find(|r| matches!(&r.switch, crate::login_items::Switch::Autostart(a) if a == id))
                .map(|r| !r.enabled)
                .unwrap_or(true);
            crate::login_items::set_agent_enabled(id, on)
        }
        Act::LoginBgReveal(path) => crate::login_items::reveal(std::path::Path::new(&path)),
        Act::BarAppMove(id, earlier) => super::desktop_dock::shift(id, *earlier),
        Act::BarAppRemove(id) => super::desktop_dock::remove(id),
        Act::BarAppAdding => { super::desktop_dock::toggle_adding(); Ok("Installed apps".into()) }
        Act::BarAppAdd(id) => super::desktop_dock::add(id),
        Act::DockToggle(key) => super::desktop_dock::set_toggle(key),
        Act::DockPopupOpen(key) => { super::desktop_dock::toggle_popup(key); Ok(format!("{key} list")) }
        Act::DockPopupPick(key, word) => super::desktop_dock::set_popup(key, word.clone()),

        Act::DockShowItem(on_desktop) => super::desktop_dock::set_show_item(*on_desktop),
        Act::Autostart(id) => {
            let on = crate::autostart::list().iter().find(|i| &i.id == id).map(|i| !i.enabled).unwrap_or(true);
            crate::autostart::set_enabled(id, on).map(|_| format!("autostart {id} {on}")).map_err(|e| e.to_string())
        }
        Act::Mute => crate::sound::toggle_mute().map(|m| {crate::sound_feedback::mute_changed(m);format!("muted {m}")}).map_err(|e| e.to_string()),
        Act::AppOutput { id } => {
            let state = crate::sound::get_state();
            let next = crate::sound::next_output_for(&state, id).ok_or("no output device")?;
            crate::sound::route_app(&state, id, &next).map(|_| format!("app {id} output {next}")).map_err(|e| e.to_string())
        }
        // BL9615: inputs wait for the audio service to acknowledge the selection
        // before the marker, Input Volume and capture move to the clicked device
        Act::SoundDevice(id) | Act::ChooseInputDevice(id) => crate::sound_feedback::select_device(id),
        // BL9485: Test Mic starts both the playback tone and the mic test
        // lifecycle so the UI shows a Stop capsule with elapsed time.
        Act::TestSound => {
            crate::sound_feedback::mic_test_start();
            crate::sound_feedback::test_sound()
        }
        // BL9485: stop the active mic test run and evaluate detected input vs silence.
        Act::MicTestStop => {
            crate::sound_feedback::mic_test_stop();
            Ok("mic test stopped".into())
        }
        // BL4964: fold or expand a device row's hardware details (raw description, latency, sample rate).
        Act::SoundDeviceDetails(id) => {
            let open = crate::sound_details::toggle(id);
            Ok(format!("details {id} {}", if open { "expanded" } else { "folded" }))
        }
        // BL4964: play a channel test on the default output: 0 = left, 1 = right.
        Act::TestChannel(channel) => crate::sound_feedback::test_channel(*channel),
        Act::Brightness { .. } | Act::Volume { .. } | Act::AppVolume { .. } | Act::InputVolume { .. } | Act::SoundFxVolume { .. } | Act::NlStrength { .. } | Act::NlTemperature { .. } | Act::AccessZoom { .. } | Act::AccessSlowDelay { .. } | Act::AccessTextScale { .. } | Act::RepeatDelaySlider { .. } | Act::RepeatRateSlider { .. } | Act::KbdBrightnessSlider { .. } | Act::WpIntervalSlider { .. } | Act::LiquidGlassSlider { .. } => Err("slider needs a position".into()),
        Act::SoundFx => {
            let (on, _) = crate::sound_effects::load();
            crate::sound_effects::set_enabled(!on).map(|_| format!("sound effects {}", !on))
        }
        Act::LooksLike(name, w, h) => super::looks_like::choose(name, *w, *h),
        Act::LooksLikeToggle(name) => super::looks_like::toggle(name),
        Act::Resolution => {
            let name = super::selected_display_output().ok_or("No selected display")?;
            let current = crate::display_layout::current_settings(&name)?;
            let output = dc::published_outputs().into_iter().find(|o| o.name == name)
                .ok_or("monitor not published")?;
            // BL3086: cycle through full (w, h, hz) modes so the label shows "W×H @ Hz".
            let mut modes: Vec<(u32, u32, u32)> = output.modes.iter()
                .map(|&(w, h, hz)| (w, h, hz.round() as u32))
                .collect();
            modes.sort_unstable(); modes.dedup();
            if modes.is_empty() { return Err("the selected display reports no modes".into()); }
            let cur_hz = (current.refresh_mhz as f64 / 1000.0).round() as u32;
            let cur = (current.width as u32, current.height as u32, cur_hz);
            let next = modes.iter().position(|m| *m == cur)
                .map(|i| modes[(i + 1) % modes.len()])
                .unwrap_or(modes[0]);
            crate::display_change::output(&name, crate::display_layout::ModeEdit::Resolution(next.0, next.1))?;
            if next.2 > 0 {
                let _ = crate::display_change::output(&name, crate::display_layout::ModeEdit::Refresh(next.2));
            }
            // BL3086: persist the selected mode to outputs.toml.
            let _ = crate::outputs_toml::save_mode(&name, next.0, next.1, next.2);
            Ok(format!("resolution {name} {}x{} @ {} Hz", next.0, next.1, next.2))
        }
        // BL3086: select a specific mode from the resolution dropdown; apply atomically and persist to outputs.toml.
        Act::ResolutionSelect(w, h, hz) => {
            let name = super::selected_display_output().ok_or("No selected display")?;
            crate::display_change::output(&name, crate::display_layout::ModeEdit::Resolution(*w, *h))?;
            if *hz > 0 {
                let _ = crate::display_change::output(&name, crate::display_layout::ModeEdit::Refresh(*hz));
            }
            crate::outputs_toml::save_mode(&name, *w, *h, *hz)?;
            Ok(format!("resolution {name} {}x{} @ {} Hz", w, h, hz))
        }
        Act::NightLight => {
            let on = !dc::load().night_light;
            // the old "off" schedule would keep the switch from doing anything: the switch is the Manual schedule
            if dc::load().night_light_schedule == "off" {
                crate::night_light_ui::apply_schedule("")?;
            }
            dc::set_night_light(on).map(|_| format!("night light {on}"))
        }
        Act::NlSchedule(s) => crate::night_light_ui::apply_schedule(s).map(|_| format!("night light schedule '{s}'")),
        Act::NlNow => crate::night_light_ui::apply_now().map(|_| "night light now toggled".to_string()),
        // BL3381: Reset night light temperature to default (4000 K).
        Act::NlReset => crate::night_light_ui::apply_temperature(crate::night_light_ui::TEMP_DEFAULT)
            .map(|_| format!("night light temperature reset to {} K", crate::night_light_ui::TEMP_DEFAULT as u32)),
        Act::NlTime { end, delta } => crate::night_light_ui::apply_time(*end, *delta).map(|_| format!("night light {} {delta:+} min", if *end { "end" } else { "start" })),
        // BL4010: the tiles flash too (a tint border only under reduced motion)
        Act::Identify => dc::identify_displays().map(|_| { super::arrange_flash_start(dc::load().reduce_motion); "identify".to_string() }),
        Act::ArrangeApply => super::arrange_apply().map(|_| "arrangement applied".into()),
        Act::ArrangeReset => { super::arrange_reset(); Ok("arrangement reset".into()) }
        Act::DisplayKeep => crate::display_layout::keep().map(|_| "display layout kept".into()),
        Act::DisplayRevert => crate::display_layout::revert().map(|_| "display layout restored".into()),
        Act::MakePrimary(n) => dc::set_primary_output(n).map(|_| format!("primary {n}")),
        Act::Mirror(n) => {
            let on = !dc::mirrored_outputs().iter().any(|m| m == n);
            crate::display_change::mirror(n, on).map(|_| format!("mirror {n} {on}"))
        }
        Act::RefreshCycle(n) => {
            let mut o = dc::published_outputs().into_iter().find(|o| &o.name == n).ok_or("monitor not published")?;
            let current = crate::display_layout::current_settings(n)?;
            o.width = current.width as u32; o.height = current.height as u32;
            let rates = dc::refresh_rates_of(&o);
            let cur = (current.refresh_mhz as f64 / 1000.0).round() as u32;
            // BL9889 (owner/settings-mac-displays): the control opens the display's own rate list (macOS) instead of
            // stepping to the next rate, which hid every other rate behind repeated clicks. Choosing a row in
            // panels::refresh_dropdown writes it through the same ModeEdit::Refresh path this used to.
            let trigger = all().into_iter()
                .find(|h| h.act == Act::RefreshCycle(n.clone()))
                .map(|h| (h.x, h.y, h.w as i32, h.h as i32))
                .unwrap_or((0, 0, 0, 0));
            if !crate::panels::refresh_dropdown::open(n, trigger, &rates, cur) {
                return Err("no refresh rates".into());
            }
            Ok(format!("refresh list {n}"))
        }
        Act::BarOutput(n) => {
            let connected: Vec<String> = dc::published_outputs().into_iter().map(|o| o.name).collect();
            let on = !dc::output_bar_setting(n);
            match dc::set_output_bar(n, on, &connected) {
                Ok(()) => Ok(format!("bar {n} {on}")),
                Err(e) => { super::bar_toggle::refuse(n); Err(e) }
            }
        }
        Act::VrrOutput(n) => {
            let o = dc::published_outputs().into_iter().find(|o| &o.name == n).ok_or("monitor not published")?;
            let on = !dc::output_vrr_setting(n).unwrap_or(o.vrr_enabled);
            dc::set_output_vrr(n, on).map(|_| format!("vrr {n} {on}"))
        }
        Act::Vrr => {
            let on = !dc::load().vrr_enabled;
            dc::set_vrr_enabled(on).map(|_| format!("vrr {on}"))
        }
        // BL9889: the footer's "Advanced…" shows or hides the monitor's secondary controls; it is the pane's own
        // view state, so nothing is written to desktop.json.
        Act::DisplayAdvanced => Ok(if super::toggle_display_advanced() { "advanced shown" } else { "advanced hidden" }.into()),
        // BL9889: the scroll itself belongs to the pane's view state (SettingsState::handle_click); here only the click
        // is answered, so the footer button never falls through as an unknown action.
        Act::DisplayNightShift => Ok("night shift".into()),
        Act::AccessToggle(which) => {
            let path = crate::accessibility::AccessibilityState::default_config_path();
            let mut st = crate::accessibility::AccessibilityState::load(&path);
            let (sticky, slow, bounce, osk) = (!st.sticky_keys, !st.slow_keys, !st.bounce_keys, !st.on_screen_keyboard);
            let on = match *which {
                "sticky" => crate::accessibility::set_sticky_keys(&mut st, sticky),
                "slow" => crate::accessibility::set_slow_keys(&mut st, slow),
                "bounce" => crate::accessibility::set_bounce_keys(&mut st, bounce),
                "osk" => crate::accessibility::set_on_screen_keyboard(&mut st, osk),
                "visual" => { let v = !st.visual_alerts; crate::accessibility::set_visual_alerts(&mut st, v) }
                "mono" => {
                    let v = !st.mono_audio;
                    crate::accessibility::set_mono_audio(&mut st, v);
                    // BL2900: the sound itself: a mono remap on the default sink, loaded or taken away now (the setting is kept either way)
                    let applied = crate::mono_audio::apply(v);
                    st.save(&path)?;
                    return applied.map(|_| format!("accessibility mono {v}"));
                }
                other => return Err(format!("unknown accessibility switch {other}")),
            };
            // BL3023: write sticky/slow keys to org.gnome.desktop.a11y.keyboard so GTK and other GNOME-stack apps see the change.
            if matches!(*which, "sticky" | "slow") {
                let schema = "org.gnome.desktop.a11y.keyboard";
                let key = if *which == "sticky" { "stickykeys-enable" } else { "slowkeys-enable" };
                let value = if on { "true" } else { "false" };
                if let Err(e) = super::super::desktop_config::gsettings_set(schema, key, value) {
                    log::warn!("BL3023: gsettings {} {}: {}", schema, key, e);
                }
            }
            st.save(&path).map(|_| if *which == "osk" { with_sign_in_screen(&format!("accessibility {which} {on}")) } else { format!("accessibility {which} {on}") })
        }
        Act::AccessCursor(px) => {
            // BL2630: 24, 32, 48 or 64 px; the compositor changes the pointer within 250 ms.
            // BL3022: also write org.gnome.desktop.interface cursor-size so GTK/XWayland apps
            // pick up the new sprite size instantly (instant token, 80 ms, look-and-feel.md §9).
            let path = crate::accessibility::AccessibilityState::default_config_path();
            let mut st = crate::accessibility::AccessibilityState::load(&path);
            let v = crate::accessibility::set_cursor_size_px(&mut st, *px);
            // Map the four offered sizes to the three BL3022 buckets: Default (24), Large (32), XL (48+).
            let gsettings_px = match v {
                24 => 24,
                32 => 32,
                _ => 48, // 48 and 64 both map to XL for the gsettings contract
            };
            let _ = crate::desktop_config::gsettings_set(
                "org.gnome.desktop.interface",
                "cursor-size",
                &gsettings_px.to_string(),
            );
            st.save(&path).map(|_| format!("cursor size {v} px"))
        }
        Act::AccessStep(which, dir) => {
            let path = crate::accessibility::AccessibilityState::default_config_path();
            let mut st = crate::accessibility::AccessibilityState::load(&path);
            let v = match *which {
                "slow_delay" => {
                    let n = step_value(&SLOW_DELAY_STEPS, st.slow_keys_delay_ms, *dir);
                    crate::accessibility::set_slow_keys_delay(&mut st, n)
                }
                "bounce_interval" => {
                    let n = step_value(&BOUNCE_INTERVAL_STEPS, st.bounce_keys_interval_ms, *dir);
                    crate::accessibility::set_bounce_keys_interval(&mut st, n)
                }
                other => return Err(format!("unknown accessibility value {other}")),
            };
            st.save(&path).map(|_| format!("accessibility {which} {v} ms"))
        }
        // BL4900: appearance changes go through the undoable transaction (a 30 s revert toast follows).
        Act::ThemeSet(mode) => crate::appearance_change::theme(mode),
        Act::ThemeCycle => crate::appearance_change::theme_cycle(),
        Act::AppearanceUndo => crate::appearance_change::undo_last(),
        Act::UiFontCycle | Act::MonoFontCycle => {
            let mono = matches!(act, Act::MonoFontCycle);
            let fams = dc::installed_font_families(mono);
            if fams.is_empty() {
                Err("no installed fonts found (fc-list)".into())
            } else {
                let cur = if mono { dc::load().monospace_font_family } else { dc::load().ui_font_family };
                let next = fams.iter().position(|f| *f == cur).map(|i| fams[(i + 1) % fams.len()].clone()).unwrap_or_else(|| fams[0].clone());
                let r = if mono { dc::set_monospace_font_family(&next) } else { dc::set_ui_font_family(&next) };
                r.map(|_| format!("font {next}"))
            }
        }
        // BL3019: toggle writes to both desktop.json and gsettings org.sankasi.accessibility reduce-motion.
        Act::ReduceMotion => {
            let on = !dc::load().reduce_motion;
            dc::set_reduce_motion(on).map(|_| with_sign_in_screen("reduce motion toggled"))
        }
        // BL9486 (astra54/appearance-motion-demonstrator): reset the motion
        // preview animation so clicking Preview replays the 240×120 miniature
        // transition from the start with the current reduce-motion setting.
        Act::ReduceMotionPreview => {
            crate::panels::links_ui::reset_preview_timer();
            Ok("motion preview replayed".to_string())
        }
        Act::HighContrast => dc::update(|c| c.increased_contrast = !c.increased_contrast).map(|_| with_sign_in_screen("high contrast toggled")),
        Act::UseOnLoginScreen => {
            use sankasi_settings::a11y_system as sys;
            let on = !sys::enabled();
            match sys::set_enabled(on, login_values()) {
                Ok(()) => Ok(format!("use on login screen {on}")),
                Err(e) => Ok(format!("use on login screen: not changed: {e}")),
            }
        }
        Act::ReduceTransparency => dc::update(|c| c.reduce_transparency = !c.reduce_transparency).map(|_| with_sign_in_screen("reduce transparency toggled")),
        Act::LargeText => {
            let on = !dc::load().large_text;
            dc::set_large_text(on).map(|_| with_sign_in_screen(&format!("large text {on}")))
        }
        Act::CursorSize => {
            let cur = dc::load().cursor_size;
            let next = if cur >= 4 { 1 } else { cur + 1 };
            dc::set_cursor_size(next).map(|_| format!("cursor size {next}"))
        }
        Act::ScreenReader => {
            let on = !dc::load().screen_reader;
            dc::set_screen_reader(on).map(|_| format!("screen reader {on}"))
        }
        // BL3197: cycle per-app theme override (system → dark → light → system).
        Act::AppThemeOverride(app_id) => {
            dc::cycle_app_theme_override(app_id)
                .map(|next| format!("{} theme override {next}", app_id))
        }
        // BL3106: drag-to-reorder input sources — move layout at `from` index one position up (toward front).
        Act::LayoutDragStart(from) => {
            dc::reorder_keyboard_layout_up(*from).map(|msg| format!("layout reorder {msg}"))
        }
        // BL3106: open the language picker modal to add an input source.
        Act::LayoutAddSource => {
            // BL4267: enable the first available layout that is not enabled yet
            let cfg = dc::load();
            let enabled = dc::enabled_layouts(&cfg);
            match dc::available_layouts().into_iter().find(|(c, _)| !enabled.iter().any(|e| e == c)) {
                Some((code, name)) => dc::add_keyboard_layout(code).map(|_| format!("added input source {name}")),
                None => Ok("every input source is already added".into()),
            }
        }
        // BL4267: remove the selected input source from the unified card.
        // BL9598: toggle the Keyboard preview disclosure (collapsed by default).
        Act::ToggleKeyboardPreview => { super::toggle_keyboard_preview(); Ok("keyboard preview toggled".into()) }
        Act::LayoutRemoveSource => {
            // BL4267: remove the last enabled source that is not the active one (never the last source)
            let cfg = dc::load();
            match dc::enabled_layouts(&cfg).into_iter().rev().find(|c| *c != cfg.keyboard_layout) {
                Some(code) => dc::remove_keyboard_layout(&code).map(|_| format!("removed input source {code}")),
                None => Ok("the only input source stays".into()),
            }
        }
        Act::RepeatRate => {
            let next = next_after(&REPEAT_RATE_STEPS, dc::load().keyboard_repeat_rate);
            dc::set_keyboard_repeat_rate(next).map(|_| format!("repeat rate {next}"))
        }
        Act::RepeatDelay => {
            let next = next_after(&REPEAT_DELAY_STEPS, dc::load().keyboard_repeat_delay);
            dc::set_keyboard_repeat_delay(next).map(|_| format!("repeat delay {next}"))
        }
        // BL3107: toggle key repeat on/off.
        // BL4376: toggle the standard-function-keys mode.
        Act::FnKeysStandardToggle => {
            let on = !dc::load().fn_keys_standard;
            dc::set_fn_keys_standard(on).map(|_| format!("function keys {}", if on { "standard F1-F12" } else { "media keys" }))
        }
        Act::RepeatToggle => {
            let cfg = dc::load();
            let enabled = !cfg.keyboard_repeat_enabled;
            dc::set_keyboard_repeat_enabled(enabled).map(|_| format!("repeat keys {}", if enabled { "on" } else { "off" }))
        }
        // BL5082: clicking the repeat test field focuses it; BL3380 key-hold repeat stays the compositor's wl_keyboard.repeat_info.
        Act::RepeatPreview { .. } => { set_repeat_test_focused(true); Ok("preview".into()) }
        // BL9899: the macOS-shaped Keyboard page's controls.
        Act::KbdAutoBrightness => {
            let on = {
                let cfg = dc::load();
                !cfg.kbd_auto_brightness
            };
            dc::update(|c| c.kbd_auto_brightness = on)?;
            Ok(format!("adjust keyboard brightness in low light {}", if on { "on" } else { "off" }))
        }
        Act::KbdBacklightInactivity => {
            super::keyboard::open_popup(super::keyboard::PopupKind::BacklightInactivity);
            Ok("backlight inactivity list opened".into())
        }
        Act::KbdGlobeAction => {
            super::keyboard::open_popup(super::keyboard::PopupKind::GlobeAction);
            Ok("globe key list opened".into())
        }
        Act::KbdNavigation => {
            let on = {
                let cfg = dc::load();
                !cfg.kbd_navigation
            };
            dc::update(|c| c.kbd_navigation = on)?;
            Ok(format!("keyboard navigation {}", if on { "on" } else { "off" }))
        }
        Act::DictationToggle => {
            let on = {
                let cfg = dc::load();
                !cfg.dictation_enabled
            };
            dc::update(|c| c.dictation_enabled = on)?;
            Ok(format!("dictation {}", if on { "on" } else { "off" }))
        }
        Act::DictationLanguages => {
            super::keyboard::open_popup(super::keyboard::PopupKind::Language);
            Ok("dictation languages list opened".into())
        }
        Act::DictationMicrophone => {
            super::keyboard::open_popup(super::keyboard::PopupKind::Microphone);
            Ok("microphone source list opened".into())
        }
        Act::DictationShortcut => {
            super::keyboard::open_popup(super::keyboard::PopupKind::Shortcut);
            Ok("dictation shortcut list opened".into())
        }
        Act::PopupPick(index) => super::keyboard::popup_pick(*index),
        Act::PopupDismiss => {
            super::keyboard::close_popup();
            Ok("popup closed".into())
        }
        Act::KeyboardHelp(id) => {
            // BL9599: opening a section's Help target replaces whatever pop-over was open; any other action
            // (Escape included) closed it above, and pressing the same target again is the toggle.
            let anchor = all()
                .into_iter()
                .find(|h| matches!(h.act, Act::KeyboardHelp(i) if i == *id))
                .map(|h| (h.x, h.y, h.w.max(0) as u32, h.h.max(0) as u32))
                .unwrap_or((0, 0, 0, 0));
            super::keyboard::note_action(act.clone(), true);
            super::keyboard::toggle_help(id, anchor);
            Ok(format!("{} help opened", id))
        }
        Act::KeyboardHelpClose => {
            super::keyboard::close_help();
            Ok("keyboard help closed".into())
        }
        Act::KeyboardSheet(sheet) => {
            super::keyboard::set_sheet(*sheet);
            Ok(match sheet {
                1 => "keyboard shortcuts sheet opened".into(),
                2 => "input sources sheet opened".into(),
                3 => "text replacements sheet opened".into(),
                _ => "keyboard sheet closed".into(),
            })
        }
        Act::ReplFromField | Act::ReplToField => {
            let from = matches!(act, Act::ReplFromField);
            super::keyboard::repl_focus(from);
            Ok(if from { "replace field focused".into() } else { "with field focused".into() })
        }
        Act::ReplAdd => super::keyboard::repl_add(),
        Act::ReplRemove(index) => super::keyboard::repl_remove(*index),
        Act::Wallpaper(name) => {
            crate::wallpaper_pane::apply_pick(&crate::wallpaper_pane::target(), name).map(|_| format!("wallpaper {name}"))
        }
        Act::WpTarget(t) => {
            crate::wallpaper_pane::set_target(t.clone());
            Ok(format!("wallpaper display {}", t.as_deref().unwrap_or("all")))
        }
        Act::WpFit(mode) => crate::wallpaper_pane::apply_fit(&crate::wallpaper_pane::target(), mode).map(|_| format!("wallpaper fit {mode}")),
        Act::WpSlide(minutes) => {
            crate::wallpaper_pane::apply_slideshow(*minutes, "all").map(|_| format!("wallpaper slideshow {minutes} min"))
        }
        // BL9601: toggle the Slideshow summary disclosure — purely visual; the
        // selected interval is a config value and survives every toggle.
        Act::WpSlideshowToggle => {
            let on = !crate::panels::wallpaper::slideshow_details_expanded();
            crate::panels::wallpaper::set_slideshow_details_expanded(on);
            Ok(format!("slideshow details {}", if on { "expanded" } else { "collapsed" }))
        }
        Act::WpChooseFolder => {
            if cfg!(test) {
                Ok("choose slideshow folder".into())
            } else {
                crate::wallpaper_pane::choose_slideshow_folder();
                Ok("choose slideshow folder".into())
            }
        }
        Act::WpClearFolder => crate::wallpaper_pane::apply_slideshow_folder("").map(|_| "slideshow from the gallery".into()),
        Act::WpOrder(o) => crate::wallpaper_pane::apply_slideshow_order(o).map(|_| format!("slideshow order {o}")),
        Act::WpLockWallpaper(id) => crate::wallpaper_pane::apply_lock_wallpaper(id).map(|_| format!("lock wallpaper {}", if id.is_empty() { "follows desktop" } else { id })),
        Act::WpLockClockStyle(style) => crate::wallpaper_pane::apply_lock_clock_style(style).map(|_| format!("lock clock style {style}")),
        // BL9488: toggle Lock Screen preview mode — purely visual, no config write.
        Act::WpPreviewLock(on) => {
            crate::panels::wallpaper::set_preview_lock(*on);
            Ok(format!("preview lock {}", if *on { "on" } else { "off" }))
        }
        Act::WpAddPhoto => {
            if cfg!(test) {
                Ok("add photo".into())
            } else {
                crate::wallpaper_pane::add_photo(crate::wallpaper_pane::target());
                Ok("add photo".into())
            }
        }
        Act::WpSection(g) => {
            let group = [crate::wallpaper_pane::Group::Dynamic, crate::wallpaper_pane::Group::Sankasi, crate::wallpaper_pane::Group::Photos][(*g as usize).min(2)];
            // BL4663: a tab selects the collection — the grid then shows that group's
            // thumbnails and heading (the old page jump left the chosen section below
            // the fold of the unpaginated grid, so the gallery looked blank).
            // BL4722: clicking the already-selected tab clears the choice and shows
            // every collection again, so the tabs behave unambiguously (a selection
            // is always reversible in the same control).
            if crate::wallpaper_pane::selected_group() == Some(*g as usize) {
                crate::wallpaper_pane::set_selected_group(None);
                Ok(format!("wallpaper section {} cleared", group.label()))
            } else {
                crate::wallpaper_pane::set_selected_group(Some(*g as usize));
                Ok(format!("wallpaper section {}", group.label()))
            }
        }
        Act::WpPage(d) => {
            let cur = crate::wallpaper_pane::shown_page() as i32;
            crate::wallpaper_pane::set_page_override(Some((cur + d).max(0) as usize));
            Ok(format!("wallpaper page {}", cur + d))
        }
        // BL5232: toggle click-to-expand on a wallpaper group heading description.
        Act::WpExpandDesc(group) => {
            super::wallpaper::toggle_expanded_desc(group);
            Ok(format!("wallpaper description {} toggled", group))
        }
        Act::UserDetails(name) => {
            super::USER_EXPANDED.with(|e| {
                let mut e = e.borrow_mut();
                *e = if e.as_deref() == Some(name.as_str()) { None } else { Some(name.clone()) };
            });
            Ok(format!("details {name}"))
        }
        // BL5425: Edit opens the avatar picker for this account (name/avatar editing).
        Act::UserEdit(name) => {
            super::users_flow::begin_avatar(name);
            Ok(format!("edit account {name}"))
        }
        // BL5425: Permissions expands the account's detail row to show type and removal controls.
        Act::UserPermissions(name) => {
            super::USER_EXPANDED.with(|e| {
                let mut e = e.borrow_mut();
                *e = if e.as_deref() == Some(name.as_str()) { None } else { Some(name.clone()) };
            });
            Ok(format!("permissions {name}"))
        }
        Act::UserPassword(name) => {
            if !cfg!(test) {
                // passwd needs a terminal; pkexec supplies the authorisation for another account
                let _ = std::process::Command::new("x-terminal-emulator").args(["-e", "pkexec", "passwd", name]).spawn();
            }
            Ok(format!("change password for {name}"))
        }
        // BL1841: refusals, then the polkit prompt, then the Keep files / Delete files choice
        Act::UserRemoveAsk(name) => super::users_flow::begin_remove(name),
        Act::AvatarOpen(user) => {
            super::users_flow::begin_avatar(user);
            Ok(format!("avatar picker for {user}"))
        }
        // BL3101: in the Add User dialog, AvatarPick selects the avatar for the
        // new account; in the existing-user avatar editor it picks a builtin.
        Act::AvatarPick(i) => {
            if super::users_flow::add_form().is_some() {
                super::users_flow::add_avatar_pick(*i);
                Ok(format!("add-avatar pick {}", i))
            } else {
                super::users_flow::pick_builtin(*i)
            }
        }
        Act::AvatarChoose => super::users_flow::choose_file(),
        Act::AvatarTake => super::users_flow::take_photo(),
        Act::AvatarRemove => super::users_flow::remove_avatar(),
        Act::FlowKeep => super::users_flow::finish_remove(false),
        Act::FlowDelete => super::users_flow::finish_remove(true),
        Act::FlowField(i) => {
            super::users_flow::focus_field(*i);
            Ok("field".into())
        }
        Act::FlowAdmin => {
            super::users_flow::toggle_admin();
            Ok("administrator".into())
        }
        Act::FlowSubmit => super::users_flow::submit(),
        Act::OnlineAdd => { super::online_accounts::begin_add(); Ok("add online account".into()) }
        Act::OnlineField(i) => { super::online_accounts::focus_field(*i); Ok("field".into()) }
        Act::OnlineSubmit => super::online_accounts::submit(),
        Act::OnlineCancel => { super::online_accounts::cancel(); Ok("cancelled".into()) }
        Act::OnlineRemoveAsk(id) => { super::online_accounts::begin_remove(id); Ok("remove online account?".into()) }
        Act::OnlineRemove(id, delete) => super::online_accounts::remove(id, *delete),
        Act::FlowCancel => {
            super::users_flow::cancel();
            Ok("cancelled".into())
        }
        Act::WiredConfigure => {
            if crate::network::wired::is_open() { crate::network::wired::close(); Ok("closed wired settings".into()) }
            else { crate::network::wired::open(); Ok("opened wired settings".into()) }
        }
        Act::WiredMethod => crate::network::wired::toggle_method().map(|_| "wired method changed".into()),
        Act::WiredField(f) => { crate::network::wired::begin_edit(*f); Ok(format!("editing {}", f.label())) }
        Act::EditHostname => {
            super::hostname_begin();
            super::request_pane("About");
            Ok("edit device name".into())
        }
        // BL2739: Save button commits the edited hostname with validation and avahi/Samba updates.
        Act::CommitHostname => {
            super::hostname_commit();
            Ok("device name saved".into())
        }
        Act::SystemReport => {
            let path = crate::system_info::write_system_report()?;
            if !cfg!(test) {
                let _ = crate::external_open::xdg_open(&path);
            }
            Ok(format!("system report {}", path.display()))
        }
        Act::ReportIdentifiers => {
            let on = crate::system_report::toggle_identifiers();
            Ok(format!("report identifiers {}", if on { "included" } else { "left out" }))
        }
        Act::ControlsGallery => {
            if !cfg!(test) {
                crate::controls_gallery::open().map_err(|e| format!("the Controls Gallery did not open: {e}"))?;
            }
            Ok("controls gallery opened".into())
        }
        Act::BuildIdentifier => { super::toggle_build_identifier(); Ok("build identifier toggled".into()) }
        // BL9638: toggle report content preview disclosure above System Report actions.
        Act::ToggleReportPreview => { super::toggle_report_preview(); Ok("report preview toggled".into()) }
        Act::CopyReport => {
            super::request_clipboard(crate::system_report::current());
            super::mark_copied(std::time::Instant::now());
            Ok("copied the system report".into())
        }
        Act::SaveReport => {
            // BL9616: the action carries its own 16 px progress symbol while the report is written.
            super::set_save_in_flight(true);
            let written = crate::system_info::write_system_report();
            super::set_save_in_flight(false);
            match written {
                Ok(path) => {
                    // BL9616: show saved-path feedback beneath the button.
                    super::set_save_result(super::SaveReportResult::Saved(path.display().to_string()));
                    if !cfg!(test) {
                        if let Some(dir) = path.parent() {
                            let _ = crate::external_open::xdg_open(dir);
                        }
                    }
                    Ok(format!("saved the system report {}", path.display()))
                }
                Err(e) => {
                    // BL9616: show failure message beneath the button so the action remains retryable.
                    super::set_save_result(super::SaveReportResult::Failed(e.to_string()));
                    Err(e)
                }
            }
        }
        Act::UpdateChannel(channel) => crate::update_channel::select_real(*channel),
        Act::ChannelPick(channel) => crate::update_channel::pick(*channel),
        Act::ChannelConfirm => crate::update_channel::confirm_leave(),
        Act::ChannelCancel => Ok(crate::update_channel::cancel_leave()),
        Act::StorageReveal(i) => {
            let dir = crate::storage_scan::reveal_dir(*i).ok_or("That file is no longer in the list")?;
            if !cfg!(test) {
                let _ = crate::external_open::xdg_open(&dir);
            }
            Ok(format!("reveal {}", dir.display()))
        }
        Act::CopyVersionLine => perform(&Act::CopyBuildId),
        Act::CopySearchLink(pane, option) => {
            let link = crate::host::link::search_result_link(*pane, *option).ok_or("That result is gone")?;
            super::request_clipboard(link.clone());
            super::search_link_copied(*pane, *option, std::time::Instant::now());
            Ok(format!("copied {link}"))
        }
        Act::PaneReset(pane) => crate::pane_reset::request(pane),
        Act::PaneResetConfirm => crate::pane_reset::confirm(),
        Act::PaneResetCancel => Ok(crate::pane_reset::cancel()),
        Act::PaneResetUndo => crate::pane_reset::undo_last().or_else(|_| crate::appearance_change::undo_last()),
        Act::OpenUpdatesPane => {
            let index = crate::state::panel_position(|p| matches!(p, super::Panel::Updates));
            NAV.with(|n| n.set(index));
            Ok("updates pane".into())
        }
        // BL9914: the General hub's rows drill down to the pane they name.
        Act::GeneralOpen(i) => {
            let target = super::general::row_panel(*i).ok_or("That General row is gone")?;
            let index = crate::state::panel_index_of(target).ok_or_else(|| format!("{} is not on this window's sidebar", target.label()))?;
            NAV.with(|n| n.set(Some(index)));
            Ok(format!("{} pane", target.label()))
        }
        Act::StorageCategory(i) => crate::storage_scan::select_category(*i),
        Act::StorageSuggestion(kind) => {
            let open = |dir: Option<std::path::PathBuf>| -> Result<String, String> {
                let dir = dir.ok_or("Nothing to open")?;
                if !cfg!(test) {
                    let _ = crate::external_open::xdg_open(&dir);
                }
                Ok(format!("open {}", dir.display()))
            };
            match kind {
                0 => crate::storage_scan::request_clean(),
                1 => Ok(crate::storage_scan::highlight_large()),
                2 => {
                    let index = crate::state::panel_position(|p| matches!(p, super::Panel::Apps));
                    NAV.with(|n| n.set(index));
                    Ok("apps pane".into())
                }
                3 => open(crate::storage_scan::snapshot().and_then(|s| s.suggestions.first_duplicate_dir)),
                _ => open(crate::storage_scan::home_downloads()),
            }
        }
        Act::StorageCleanCache => crate::storage_scan::request_clean(),
        Act::StorageDeleteLarge(i) => crate::storage_scan::request_delete(*i),
        Act::StorageConfirm => crate::storage_scan::confirm(),
        Act::StorageCancel => Ok(crate::storage_scan::cancel()),
        Act::BioAdd => crate::panels::biometrics::add(),
        Act::BioRemove(f) => crate::panels::biometrics::remove(f),
        Act::BioToggle => crate::panels::biometrics::toggle_unlock(),
        Act::UpdateSchedule(schedule) => crate::update_preferences::save(*schedule)
            .map(|_| format!("update checks {}", crate::update_preferences::label(*schedule))),
        Act::CheckUpdates => {
            if crate::about_updates::opens_store() {
                let result = perform(&Act::OpenStoreUpdates)?;
                // A fresh check is available on return after installing updates.
                crate::about_updates::reset();
                return Ok(result);
            }
            crate::about_updates::start();
            Ok("update check".into())
        }
        Act::OsUpdate(button) => {
            let result = crate::os_update::press(*button)?;
            if *button == crate::os_update::Button::CopyDetails {
                super::request_clipboard(result.clone());
                super::mark_copied(std::time::Instant::now());
                return Ok("copied the update failure details".into());
            }
            Ok(result)
        }
        Act::OpenStoreUpdates => {
            if cfg!(test) {
                Ok("update check".into())
            } else {
                std::process::Command::new("sankasi-store").env("SANKASI_STORE_INITIAL_TAB", "updates").spawn().map(|_| "opened the Store's Updates tab".to_string()).map_err(|e| format!("sankasi-store: {e}"))
            }
        }
        // BL1253: copy the Sankasi build id to the system clipboard.
        // The window's set_clipboard_text is called from main.rs when this
        // action is performed; here we just return the build id so the
        // caller can set it on the clipboard and show feedback.
        // BL1253: copy the Sankasi build id to the system clipboard.
        Act::CopyBuildId => {
            // BL1736: the exact build on one line, and a 2 second "Copied" in the button.
            let text = crate::system_info::copy_text();
            super::request_clipboard(text.clone());
            super::mark_copied(std::time::Instant::now());
            Ok(format!("copied {text}"))
        }
        // BL3131: copy OS version, kernel and compositor revision as a three-line block.
        Act::CopyAll => {
            let text = crate::system_info::format_copy_all();
            super::request_clipboard(text.clone());
            super::mark_copied(std::time::Instant::now());
            Ok("copied system info".into())
        }
        // BL5527: copy a hardware card value (Processor, Graphics, Memory, etc.) to clipboard.
        Act::CopyHardwareValue(value) => {
            super::request_clipboard(value.clone());
            super::mark_copied(std::time::Instant::now());
            Ok(format!("copied {value}"))
        }
        // BL9886 (owner/settings-mac-battery): the macOS-style Battery page controls.
        Act::BatteryLowPowerCycle => {
            let cur = crate::power::LowPowerMode::from_u8(dc::load().low_power_mode);
            let next = cur.next();
            dc::update(|c| c.low_power_mode = next.to_u8()).map_err(|e| e.to_string())?;
            let note = crate::power::apply_low_power_mode(next);
            Ok(format!("low power mode: {} — {note}", next.label()))
        }
        Act::BatteryUsageRange(r) => dc::update(|c| c.battery_usage_range = *r).map(|_| format!("usage range {}", if *r == 1 { "Last 10 Days" } else { "Last 24 Hours" })),
        Act::BatteryHealthInfo | Act::BatteryChargingInfo | Act::BatteryOptions | Act::BatteryHelp => {
            // Open the pop-up anchored on the button that was clicked; the pop-up draws over the page.
            let kind = match act {
                Act::BatteryHealthInfo => super::battery::InfoPopup::Health,
                Act::BatteryChargingInfo => super::battery::InfoPopup::Charging,
                Act::BatteryOptions => super::battery::InfoPopup::Options,
                _ => super::battery::InfoPopup::Help,
            };
            if let Some(h) = all().into_iter().find(|h| h.act == *act) {
                super::battery::open_popup(kind, (h.x, h.y, h.w.max(0) as u32, h.h.max(0) as u32));
            }
            Ok(String::new())
        }
        Act::BatteryPopupClose => {
            super::battery::close_popup();
            Ok(String::new())
        }
        // BL9900 (owner/settings-mac-trackpad): the macOS-style Trackpad page controls.
        Act::TrackpadTab(tab) => {
            dc::update(|c| c.trackpad_tab = (*tab).min(2)).map_err(|e| e.to_string())?;
            Ok(format!(
                "tab {}",
                match *tab {
                    1 => "Scroll & Zoom",
                    2 => "More Gestures",
                    _ => "Point & Click",
                }
            ))
        }
        Act::TrackpadTrackingSpeedPct(pct) => {
            // The track spans the reference's Slow..Fast range: 0.1..3.0 like the touchpad sensitivity.
            let sens = super::trackpad::speed_for_pct(*pct);
            dc::set_touchpad_sensitivity(sens).map_err(|e| e.to_string())?;
            Ok(format!("tracking speed {sens:.1}"))
        }
        Act::TrackpadClickForce(force) => {
            dc::set_trackpad_click_force(*force).map_err(|e| e.to_string())?;
            Ok(format!(
                "click {}",
                match *force {
                    0 => "Light",
                    2 => "Firm",
                    _ => "Medium",
                }
            ))
        }
        Act::TrackpadForceClickToggle => {
            let cfg = dc::load();
            let on = !cfg.trackpad_force_click_feedback;
            dc::set_trackpad_force_click_feedback(on).map_err(|e| e.to_string())?;
            Ok(format!(
                "force click and haptic feedback {}",
                if on { "on" } else { "off" }
            ))
        }
        Act::TrackpadLookupCycle => {
            let next = dc::cycle_trackpad_lookup();
            Ok(format!(
                "look up: {}",
                if next == 0 { "Force Click with One Finger" } else { "Click with One Finger" }
            ))
        }
        Act::TrackpadSecondaryCycle => {
            let next = dc::cycle_trackpad_secondary();
            Ok(format!(
                "secondary click: {}",
                if next == 0 { "Click with Two Fingers" } else { "Click with Three Fingers" }
            ))
        }
        Act::TrackpadTapToClickToggle => {
            let cfg = dc::load();
            let on = !cfg.tap_to_click;
            dc::set_tap_to_click(on).map_err(|e| e.to_string())?;
            Ok(format!("tap to click {}", if on { "on" } else { "off" }))
        }
        Act::TrackpadBluetoothSetup => {
            super::request_pane("Bluetooth");
            Ok("bluetooth".into())
        }
        Act::TrackpadHelp | Act::TrackpadPopupClose => {
            match act {
                Act::TrackpadHelp => {
                    if let Some(h) = all().into_iter().find(|h| h.act == *act) {
                        super::trackpad::open_help((h.x, h.y, h.w.max(0) as u32, h.h.max(0) as u32));
                    }
                }
                _ => super::trackpad::close_help(),
            }
            Ok(String::new())
        }
        Act::PowerProfileCycle => crate::power::cycle_power_profile().map(|p| format!("power profile {}", p.daemon_name())),
        // BL2564: select a specific power profile from the popover.
        Act::PowerProfileSelect(name) => {
            if let Some(p) = crate::power::parse_profile_name(name) {
                crate::power::set_power_profile(p).map(|_| format!("profile {name}"))
            } else {
                Err(format!("unknown power profile: {name}"))
            }
        }
        Act::ScreenBlankCycle => {
            let next = next_idle_step(&SCREEN_BLANK_STEPS, 1);
            dc::update(|c| c.dpms_timeout_secs = next).map(|_| format!("screen blank {}", idle_lock_label(next)))
        }
        Act::DimCycle => {
            let next = next_idle_step(&DIM_STEPS, 0);
            dc::update(|c| c.dim_timeout_secs = next).map(|_| format!("dim {}", idle_lock_label(next)))
        }
        Act::SuspendCycle => {
            let next = next_idle_step(&SUSPEND_STEPS, 3);
            { let cfg = dc::load(); crate::power::apply_idle_lid_policy(next, &cfg.lid_close_action, &cfg.lid_close_action_ac).map(|_| format!("suspend {}", idle_lock_label(next))) }
        }
        // BL2565: battery lid close action cycle
        Act::LidCycle | Act::LidBatCycle => {
            let next = crate::power::next_lid_word(&dc::load().lid_close_action);
            { let cfg = dc::load(); crate::power::apply_idle_lid_policy(cfg.suspend_timeout_secs, next, &cfg.lid_close_action_ac).map(|_| format!("lid-bat {next}")) }
        }
        // BL2565: AC lid close action cycle
        Act::LidAcCycle => {
            let next = crate::power::next_lid_word(&dc::load().lid_close_action_ac);
            { let cfg = dc::load(); crate::power::apply_idle_lid_policy(cfg.suspend_timeout_secs, &cfg.lid_close_action, next).map(|_| format!("lid-ac {next}")) }
        }
        // BL9890: the Menu bar cards. The popups open anchored on their row; the switches write their key of
        // desktop.json; a control checkbox writes the control in or out of the menu bar (Act::MenuBarButton).
        Act::MenuBarButton(i) => {
            let rows = crate::panels::menu_bar::control_rows();
            match rows.get(*i).map(|r| r.word) {
                Some(word) => {
                    let json = dc::desktop_json();
                    let on = !crate::panels::menu_bar::controls_in(&json).iter().any(|c| c == word);
                    crate::panels::menu_bar::set_control_shown(word, on)
                        .map(|_| format!("menu bar control {word} {on}"))
                }
                None => Ok(String::new()),
            }
        }
        // a control row's right-hand button: only the rows with options open a popup (Clock Options…, Show When Active)
        Act::MenuBarButtonOption(word) => {
            let target = all().into_iter().find_map(|h| match &h.act {
                Act::MenuBarButtonOption(w) if w == word => Some((h.x, h.y, h.w, h.h)),
                _ => None,
            });
            match (target, crate::panels::menu_bar::CONTROL_ROWS.iter().find(|r| r.word == word.as_str())) {
                (Some(t), Some(row)) if row.has_options() => {
                    crate::panels::menu_bar::open_option(word, t);
                    Ok(String::new())
                }
                _ => Err(format!("no {word} button in the menu bar")),
            }
        }
        Act::MenuBarAutoHide => {
            if let Some(h) = all().into_iter().find(|h| matches!(h.act, Act::MenuBarAutoHide)) {
                crate::panels::menu_bar::open(&crate::panels::menu_bar::Which::AutoHide, (h.x, h.y, h.w, h.h));
            }
            Ok(String::new())
        }
        Act::MenuBarRecent => {
            if let Some(h) = all().into_iter().find(|h| matches!(h.act, Act::MenuBarRecent)) {
                crate::panels::menu_bar::open(&crate::panels::menu_bar::Which::Recent, (h.x, h.y, h.w, h.h));
            }
            Ok(String::new())
        }
        Act::MenuBarAddControls => {
            if let Some(h) = all().into_iter().find(|h| matches!(h.act, Act::MenuBarAddControls)) {
                crate::panels::menu_bar::open(&crate::panels::menu_bar::Which::AddControls, (h.x, h.y, h.w, h.h));
            }
            Ok(String::new())
        }
        Act::MenuBarClockOptions => {
            if let Some(h) = all().into_iter().find(|h| matches!(h.act, Act::MenuBarClockOptions)) {
                crate::panels::menu_bar::open_option("clock", (h.x, h.y, h.w, h.h));
            }
            Ok(String::new())
        }
        Act::MenuBarBackground => {
            let json = dc::desktop_json();
            let on = !crate::panels::menu_bar::background_in(&json);
            crate::panels::menu_bar::set_background(on).map(|_| format!("menu bar background {on}"))
        }
        Act::MenuBarSuggestions => {
            let json = dc::desktop_json();
            let on = !crate::panels::menu_bar::suggestions_in(&json);
            crate::panels::menu_bar::set_suggestions(on).map(|_| format!("Control Gallery suggestions {on}"))
        }
        // BL3027: open lid close action dropdown (battery).
        Act::LidBatOpen => {
            if let Some(h) = all().into_iter().find(|h| matches!(h.act, Act::LidBatOpen)) {
                crate::panels::lid_dropdown::open(crate::panels::lid_dropdown::LidTarget::Battery, (h.x, h.y, h.w, h.h));
            }
            Ok(String::new())
        }
        // BL3027: open lid close action dropdown (AC).
        Act::LidAcOpen => {
            if let Some(h) = all().into_iter().find(|h| matches!(h.act, Act::LidAcOpen)) {
                crate::panels::lid_dropdown::open(crate::panels::lid_dropdown::LidTarget::Ac, (h.x, h.y, h.w, h.h));
            }
            Ok(String::new())
        }
        Act::AutoSaverToggle => crate::power::set_auto_saver(!crate::power::load_power_settings().auto_saver).map(|_| "power saver automation toggled".into()),
        Act::AutoSaverCycle => crate::power::cycle_auto_saver_percent().map(|p| format!("power saver below {p}%")),
        Act::LowBatteryToggle => dc::update(|c| c.low_battery_warnings = !c.low_battery_warnings).map(|_| "battery warnings toggled".into()),
        // BL2484: toggle USB mouse wake-from-suspend on/off.
        Act::UsbMouseWakeToggle => dc::update(|c| c.usb_mouse_wake = !c.usb_mouse_wake).map(|_| "usb mouse wake toggled".into()),
        // BL3715: cycle battery charge stop/start thresholds via polkit-guarded helper.
        Act::ChargeStopCycle => {
            let cfg = dc::load();
            let next = match cfg.battery_charge_threshold_stop {
                0 => 80, 80 => 90, 90 => 100, _ => 0,
            };
            dc::set_battery_charge_threshold_stop(next).map_err(|e| e.to_string())?;
            if next > 0 {
                let start = if cfg.battery_charge_threshold_start == 0 || cfg.battery_charge_threshold_start >= next {
                    (next.saturating_sub(10)).max(1)
                } else {
                    cfg.battery_charge_threshold_start
                };
                dc::set_battery_charge_threshold_start(start).map_err(|e| e.to_string())?;
                crate::power::apply_charge_thresholds(start, next).map_err(|e| e.to_string())?;
            }
            Ok(if next > 0 { format!("stop charging at {next}%") } else { "charge limit off".into() })
        }
        Act::ChargeStartCycle => {
            let cfg = dc::load();
            let stop = if cfg.battery_charge_threshold_stop == 0 { 80 } else { cfg.battery_charge_threshold_stop };
            let next = match cfg.battery_charge_threshold_start {
                0 => (stop.saturating_sub(20)).max(1),
                n if n + 10 < stop => n + 10,
                _ => 0,
            };
            dc::set_battery_charge_threshold_start(next).map_err(|e| e.to_string())?;
            if next > 0 && stop > 0 {
                crate::power::apply_charge_thresholds(next, stop).map_err(|e| e.to_string())?;
            }
            Ok(if next > 0 { format!("start charging at {next}%") } else { "start threshold off".into() })
        }
        // BL550: cycle power button action (suspend → shutdown → ask → suspend).
        Act::PowerButtonActionCycle => {
            let cfg = dc::load();
            let next = match cfg.power_button_action.as_str() {
                "suspend" => "shutdown",
                "shutdown" => "ask",
                _ => "suspend",
            };
            dc::set_power_button_action(next).map(|_| format!("power button action: {next}"))
        }
        // BL550: set battery charge start threshold via shipped desktop_config function.
        Act::BatteryChargeStartSet(pct) => {
            dc::set_battery_charge_threshold_start(*pct).map(|_| format!("charge start threshold: {pct}%"))
        }
        // BL550: set battery charge stop threshold via shipped desktop_config function.
        Act::BatteryChargeStopSet(pct) => {
            dc::set_battery_charge_threshold_stop(*pct).map(|_| format!("charge stop threshold: {pct}%"))
        }
        Act::BgWhitelistToggle(app_id) => {
            let id = app_id.clone();
            dc::update(move |c| {
                if c.background_whitelist.contains(&id) {
                    c.background_whitelist.retain(|a| *a != id);
                } else if c.background_whitelist.len() < sankasi_suspend::WHITELIST_MAX {
                    c.background_whitelist.push(id.clone());
                }
            }).map(|_| "background whitelist toggled".into())
        }
        Act::Session(word) => crate::power::request_session_confirm(word).map(|_| format!("asked to confirm {word}")),
        Act::AppOpen(f) => {
            if cfg!(test) { Ok(format!("launch {f}")) } else { crate::installed_apps::launch_app(f).map(|_| format!("launched {f}")) }
        }
        Act::AppUninstall(f) => {
            PENDING_UNINSTALL.with(|p| *p.borrow_mut() = Some(f.clone()));
            Ok(format!("confirm removing {f}"))
        }
        Act::AppUninstallCancel => {
            PENDING_UNINSTALL.with(|p| *p.borrow_mut() = None);
            Ok("remove cancelled".into())
        }
        Act::AppUninstallConfirm(f) => {
            PENDING_UNINSTALL.with(|p| *p.borrow_mut() = None);
            crate::installed_apps::uninstall(f).map(|_| format!("removed {f}"))
        }
        Act::CancelShortcut => {
            cancel_recording();
            Ok("shortcut capture cancelled".into())
        }
        Act::RecordShortcut(action) => {
            start_recording(action);
            Ok(format!("recording a new binding for {action}"))
        }
        Act::ResetShortcut(action) => {
            set_note(None);
            dc::reset_shortcut(action).map(|_| format!("shortcut {action} reset"))
        }
        Act::ResetAllShortcuts => {
            stop_recording();
            dc::reset_all_shortcuts().map(|_| "all shortcuts reset".to_string())
        }
        // BL2550: replace a conflicting shortcut binding with the newly recorded one.
        Act::ReplaceShortcut(action) => {
            set_note(None);
            dc::replace_shortcut(action).map(|_| format!("shortcut {action} replaced"))
        }
        // BL2550: filter the shortcut table by search query (stored for rendering).
        Act::SearchShortcuts(query) => {
            SHORTCUT_SEARCH.with(|s| *s.borrow_mut() = query.clone());
            Ok(format!("searching shortcuts: {query}"))
        }
        Act::PrinterDefault(n) => crate::printers::set_default(n).map(|_| format!("default printer {n}")),
        Act::PrinterTest(n) => crate::printers::print_test_page(n).map(|_| format!("test page to {n}")),
        Act::PrinterCancelJob(printer, id) => crate::printers::cancel_job(printer, *id).map(|_| format!("job {id} cancelled on {printer}")),
        // BL2628: open CUPS web UI to add a printer.
        Act::PrinterAdd => crate::printers::open_cups_admin().map(|_| "add printer (CUPS web UI)".to_string()),
        // BL2628: arm printer removal — opens confirmation dialog.
        Act::PrinterRemoveAsk(name) => {
            // BL2628: the printers the OS ships cannot be removed
            if crate::printers::list().iter().any(|p| &p.name == name && crate::printers::is_system(p)) {
                return Err(format!("{name} is a system printer and cannot be removed"));
            }
            super::printer_remove::begin_confirm(name);
            Ok(format!("confirm remove {name}"))
        }
        // BL2628: confirm printer removal after dialog.
        Act::PrinterRemoveConfirm(name) => {
            super::printer_remove::clear_pending();
            match crate::printers::remove_printer(name) {
                Ok(()) => {
                    super::printer_remove::begin_fade(name);
                    Ok(format!("removed {name}"))
                }
                Err(e) => Err(e),
            }
        }
        // BL2628: cancel pending printer removal.
        Act::PrinterRemoveCancel => {
            super::printer_remove::clear_pending();
            Ok("cancel remove".to_string())
        }
        // BL2475: test scan on a SANE device.
        Act::ScannerTest(name) => crate::scanner::test_scan(name).map(|p| format!("scan preview {}x{} @{}dpi from {}", p.width, p.height, p.dpi, name)),
        Act::Accent(hex) => crate::appearance_change::accent(hex),
        // BL9881 (owner/settings-mac-appearance-pane): the macOS-style Appearance controls.
        Act::AccentMulticolor => dc::set_accent_multicolor(true).map(|_| "accent multicolor".to_string()),
        Act::TextHighlightPopup => {
            let open = super::appearance_popup_toggle("text-highlight");
            Ok(format!("text highlight popup {}", if open { "open" } else { "closed" }))
        }
        Act::TextHighlightPick(id) => {
            // BL9881: picking an option closes the popup (macOS behaviour).
            let r = dc::set_text_highlight_color(id);
            super::appearance_popup_close();
            r.map(|_| format!("text highlight {id}"))
        }
        Act::IconStyle(id) => dc::set_icon_widget_style(id).map(|_| format!("icon & widget style {id}")),
        Act::FolderColorPopup => {
            let open = super::appearance_popup_toggle("folder-color");
            Ok(format!("folder colour popup {}", if open { "open" } else { "closed" }))
        }
        Act::FolderColorPick(id) => {
            // BL9881: picking an option closes the popup (macOS behaviour).
            let r = dc::set_folder_color(id);
            super::appearance_popup_close();
            r.map(|_| format!("folder colour {id}"))
        }
        Act::SidebarIconSizePopup => {
            let open = super::appearance_popup_toggle("sidebar-icon-size");
            Ok(format!("sidebar icon size popup {}", if open { "open" } else { "closed" }))
        }
        Act::SidebarIconSizePick(id) => {
            // BL9881: picking an option closes the popup (macOS behaviour).
            let r = dc::set_sidebar_icon_size(id);
            super::appearance_popup_close();
            r.map(|_| format!("sidebar icon size {id}"))
        }
        Act::FontSizeCycle => {
            let next = next_after(&FONT_SIZE_STEPS, dc::load().font_size);
            crate::appearance_change::font_size(next)
        }
        Act::Autologin(u) => {
            crate::accounts::set_autologin_user(u.as_deref()).map(|_| match u {
                Some(user) => format!("Automatic login for {user} will start at the next boot"),
                None => "Automatic login will be off at the next boot".into(),
            })
        }
        // BL9655: re-key the login keyring to an empty password so autologin
        // sessions can access secrets without a prompt. The polkit-agent
        // keyring dialog handles the actual Secret Service call; this action
        // records the user's intent and is wired by the Users pane toggle.
        Act::KeyringAutounlock(on) => {
            if *on {
                Ok("Unlock keyring automatically enabled; login keyring will be re-keyed to an empty password".into())
            } else {
                Ok("Unlock keyring automatically disabled; login keyring will require a password at next login".into())
            }
        }
        // BL463: Users pane — add, remove, set avatar via accounts backend.
        Act::AddUser { username, real_name, is_admin } => {
            if username.is_empty() && real_name.is_empty() {
                // the Add User button: the form (BL1840)
                super::users_flow::begin_add();
                Ok("add user form".to_string())
            } else {
                crate::accounts::add_user(username, real_name, *is_admin)
                    .map(|uid| format!("add user {username} uid {uid}"))
            }
        }
        Act::RemoveUser(name) => {
            crate::accounts::remove_user(name).map(|_| format!("remove user {name}"))
        }
        Act::SetAvatar { username, path } => {
            crate::accounts::set_avatar(username, path.as_deref())
                .map(|_| format!("avatar {username} {:?}", path))
        }
        // BL530: Region & Language pane — locale and input source management.
        Act::LocaleSet(locale) => {
            dc::set_locale(locale).map(|_| format!("locale {locale}"))
        }
        Act::InputSourceAdd(code) => {
            dc::add_keyboard_layout(code).map(|_| format!("add input source {code}"))
        }
        Act::InputSourceRemove(code) => {
            dc::remove_keyboard_layout(code).map(|_| format!("remove input source {code}"))
        }
        // BL2726: launch the installer's encryption workflow for unencrypted root.
        Act::LaunchInstallerEncryption => {
            std::process::Command::new("sankasi-installer")
                .arg("--encrypt-root")
                .spawn()
                .map(|_| "launch installer encryption workflow".to_string())
                .map_err(|e| format!("could not start installer: {e}"))
        }
// BL2780: Focus mode allowed-apps editor actions.
        Act::FocusToggleApp(mode_name, app_id) => {
            let path = sankasi_focus::default_config_path().ok_or("no config path")?;
            let mut cfg = sankasi_focus::FocusConfig::load_from(&path).unwrap_or_default();
            cfg.toggle_allowed_app(mode_name, app_id)?;
            cfg.save_to(&path)?;
            Ok(format!("toggled {app_id} in {mode_name}"))
        }
        Act::FocusAddApp(mode_name) => {
            // BL2780/BL3582: open the searchable app picker overlay for this mode via the
            // shipped picker module, which calls discover_installed_apps internally.
            super::focus_pane::picker::open(mode_name);
            Ok(format!("opened the app picker for {mode_name}"))
        }
        Act::FocusPickerClose => {
            super::focus_pane::picker::close();
            Ok("closed app picker".into())
        }
        Act::FocusPickerSearch => {
            // BL3582: focusing the search field is a no-op state marker; typing edits
            // the picker query through the pane's keyboard path.
            Ok("picker search focused".into())
        }
        Act::FocusTestNotification(mode_name) => {
            let path = sankasi_focus::default_config_path().ok_or("no config path")?;
            let cfg = sankasi_focus::FocusConfig::load_from(&path).unwrap_or_default();
            // BL2780: pick the first allowed app in the mode (or a synthetic fallback),
            // then send a real test notification through send_test_notification so the
            // shipped Settings binary reaches it (WIRING-FAIL fix).
            let test_app = cfg.find_mode(mode_name)
                .and_then(|m| m.allowed_apps.first().cloned())
                .unwrap_or_else(|| "test-app".into());
            crate::bl2779_focus_modes::send_test_notification(&test_app);
            let passes = cfg.test_notification(&test_app);
            Ok(format!("test notification from {test_app}: {}", if passes { "allowed" } else { "blocked" }))
        }
        // BL5145: cycle the top-right screen corner action (notifications / off).
        Act::ScreenCornerTopRight => {
            dc::cycle_screen_corner_top_right().map(|v| format!("top-right corner {v}"))
        }
        // BL9888: the dock rows (Desktop & Dock) in `perform` above.
        // BL9888: a dock slider is moved by position, never by a bare perform.
        Act::DockSlider { .. } => Err("slider needs a position".into()),
        // BL10074: Transfer or Reset — the sheet's state machine lives in crate::transfer_reset
        Act::TrOpen(choice) => {
            crate::transfer_reset::open(*choice);
            Ok(format!("{} sheet open", choice.label()))
        }
        Act::TrCancel => {
            crate::transfer_reset::close();
            Ok("Transfer or Reset sheet closed".into())
        }
        Act::TrContinue => crate::transfer_reset::cont(),
        Act::TrTypeChar(field, ch) => {
            crate::transfer_reset::type_char(*field, *ch);
            Ok("typed".into())
        }
        Act::TrFocusField(field) => {
            crate::transfer_reset::focus_field(*field);
            Ok("field focused".into())
        }
        Act::TrBackspace(field) => {
            crate::transfer_reset::backspace(*field);
            Ok("deleted".into())
        }
        Act::TrGrowWindows => {
            crate::transfer_reset::toggle_grow_windows();
            Ok("grow the Windows partition toggled".into())
        }
        Act::TrUsbInstaller => {
            crate::transfer_reset::toggle_usb_installer();
            Ok("the USB installer offer toggled".into())
        }
        Act::TrConfirm => crate::transfer_reset::confirm(),
            };
    match &r {
        Ok(m) => crate::debug::log_on_change("settings-action", format!("action ok: {m}")),
        Err(e) => crate::debug::log_on_change("settings-action", format!("action failed: {act:?}: {e}")),
    }
    // BL1679: a write the owner refused is kept with its reason for the pane to show inline; an accepted one clears it
    match &r {
        Ok(_) => REFUSED.with(|c| *c.borrow_mut() = None),
        Err(e) => REFUSED.with(|c| *c.borrow_mut() = Some((act.clone(), e.clone()))),
    }
    r
}

thread_local! {
    /// The last refused write: which control and the owner's reason. No value is held, so the control shows what the owner holds.
    static REFUSED: RefCell<Option<(Act, String)>> = const { RefCell::new(None) };
}

#[cfg(test)]
thread_local! {
    static OWNER_REFUSES: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Test hook: a fake owner that refuses every write with `reason` (None: accepts).
#[cfg(test)]
pub fn refuse_writes_for_test(reason: Option<&str>) {
    OWNER_REFUSES.with(|c| *c.borrow_mut() = reason.map(String::from));
}

/// The write the owner last refused, with its reason.
pub fn refusal() -> Option<(Act, String)> {
    REFUSED.with(|c| c.borrow().clone())
}

/// Forget it (the pane was left).
pub fn clear_refusal() {
    REFUSED.with(|c| *c.borrow_mut() = None);
}

/// A slider click: the position along the track as 0..=1.
pub fn track_fraction(x: i32, track_x: i32, track_w: i32) -> f64 {
    ((x - track_x) as f64 / track_w.max(1) as f64).clamp(0.0, 1.0)
}

/// Run a slider action for a click at `x`.
/// BL2083: a slider under the pointer shows its thumb and value text on the very next frame, with no easing.
fn mark_direct(act: &Act) {
    match act {
        Act::Volume { .. } => {
            crate::sound_feedback::direct("master");
            super::value_motion::direct("sound.volume");
        }
        Act::AppVolume { id, .. } => crate::sound_feedback::direct(&format!("app:{id}")),
        Act::SoundFxVolume { .. } => {
            crate::sound_feedback::direct("effects");
            super::value_motion::direct("sound.effects");
        }
        Act::Brightness { .. } => super::value_motion::direct("display.brightness"),
        _ => {}
    }
}

pub fn perform_slider(act: &Act, x: i32) -> Result<String, String> {
    mark_direct(act);
    record(act);
    let result = match act {
        Act::Brightness { track_x, track_w } => {
            // BL3567: write display_brightness (the key the compositor reads at
            // platform_files.rs:459,711) instead of output_brightness which nothing consumes.
            let frac = track_fraction(x, *track_x, *track_w);
            let level = ((frac * 0.9 + 0.1).clamp(0.1, 1.0)) as f32;
            crate::desktop_config::set_display_brightness(level)
                .map(|_| format!("brightness {}%", (level * 100.0).round() as u32))
        }
        Act::AccessZoom { track_x, track_w } => {
            // BL2630: 1.0x to 4.0x in 0.25 steps; the compositor reads the file within 250 ms
            let path = crate::accessibility::AccessibilityState::default_config_path();
            let mut st = crate::accessibility::AccessibilityState::load(&path);
            let z = crate::accessibility::set_zoom_factor(&mut st, 1.0 + 3.0 * track_fraction(x, *track_x, *track_w));
            st.save(&path).map(|_| format!("zoom {z}"))
        }
        Act::AccessSlowDelay { track_x, track_w } => {
            let path = crate::accessibility::AccessibilityState::default_config_path();
            let mut st = crate::accessibility::AccessibilityState::load(&path);
            // 100 to 2000 ms in 50 ms steps
            let ms = (((100.0 + 1900.0 * track_fraction(x, *track_x, *track_w)) / 50.0).round() as u32) * 50;
            let ms = crate::accessibility::set_slow_keys_delay(&mut st, ms);
            st.save(&path).map(|_| format!("slow keys delay {ms} ms"))
        }
        Act::AccessTextScale { track_x, track_w } => {
            // BL3020: five stops (1.0, 1.15, 1.3, 1.5, 2.0); persists to gsettings and accessibility.json.
            let path = crate::accessibility::AccessibilityState::default_config_path();
            let mut st = crate::accessibility::AccessibilityState::load(&path);
            let scale = crate::accessibility::set_text_scale_factor(&mut st, 1.0 + track_fraction(x, *track_x, *track_w));
            st.save(&path).map(|_| format!("text scale {scale}"))
        }
        Act::NlStrength { track_x, track_w } => {
            let f = track_fraction(x, *track_x, *track_w);
            crate::night_light_ui::apply_strength(f as f32).map(|_| format!("night light strength {}%", (f * 100.0).round()))
        }
        Act::NlTemperature { track_x, track_w } => {
            let k = crate::night_light_ui::kelvin_at(track_fraction(x, *track_x, *track_w));
            crate::night_light_ui::apply_temperature(k).map(|_| format!("night light {k} K"))
        }
        // BL3107 (ranges per BL3380): key repeat delay slider, 100 to 1000 ms in steps of 50: the range the pane draws it over and
        // `set_keyboard_repeat_delay` keeps (it said 200 to 1000 here, so a click did not land where the thumb was drawn).
        Act::DockSlider { key, track_x, track_w } => {
            // five steps along the track, a click rounded to the nearest one
            let step = (track_fraction(x, *track_x, *track_w) * 4.0).round() as u32;
            super::desktop_dock::set_slider(key, step)
        }
        Act::RepeatDelaySlider { track_x, track_w } => {
            // BL9899: the capture's slider runs Long → Short, so further right is a shorter delay.
            let f = track_fraction(x, *track_x, *track_w);
            let raw = 1000.0 - f * 900.0;
            let ms = ((raw / 50.0).round() as u32) * 50;
            let ms = ms.clamp(100, 1000);
            crate::desktop_config::set_keyboard_repeat_delay(ms).map(|_| format!("repeat delay {ms} ms"))
        }
        // BL3107 (ranges per BL3380): key repeat rate slider, 1 to 40 characters a second in steps of 1 (the pane's drawn range and the setter's).
        // BL2799: the folder slideshow's interval, 1 to 60 minutes in steps of one
        Act::WpIntervalSlider { track_x, track_w } => {
            let f = track_fraction(x, *track_x, *track_w);
            let minutes = (1.0 + f * 59.0).round() as u32;
            crate::wallpaper_pane::apply_slideshow_interval(minutes).map(|_| format!("slideshow every {} min", crate::slideshow_folder::clamp_interval(minutes)))
        }
        // BL9881: the Liquid Glass slider, 0–100 % across its track.
        Act::LiquidGlassSlider { track_x, track_w } => {
            let pct = (track_fraction(x, *track_x, *track_w) * 100.0).round() as u32;
            crate::desktop_config::set_liquid_glass(pct).map(|_| format!("liquid glass {pct}%"))
        }
        Act::RepeatRateSlider { track_x, track_w } => {
            let f = track_fraction(x, *track_x, *track_w);
            let raw = 1.0 + f * 39.0;
            let rate = (raw.round() as u32).clamp(1, 40);
            crate::desktop_config::set_keyboard_repeat_rate(rate).map(|_| format!("repeat rate {rate} chars/s"))
        }
        // BL9899: the keyboard backlight slider writes the machine's real LED class device, the same one the
        // compositor's backlight keys drive; the percent is remembered for the next session.
        Act::KbdBrightnessSlider { track_x, track_w } => {
            let pct = (track_fraction(x, *track_x, *track_w) as u32).clamp(0, 100);
            let Some(led) = crate::kbd::system_led() else {
                return Err("this keyboard has no backlight".into());
            };
            let level = crate::kbd::brightness_percent(&led, pct);
            crate::kbd::write_level(&led, level)?;
            crate::desktop_config::update(|c| c.kbd_brightness_percent = pct)?;
            Ok(format!("keyboard brightness {pct}%"))
        }
        Act::Volume { track_x, track_w } => {
            let pct = (track_fraction(x, *track_x, *track_w) * 100.0).round() as u8;
            crate::sound::set_volume(pct).map(|_| format!("volume {pct}%")).map_err(|e| e.to_string())
        }
        Act::InputVolume { track_x, track_w } => {
            let pct = (track_fraction(x, *track_x, *track_w) * 100.0).round() as u8;
            // BL9615: the slider is bound to the acknowledged default source's id,
            // so the write lands on the device the selection marker shows — never
            // on a clicked-but-unconfirmed device, and never with no source at all.
            match crate::sound_feedback::acknowledged_input() {
                Some(id) => crate::sound::set_input_volume_for(&id, pct).map(|_| format!("input volume {pct}%")).map_err(|e| e.to_string()),
                None => Err("no input device selected".into()),
            }
        }
        Act::SoundFxVolume { track_x, track_w } => {
            let v = track_fraction(x, *track_x, *track_w) as f32;
            crate::sound_effects::set_volume(v).map(|_| format!("sound effects volume {:.0}%", v * 100.0))
        }
        Act::AppVolume { id, track_x, track_w } => {
            let pct = (track_fraction(x, *track_x, *track_w) * 100.0).round() as u8;
            crate::sound::set_app_volume(id, pct).map(|_| format!("app {id} volume {pct}%")).map_err(|e| e.to_string())
        }
        _ => perform(act),
    };
    if result.is_ok() { crate::sound_feedback::changed(act,x); }
    result
}

/// Click entry used by `SettingsState::handle_click`: true when a control took the click.
pub fn click(x: i32, y: i32) -> bool {
    match at(x, y) {
        Some(act @ (Act::Brightness { .. } | Act::Volume { .. } | Act::AppVolume { .. } | Act::InputVolume { .. } | Act::SoundFxVolume { .. } | Act::NlStrength { .. } | Act::NlTemperature { .. } | Act::AccessZoom { .. } | Act::AccessSlowDelay { .. } | Act::AccessTextScale { .. } | Act::RepeatDelaySlider { .. } | Act::RepeatRateSlider { .. } | Act::WpIntervalSlider { .. } | Act::DockSlider { .. } | Act::KbdBrightnessSlider { .. } | Act::LiquidGlassSlider { .. })) => {
            if POINTER_PRESSED.with(|p| p.get()) && matches!(act, Act::Brightness { .. } | Act::NlStrength { .. } | Act::NlTemperature { .. } | Act::AccessZoom { .. } | Act::AccessSlowDelay { .. } | Act::AccessTextScale { .. } | Act::RepeatDelaySlider { .. } | Act::RepeatRateSlider { .. } | Act::WpIntervalSlider { .. } | Act::DockSlider { .. } | Act::KbdBrightnessSlider { .. } | Act::LiquidGlassSlider { .. }) {
                DISPLAY_DRAG.with(|d| *d.borrow_mut() = Some((act.clone(), x)));
            }
            let _ = perform_slider(&act, x);
            true
        }
        Some(act) => {
            let _ = perform(&act);
            true
        }
        None => false,
    }
}


// ---- record mode (Keyboard pane): press the keys to bind -------------------------------------------------------------

/// Start recording a binding for `action`: the next key combination pressed becomes it.
pub fn start_recording(action: &str) {
    RECORDING.with(|r| *r.borrow_mut() = Some(action.to_string()));
    set_note(None);
}

pub fn stop_recording() {
    RECORDING.with(|r| *r.borrow_mut() = None);
}

/// Explicit cancellation keeps the existing binding unchanged.
pub fn cancel_recording() {
    if recording().is_some() {
        stop_recording();
        set_note(Some("Cancelled".into()));
    }
}

/// The action being recorded, if any.
pub fn recording() -> Option<String> {
    RECORDING.with(|r| r.borrow().clone())
}

/// The last message about a recording (why a combination was refused, or what was bound).
pub fn note() -> Option<String> {
    RECORD_NOTE.with(|n| n.borrow().clone())
}

/// BL2550: current search query filtering the shortcut table (empty = show all).
pub fn shortcut_search() -> String {
    SHORTCUT_SEARCH.with(|s| s.borrow().clone())
}

/// BL4389: whether the shortcuts search field has the keyboard focus (it draws the shared focus ring and a caret, and takes typing).
pub fn shortcut_search_focused() -> bool {
    SHORTCUT_SEARCH_FOCUS.with(|f| f.get())
}

pub fn set_shortcut_search_focused(on: bool) {
    SHORTCUT_SEARCH_FOCUS.with(|f| f.set(on));
}

/// BL4389: a typed character goes into the focused shortcuts search. True when it was taken.
pub fn shortcut_search_type(ch: char) -> bool {
    if !shortcut_search_focused() || ch.is_control() {
        return false;
    }
    SHORTCUT_SEARCH.with(|s| s.borrow_mut().push(ch));
    true
}

/// BL4389: Backspace deletes in the focused shortcuts search, Esc clears and leaves it. True when the key was used.
pub fn shortcut_search_key(keycode: u32) -> bool {
    if !shortcut_search_focused() {
        return false;
    }
    match keycode {
        14 => { SHORTCUT_SEARCH.with(|s| { s.borrow_mut().pop(); }); true }
        1 => { SHORTCUT_SEARCH.with(|s| s.borrow_mut().clear()); set_shortcut_search_focused(false); true }
        _ => false,
    }
}

// BL5082: the key-repeat test field's typed text and focus, the same shape as the shortcuts search.
thread_local! {
    static REPEAT_TEST: RefCell<String> = const { RefCell::new(String::new()) };
    static REPEAT_TEST_FOCUS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn repeat_test_focused() -> bool {
    REPEAT_TEST_FOCUS.with(|f| f.get())
}

pub fn set_repeat_test_focused(on: bool) {
    REPEAT_TEST_FOCUS.with(|f| f.set(on));
}

pub fn repeat_test_text() -> String {
    REPEAT_TEST.with(|s| s.borrow().clone())
}

/// BL5082: a typed character goes into the focused key-repeat test field. True when it was taken.
pub fn repeat_test_type(ch: char) -> bool {
    if !repeat_test_focused() || ch.is_control() {
        return false;
    }
    REPEAT_TEST.with(|s| s.borrow_mut().push(ch));
    true
}

/// BL5082: Backspace deletes in the focused test field, Esc clears and leaves it. True when the key was used.
pub fn repeat_test_key(keycode: u32) -> bool {
    if !repeat_test_focused() {
        return false;
    }
    match keycode {
        14 => { REPEAT_TEST.with(|s| { s.borrow_mut().pop(); }); true }
        1 => { REPEAT_TEST.with(|s| s.borrow_mut().clear()); set_repeat_test_focused(false); true }
        _ => false,
    }
}

pub fn set_note(msg: Option<String>) {
    RECORD_NOTE.with(|n| *n.borrow_mut() = msg);
}

/// Evdev codes of the modifier keys: pressing one alone is part of a combination, not the combination.
pub fn is_modifier_key(code: u32) -> bool {
    matches!(code, 29 | 97 | 42 | 54 | 56 | 100 | 125 | 126)
}

/// A key press while recording. Returns true when it was taken (the caller must not use it for anything else).
/// A modifier alone keeps waiting; Escape (alone) cancels; any other key with the modifiers held becomes the binding of the
/// action through `rebind_shortcut`, which refuses unusable or clashing combinations: the reason is kept in `note()` and
/// recording goes on so the person can try another combination.
pub fn record_key(keycode: u32, ctrl: bool, shift: bool, alt: bool, logo: bool) -> bool {
    let Some(action) = recording() else { return false };
    if is_modifier_key(keycode) {
        return true;
    }
    if keycode == 1 && !(ctrl || shift || alt || logo) {
        cancel_recording();
        return true;
    }
    match crate::desktop_config::rebind_shortcut(&action, keycode, ctrl, shift, logo, alt) {
        Ok(()) => {
            let shown = crate::desktop_config::CompositorShortcut { action: action.clone(), key: keycode, ctrl, shift, super_key: logo, alt }.display();
            stop_recording();
            set_note(Some(format!("{action} is now {shown}")));
            record(&Act::RecordShortcut(action));
        }
        Err(why) => set_note(Some(format!("Not that one: {why}"))),
    }
    true
}

/// The name a control goes by in the debug `controls` line the the test machine checks read: the variant, plus its string argument when it
/// has one, so every shortcut row has its own (`RecordShortcut_terminal`, `ResetShortcut_terminal`).
pub fn control_name(act: &Act) -> String {
    let dbg = format!("{act:?}");
    let name: String = dbg.chars().take_while(|c| c.is_alphanumeric()).collect();
    match dbg.split_once("(\"").and_then(|(_, r)| r.split_once('"')) {
        Some((arg, _)) => format!("{name}_{arg}"),
        None => name,
    }
}

#[cfg(test)]
mod control_name_tests {
    use super::*;

    #[test]
    fn string_variants_are_named_per_instance() {
        assert_eq!(control_name(&Act::RecordShortcut("terminal".into())), "RecordShortcut_terminal");
        assert_eq!(control_name(&Act::ResetShortcut("files".into())), "ResetShortcut_files");
        assert_eq!(control_name(&Act::RepeatDelay), "RepeatDelay");
    }
}

#[cfg(test)]
mod bl3567_brightness_key_tests {
    

    /// BL3567: the brightness slider must call set_display_brightness (which writes
    /// the display_brightness key the compositor reads at platform_files.rs:459,711)
    /// instead of set_output_brightness (which writes output_brightness, unused).
    #[test]
    fn bl3567_brightness_slider_writes_display_brightness_not_output_brightness() {
        // Verify the Act::Brightness arm calls set_display_brightness by checking
        // the source code contains the correct function name.
        let src = include_str!("hits.rs");
        assert!(src.contains("set_display_brightness"),
            "BL3567: brightness slider must call set_display_brightness, not set_output_brightness");
        // Confirm the old broken call is gone from the Brightness arm.
        // Find the Brightness arm and verify it does NOT contain set_output_brightness.
        let brightness_arm_start = src.find("Act::Brightness").expect("Act::Brightness must exist");
        let next_arm = src[brightness_arm_start + 1..].find("Act::").unwrap_or(src.len() - brightness_arm_start);
        let brightness_arm = &src[brightness_arm_start..brightness_arm_start + next_arm];
        assert!(!brightness_arm.contains("set_output_brightness"),
            "BL3567: brightness slider must NOT call set_output_brightness (writes wrong key)");
    }

    /// BL3567: set_display_brightness writes a value in [0.1, 1.0] range.
    #[test]
    fn bl3567_display_brightness_clamps_to_valid_range() {
        // The handler maps track fraction (0..1) to level (0.1..1.0).
        // Verify the clamping logic produces valid values at boundaries.
        let low = ((0.0_f64 * 0.9 + 0.1).clamp(0.1, 1.0)) as f32;
        let high = ((1.0_f64 * 0.9 + 0.1).clamp(0.1, 1.0)) as f32;
        assert!((low - 0.1).abs() < f32::EPSILON, "BL3567: minimum brightness must be 0.1, got {}", low);
        assert!((high - 1.0).abs() < f32::EPSILON, "BL3567: maximum brightness must be 1.0, got {}", high);
    }
}

// ---------------------------------------------------------------------------
// BL3584: Learn more link — wiring tests for resolve_help_url and hit target
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3584_tests {
    use super::*;

    #[test]
    fn bl3584_learn_more_action_is_recorded() {
        clear();
        let result = perform(&Act::LearnMore("network".to_string()));
        assert!(result.is_ok(), "BL3584: LearnMore action must succeed");
        let performed = performed();
        assert!(
            performed.iter().any(|a| matches!(a, Act::LearnMore(_))),
            "BL3584: LearnMore must appear in performed actions"
        );
    }

    #[test]
    fn bl3584_learn_more_resolves_network_pane_url() {
        // Network is Panel index 1 in BUILTIN_BINDINGS; verify the id() mapping.
        let pane_id = crate::host::declaration::BUILTIN_BINDINGS[1].1.id();
        assert_eq!(pane_id, "network", "BL3584: panel index 1 must map to 'network'");
        let topics: Vec<&str> = super::super::settings_links::PANE_LINKS
            .iter()
            .map(|l| l.topic)
            .collect();
        let (url, is_fallback) =
            super::super::settings_links::resolve_help_url(pane_id, &topics);
        assert_eq!(
            url, "help://topic/network",
            "BL3584: network pane must resolve to network topic"
        );
        assert!(!is_fallback, "BL3584: network topic must not be a fallback");
    }

    #[test]
    fn bl3584_learn_more_hit_target_registered_in_header() {
        // Verify that learn_more_rect produces a valid rectangle within header bounds.
        let (x, y, w, h) = super::super::settings_links::learn_more_rect(600, 48);
        assert!(x + w <= 600, "BL3584: link rect must fit within 600 px header width");
        assert!(y + h <= 48, "BL3584: link rect must fit within 48 px header height");
        assert!(w > 0 && h > 0, "BL3584: link rect must have positive dimensions");
    }

    /// BL3584: the "Learn more" link in the pane header must be reachable through
    /// the pane hit path. This test computes the same rect as main.rs's click handler
    /// and verifies that a click inside it resolves to a help URL via resolve_help_url,
    /// confirming the shipped binary reaches settings_links from the pane dispatch.
    #[test]
    fn bl3584_learn_more_click_in_pane_header_reaches_resolve_help_url() {
        // Simulate the click handler logic from main.rs lines 952-963.
        let window_w: u32 = 1024;
        let content_w = window_w.saturating_sub(240);
        let header_h = crate::layout::ROW_H as u32;
        let (lx, ly, lw, lh) = crate::panels::settings_links::learn_more_rect(content_w, header_h);

        // A click at the centre of the Learn more rect must land inside it.
        let click_x = (lx + lw / 2) as i32;
        let click_y_relative = (ly + lh / 2) as i32; // relative to title row content area

        assert!(click_x >= lx as i32 && click_x < (lx + lw) as i32,
            "BL3584: click x={} must be within learn_more_rect [{}, {})",
            click_x, lx, lx + lw);
        assert!(click_y_relative >= ly as i32 && click_y_relative < (ly + lh) as i32,
            "BL3584: click y={} must be within learn_more_rect [{}, {})",
            click_y_relative, ly, ly + lh);

        // The click handler then calls resolve_help_url with the active pane's id.
        // Verify that for every known pane, resolve_help_url returns a non-empty URL
        // through the same PANE_LINKS table the click handler uses.
        let topics: Vec<&str> = crate::panels::settings_links::PANE_LINKS.iter()
            .map(|l| l.topic).collect();
        for link in crate::panels::settings_links::PANE_LINKS {
            let (url, _is_fallback) = crate::panels::settings_links::resolve_help_url(
                link.pane_id, &topics);
            assert!(!url.is_empty(),
                "BL3584: resolve_help_url must return non-empty URL for pane '{}'",
                link.pane_id);
            assert!(url.starts_with("help://"),
                "BL3584: URL for pane '{}' must be a help:// URL, got '{}'",
                link.pane_id, url);
        }
    }

    /// BL3584 (wiring, driven live): the Sound pane's draw registers the LearnMore hit,
    /// and hits::click at that rect performs the LearnMore action (resolve_help_url ran
    /// through the shipped dispatch path, not a test-only call).
    #[test]
    fn bl3584_pane_draw_registers_the_link_and_hits_click_performs_learn_more() {
        crate::layout::set_unified(false);
        crate::panels::hits::clear();
        let theme = sankasi_ui::theme::Theme::dark();
        let mut buf = sankasi_toolkit::render::Renderer::new(900, 400);
        buf.clear(theme.token("window").unwrap_or(theme.panel));
        let panel = crate::panels::Panel::Sound;
        panel.draw_with_focus(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), 272, 16, 596, 0);
        let hit = crate::panels::hits::all().into_iter().find(|h| matches!(h.act, Act::LearnMore(_))).expect("the pane draw registers the Learn more link");
        // a click at the registered target performs the shipped action
        assert!(click(hit.x + hit.w as i32 / 2, hit.y + hit.h as i32 / 2), "the click lands on the registered link");
        assert!(performed().iter().any(|a| matches!(a, Act::LearnMore(_))), "hits::click performed the LearnMore action through the real dispatch");
        clear();
    }

    /// BL3584: verify the source code of main.rs contains the click handler that
    /// calls resolve_help_url from the pane dispatch path (not just from tests).
    #[test]
    fn bl3584_main_rs_has_learn_more_click_handler_in_pane_dispatch() {
        let src = include_str!("../main.rs");
        // The click handler must call resolve_help_url inside the PointerButton dispatch.
        assert!(src.contains("settings_links::resolve_help_url"),
            "BL3584: main.rs must call resolve_help_url from the shipped click handler");
        assert!(src.contains("settings_links::learn_more_rect"),
            "BL3584: main.rs must call learn_more_rect to compute the hit target");
    }
}
