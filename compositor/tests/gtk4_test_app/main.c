/* BL76: minimal GTK4 app that paints a known solid colour (#ee3333) across the
 * entire window content area so the compositor integration test can assert
 * pixel coverage in the captured frame at fractional scale 1.25.
 */
#include <gtk/gtk.h>
#include <stdio.h>
#include <stdlib.h>

static void on_activate(GtkApplication *app, gpointer user_data) {
    GtkWidget *window = gtk_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(window), "BL76 Colour Test");
    gtk_window_set_default_size(GTK_WINDOW(window), 400, 300);

    /* Apply a CSS class that forces the entire window background to #ee3333.
     * This is the known colour the test asserts covers >=80% of the window
     * content rect in the compositor's captured frame. */
    GtkCssProvider *provider = gtk_css_provider_new();
    const char *css =
        "window, box, drawingarea, label, button { "
        "  background-color: #ee3333; "
        "  color: #ffffff; "
        "}";
    gtk_css_provider_load_from_string(provider, css);
    gtk_style_context_add_provider_for_display(
        gdk_display_get_default(),
        GTK_STYLE_PROVIDER(provider),
        GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);

    GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    gtk_widget_set_vexpand(box, TRUE);
    gtk_widget_set_hexpand(box, TRUE);

    GtkWidget *label = gtk_label_new("BL76");
    gtk_widget_set_vexpand(label, TRUE);
    gtk_box_append(GTK_BOX(box), label);

    gtk_window_set_child(GTK_WINDOW(window), box);
    gtk_window_present(GTK_WINDOW(window));

    /* Print marker + window geometry so the test harness knows the window is
     * realized and where to look for pixels in the captured frame. */
    printf("BL76_READY\n");
    fflush(stdout);
}

int main(int argc, char **argv) {
    GtkApplication *app = gtk_application_new(
        "com.sankasi.bl76test", G_APPLICATION_DEFAULT_FLAGS);
    g_signal_connect(app, "activate", G_CALLBACK(on_activate), NULL);
    int status = g_application_run(G_APPLICATION(app), argc, argv);
    g_object_unref(app);
    return status;
}