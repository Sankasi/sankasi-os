#include <gtk/gtk.h>
static double zoom_scale = 1.0;
static gboolean draw(GtkWidget *widget, cairo_t *cr, gpointer unused) {
    GtkAllocation a;
    gtk_widget_get_allocation(widget, &a);
    cairo_set_source_rgb(cr, .09, .10, .12); cairo_paint(cr);
    cairo_translate(cr, a.width / 2., a.height / 2.);
    cairo_scale(cr, zoom_scale, zoom_scale);
    cairo_set_source_rgb(cr, .10, .30, .90);
    cairo_rectangle(cr, -30, -30, 60, 60); cairo_fill(cr);
    char text[G_ASCII_DTOSTR_BUF_SIZE];
    g_ascii_dtostr(text, sizeof text, zoom_scale);
    g_file_set_contents(g_getenv("BL543_ZOOM_OUTPUT"), text, -1, NULL);
    return FALSE;
}
static void zoom_changed(GtkGestureZoom *gesture, double scale, gpointer widget) {
    zoom_scale = scale;
    gtk_widget_queue_draw(GTK_WIDGET(widget));
}
static gboolean scroll(GtkWidget *widget, GdkEventScroll *event, gpointer unused) {
    double dx, dy;
    if (gdk_event_get_scroll_deltas((GdkEvent *)event, &dx, &dy) && dy != 0.) {
        char text[G_ASCII_DTOSTR_BUF_SIZE];
        g_ascii_dtostr(text, sizeof text, dy);
        g_file_set_contents(g_getenv("BL543_SCROLL_OUTPUT"), text, -1, NULL);
    }
    return TRUE;
}
int main(int argc, char **argv) {
    gtk_init(&argc, &argv);
    GtkWidget *win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    const char *title = g_getenv("BL543_TITLE");
    gtk_window_set_title(GTK_WINDOW(win), title ? title : "BL543 real pinch zoom");
    gtk_window_set_default_size(GTK_WINDOW(win), 480, 360);
    GtkWidget *area = gtk_drawing_area_new();
    gtk_widget_add_events(area, GDK_SCROLL_MASK | GDK_SMOOTH_SCROLL_MASK);
    GtkGesture *zoom = gtk_gesture_zoom_new(area);
    g_signal_connect(zoom, "scale-changed", G_CALLBACK(zoom_changed), area);
    g_signal_connect(area, "draw", G_CALLBACK(draw), NULL);
    g_signal_connect(area, "scroll-event", G_CALLBACK(scroll), NULL);
    g_signal_connect(win, "destroy", G_CALLBACK(gtk_main_quit), NULL);
    gtk_container_add(GTK_CONTAINER(win), area);
    gtk_widget_show_all(win);
    gtk_main();
    return 0;
}
