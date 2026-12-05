/* BL96: real GtkMenu opened by a click at the requested window corner. */
#include <gtk/gtk.h>
#include <stdlib.h>

static GtkWidget *window;
static int corner;

static void open_menu(GtkButton *button, gpointer data) {
    (void)button; (void)data;
    GtkWidget *menu = gtk_menu_new();
    for (int i = 0; i < 5; i++) {
        char label[32];
        g_snprintf(label, sizeof(label), "GTK3 Item %d-%d", corner, i + 1);
        gtk_menu_shell_append(GTK_MENU_SHELL(menu), gtk_menu_item_new_with_label(label));
    }
    gtk_widget_show_all(menu);
    GdkRectangle anchor = {
        corner % 2 ? gtk_widget_get_allocated_width(window) - 1 : 0,
        corner / 2 ? gtk_widget_get_allocated_height(window) - 1 : 0, 1, 1
    };
    GdkEvent *event = gtk_get_current_event();
    gtk_menu_popup_at_rect(GTK_MENU(menu), gtk_widget_get_window(window), &anchor,
                          GDK_GRAVITY_NORTH_WEST, GDK_GRAVITY_NORTH_WEST, event);
    if (event) gdk_event_free(event);
}

static void activate(GtkApplication *app, gpointer data) {
    (void)data;
    window = gtk_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(window), "BL96 GTK3 Menu Test");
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
    for (int i = 0; i < 4; i++) {
        GtkWidget *button = gtk_button_new_with_label(labels[i]);
        gtk_widget_set_hexpand(button, TRUE);
        gtk_widget_set_vexpand(button, TRUE);
        gtk_grid_attach(GTK_GRID(grid), button, i % 2, i / 2, 1, 1);
        if (i == corner) g_signal_connect(button, "clicked", G_CALLBACK(open_menu), NULL);
    }
    gtk_widget_show_all(window);
}

int main(int argc, char **argv) {
    const char *value = getenv("BL96_CX8_CLICK_CORNER");
    if (!value) return 2;
    corner = atoi(value);
    if (corner < 0 || corner > 3) return 2;
    GtkApplication *app = gtk_application_new("com.sankasi.bl96cx8", G_APPLICATION_DEFAULT_FLAGS);
    g_signal_connect(app, "activate", G_CALLBACK(activate), NULL);
    int status = g_application_run(G_APPLICATION(app), argc, argv);
    g_object_unref(app);
    return status;
}
