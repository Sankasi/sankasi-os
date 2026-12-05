// BL69: GTK3 test application that paints a known colour for pixel verification.
// Creates a window filled with #FF4500 (orange-red) so the compositor test can
// assert >=80% of the window content rect contains this colour in the captured frame.
imports.gi.versions.Gtk = '3.0';
const Gtk = imports.gi.Gtk;
const Gdk = imports.gi.Gdk;
const GLib = imports.gi.GLib;

Gtk.init(null);

const win = new Gtk.Window({
 title: 'BL69 GTK3 Pixel Test',
 default_width: 400,
 default_height: 300,
});

// Known fill colour: #FF4500 (orange-red).
const FILL_R = 0xFF;
const FILL_G = 0x45;
const FILL_B = 0x00;

// Custom drawing area that fills with the known colour.
const drawArea = new Gtk.DrawingArea();
drawArea.connect('draw', (widget, cr) => {
 const alloc = widget.get_allocation();
 cr.setSourceRGB(FILL_R / 255.0, FILL_G / 255.0, FILL_B / 255.0);
 cr.rectangle(0, 0, alloc.width, alloc.height);
 cr.fill();
 return false;
});

win.add(drawArea);
win.show_all();

// Write window geometry to a file for the test to read.
const geoPath = GLib.getenv('BL69_GEO_OUTPUT') || '/tmp/bl69-geo.txt';
GLib.timeout_add(GLib.PRIORITY_DEFAULT, 200, () => {
 try {
  const alloc = win.get_allocation();
  const text = `${alloc.width} ${alloc.height}`;
  GLib.file_set_contents(geoPath, text);
 } catch (e) {}
 return GLib.SOURCE_CONTINUE;
});

// Quit after 5 seconds.
GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 5, () => {
 Gtk.main_quit();
 return GLib.SOURCE_REMOVE;
});

Gtk.main();