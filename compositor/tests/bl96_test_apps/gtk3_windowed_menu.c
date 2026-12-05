/* Real GTK3 windowed menu client for BL96 edge/pixel regressions. */
#include <gtk/gtk.h>
#include <stdlib.h>

static GtkWidget *buttons[4];
static int corner;

static gboolean open_menu(GtkWidget *widget, GdkEventButton *event, gpointer data) {
    (void)widget;
    (void)data;
    GtkWidget *button = buttons[corner];
    GtkWidget *window = gtk_widget_get_toplevel(button);
    GtkWidget *menu = gtk_menu_new();
    for (int item = 0; item < 5; ++item) {
        char label[32];
        g_snprintf(label, sizeof(label), "GTK3 Item %d-%d", corner, item + 1);
        gtk_menu_shell_append(GTK_MENU_SHELL(menu), gtk_menu_item_new_with_label(label));
    }
    gtk_widget_show_all(menu);
    int x, y;
    if (!gtk_widget_translate_coordinates(button, window,
            corner % 2 ? gtk_widget_get_allocated_width(button) - 1 : 0,
            corner >= 2 ? gtk_widget_get_allocated_height(button) - 1 : 0, &x, &y))
        g_error("cannot translate menu anchor to parent coordinates");
    GdkRectangle anchor = {x, y, 1, 1};
    gtk_menu_popup_at_rect(GTK_MENU(menu), gtk_widget_get_window(window), &anchor,
                          GDK_GRAVITY_NORTH_WEST, GDK_GRAVITY_NORTH_WEST,
                          (const GdkEvent *)event);
    return TRUE;
}

static void activate(GtkApplication *application, gpointer data) {
    (void)data;
    GtkWidget *window = gtk_application_window_new(application);
    gtk_window_set_title(GTK_WINDOW(window), "BL96 GTK3 Windowed Menu Test");
    gtk_window_set_default_size(GTK_WINDOW(window), 400, 300);
    gtk_window_set_decorated(GTK_WINDOW(window), FALSE);
    GtkCssProvider *provider = gtk_css_provider_new();
    gtk_css_provider_load_from_data(provider,
        "window { background-color: #222222; }"
        "menu, menuitem { background-color: #33aa33; color: #ffffff; }"
        "button { background-color: #444444; color: #ffffff; }", -1, NULL);
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(),
        GTK_STYLE_PROVIDER(provider), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
    g_object_unref(provider);
    GtkWidget *grid = gtk_grid_new();
    gtk_container_add(GTK_CONTAINER(window), grid);
    const char *labels[] = {"TL", "TR", "BL", "BR"};
    for (int index = 0; index < 4; ++index) {
        buttons[index] = gtk_button_new_with_label(labels[index]);
        gtk_widget_set_hexpand(buttons[index], TRUE);
        gtk_widget_set_vexpand(buttons[index], TRUE);
        g_signal_connect(buttons[index], "button-press-event", G_CALLBACK(open_menu), NULL);
        gtk_grid_attach(GTK_GRID(grid), buttons[index], index % 2, index / 2, 1, 1);
    }
    gtk_widget_show_all(window);
}

int main(int argc, char **argv) {
    const char *requested = getenv("BL96_WINDOWED_CORNER");
    corner = requested ? atoi(requested) : 0;
    if (corner < 0 || corner > 3) return 2;
    GtkApplication *application = gtk_application_new(
        "com.sankasi.bl96windowedgtk3", G_APPLICATION_DEFAULT_FLAGS);
    g_signal_connect(application, "activate", G_CALLBACK(activate), NULL);
    int result = g_application_run(G_APPLICATION(application), argc, argv);
    g_object_unref(application);
    return result;
}
