// BL77: Minimal GTK3 text entry test application for headless compositor verification.
// Creates a window with a GtkEntry, focuses it, then quits after 3 seconds
// to allow the compositor test to type into it and verify text content.
imports.gi.versions.Gtk = '3.0';
const Gtk = imports.gi.Gtk;
const GLib = imports.gi.GLib;

Gtk.init(null);

const win = new Gtk.Window({
    title: 'BL77 Text Entry Test',
    default_width: 400,
    default_height: 200,
});

const entry = new Gtk.Entry({
    placeholder_text: 'Type here',
    halign: Gtk.Align.CENTER,
    valign: Gtk.Align.CENTER,
});
win.add(entry);

win.show_all();
entry.grab_focus();

// Write the entry text to a file every 500ms so the test can read it.
const outPath = GLib.getenv('BL77_TEXT_OUTPUT') || '/tmp/bl77-entry-text.txt';
GLib.timeout_add(GLib.PRIORITY_DEFAULT, 500, () => {
    try {
        const text = entry.get_text();
        GLib.file_set_contents(outPath, text);
    } catch (e) {
        // ignore write errors during shutdown
    }
    return GLib.SOURCE_CONTINUE;
});

// Quit after 3 seconds so the compositor test can verify typed text.
GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 3, () => {
    // Final write before quit.
    try {
        GLib.file_set_contents(outPath, entry.get_text());
    } catch (e) {}
    Gtk.main_quit();
    return GLib.SOURCE_REMOVE;
});

Gtk.main();