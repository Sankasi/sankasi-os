/* BL96: minimal GTK3 app that auto-opens a GtkMenu at each of four corners.
 *
 * Creates a window with four corner buttons. After the window is mapped,
 * a timer fires once per button (200ms apart) to open a menu at that button.
 * Each menu has items with a known background colour (#33aa33 green) so the
 * compositor integration test can detect popup pixels.
 * Prints BL96_GTK3_READY after the window is presented.
 */
#include <gtk/gtk.h>
#include <stdio.h>
#include <stdlib.h>

static GtkWidget *buttons[4];
static int popup_index = 0;
static gboolean windowed_corner = FALSE;
static GdkEvent *trigger_event = NULL;
static gboolean controlled = FALSE;
static gboolean single_corner = FALSE;

static void record_action(GtkMenuItem *item, gpointer index) {
    (void)item;
    const char *path = getenv("BL96_ACTION_FILE");
    if (path) {
        FILE *out = fopen(path, "w");
        if (out) { fprintf(out, "%d", GPOINTER_TO_INT(index)); fclose(out); }
    }
}

static gboolean repaint_windowed_menu(GIOChannel *input, GIOCondition condition, gpointer data) {
    (void)input; (void)condition; (void)data;
    if (fgetc(stdin) != EOF) {
        GtkCssProvider *provider = gtk_css_provider_new();
        gtk_css_provider_load_from_data(provider,
            "menu, menuitem { background-color: #2255cc; color: #ffffff; }", -1, NULL);
        gtk_style_context_add_provider_for_screen(gdk_screen_get_default(),
            GTK_STYLE_PROVIDER(provider), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        g_object_unref(provider);
    }
    return G_SOURCE_REMOVE;
}

static gboolean destroy_menu(gpointer menu) {
    gtk_widget_destroy(GTK_WIDGET(menu));
    return G_SOURCE_REMOVE;
}

static gboolean click_menu(GtkWidget *button, GdkEventButton *event, gpointer data) {
    const int corner = GPOINTER_TO_INT(data);
    GtkWidget *menu = gtk_menu_new();
    for (int i = 0; i < 5; i++) {
        char label[32];
        snprintf(label, sizeof(label), "GTK3 Click Item %d-%d", corner, i + 1);
        gtk_menu_shell_append(GTK_MENU_SHELL(menu), gtk_menu_item_new_with_label(label));
    }
    gtk_widget_show_all(menu);
    gtk_menu_popup_at_widget(GTK_MENU(menu), button,
                             GDK_GRAVITY_SOUTH_WEST, GDK_GRAVITY_NORTH_WEST, (const GdkEvent *)event);
    return TRUE;
}

static gboolean open_next_popup(gpointer user_data) {
    (void)user_data;
    if (popup_index >= 4) {
        return G_SOURCE_REMOVE;
    }
    GtkWidget *btn = buttons[popup_index];
    GtkWidget *menu = gtk_menu_new();
    for (int i = 0; i < 5; i++) {
        char label[32];
        snprintf(label, sizeof(label), "GTK3 Item %d-%d", popup_index, i + 1);
        GtkWidget *item = gtk_menu_item_new_with_label(label);
        g_signal_connect(item, "activate", G_CALLBACK(record_action), GINT_TO_POINTER(i));
        gtk_menu_shell_append(GTK_MENU_SHELL(menu), item);
    }
    gtk_widget_show_all(menu);
    if (windowed_corner) {
        GtkWidget *window = gtk_widget_get_toplevel(btn);
        GdkRectangle anchor = {
            (popup_index % 2) ? gtk_widget_get_allocated_width(window) - 1 : 0,
            (popup_index >= 2) ? gtk_widget_get_allocated_height(window) - 1 : 0, 1, 1
        };
        gtk_menu_popup_at_rect(GTK_MENU(menu), gtk_widget_get_window(window), &anchor,
                              GDK_GRAVITY_SOUTH_WEST, GDK_GRAVITY_NORTH_WEST, trigger_event);
        if (getenv("BL96_REPAINT")) {
            GIOChannel *input = g_io_channel_unix_new(0);
            g_io_add_watch(input, G_IO_IN, repaint_windowed_menu, NULL);
            g_io_channel_unref(input);
        }
        return G_SOURCE_REMOVE;
    }
    if (single_corner) {
        /* Request an outward-facing menu at the selected physical corner. */
        const GdkGravity anchor[] = { GDK_GRAVITY_NORTH_WEST, GDK_GRAVITY_NORTH_EAST,
            GDK_GRAVITY_SOUTH_WEST, GDK_GRAVITY_SOUTH_EAST };
        const GdkGravity gravity[] = { GDK_GRAVITY_SOUTH_EAST, GDK_GRAVITY_SOUTH_WEST,
            GDK_GRAVITY_NORTH_EAST, GDK_GRAVITY_NORTH_WEST };
        gtk_menu_popup_at_widget(GTK_MENU(menu), btn, anchor[popup_index], gravity[popup_index], (const GdkEvent *)user_data);
        return G_SOURCE_REMOVE;
    }
    if (controlled) {
        const GdkGravity anchors[] = { GDK_GRAVITY_NORTH_WEST, GDK_GRAVITY_NORTH_EAST,
                                      GDK_GRAVITY_SOUTH_WEST, GDK_GRAVITY_SOUTH_EAST };
        const GdkGravity gravities[] = { GDK_GRAVITY_SOUTH_EAST, GDK_GRAVITY_SOUTH_WEST,
                                        GDK_GRAVITY_NORTH_EAST, GDK_GRAVITY_NORTH_WEST };
        gtk_menu_popup_at_widget(GTK_MENU(menu), btn, anchors[popup_index], gravities[popup_index], NULL);
        return G_SOURCE_REMOVE;
    }
    if (getenv("BL96_CORNER")) {
        GdkWindow *window = gtk_widget_get_window(gtk_widget_get_toplevel(btn));
        GdkRectangle edge = {
            (popup_index & 1) ? gdk_window_get_width(window) - 1 : 0,
            (popup_index & 2) ? gdk_window_get_height(window) - 1 : 0, 1, 1
        };
        gtk_menu_popup_at_rect(GTK_MENU(menu), window, &edge,
                              GDK_GRAVITY_SOUTH_WEST, GDK_GRAVITY_NORTH_WEST, NULL);
        const char *escape = getenv("BL96_DISMISS_ESCAPE");
        if (!escape || atoi(escape) == 0)
            g_timeout_add(1200, destroy_menu, menu);
        return G_SOURCE_REMOVE;
    }
    gtk_menu_popup_at_widget(GTK_MENU(menu), btn,
                             GDK_GRAVITY_SOUTH_WEST, GDK_GRAVITY_NORTH_WEST,
                             NULL);
    popup_index++;
    /* Schedule next popup in 300ms — gives compositor time to process each. */
    if (popup_index < 4) {
        g_timeout_add(300, open_next_popup, NULL);
    }
    return G_SOURCE_REMOVE;
}

/* Wait for the harness to position the mapped parent and send seat input. */
static gboolean on_trigger(GIOChannel *input, GIOCondition condition, gpointer data) {
    (void)input; (void)condition; (void)data;
    if (fgetc(stdin) != EOF) open_next_popup(NULL);
    return G_SOURCE_REMOVE;
}

static gboolean open_from_button(GtkWidget *widget, GdkEventButton *event, gpointer data) {
    (void)widget;
    (void)data;
    if (!single_corner || event->type != GDK_BUTTON_PRESS) return FALSE;
    fprintf(stderr, "BL96 GTK3 button press corner=%d\n", popup_index);
    open_next_popup(event);
    return TRUE;
}

static gboolean on_windowed_button_press(GtkWidget *widget, GdkEventButton *event, gpointer data) {
    (void)widget;
    (void)data;
    if (!windowed_corner) return FALSE;
    if (trigger_event) gdk_event_free(trigger_event);
    trigger_event = gdk_event_copy((GdkEvent *)event);
    open_next_popup(NULL);
    return TRUE;
}

static void on_activate(GtkApplication *app, gpointer user_data) {
    (void)user_data;
    GtkWidget *window = gtk_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(window), "BL96 GTK3 Menu Test");
    gtk_window_set_default_size(GTK_WINDOW(window), 400, 300);

    /* Apply CSS so menu items have a known background colour (#33aa33 green). */
    GtkCssProvider *provider = gtk_css_provider_new();
    const char *css =
        "window { background-color: #222222; }"
        "menu, menuitem { background-color: #33aa33; color: #ffffff; }"
        "button { background-color: #444444; color: #ffffff; }";
    gtk_css_provider_load_from_data(provider, css, -1, NULL);
    GdkScreen *screen = gdk_screen_get_default();
    gtk_style_context_add_provider_for_screen(screen,
        GTK_STYLE_PROVIDER(provider), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);

    GtkWidget *grid = gtk_grid_new();
    gtk_container_add(GTK_CONTAINER(window), grid);

    /* Four buttons at corners: TL, TR, BL, BR. */
    const char *labels[] = {"TL", "TR", "BL", "BR"};
    int positions[][2] = {{0, 0}, {1, 0}, {0, 1}, {1, 1}};
    for (int i = 0; i < 4; i++) {
        buttons[i] = gtk_button_new_with_label(labels[i]);
        g_signal_connect(buttons[i], "button-press-event", G_CALLBACK(open_from_button), NULL);
        g_signal_connect(buttons[i], "button-press-event", G_CALLBACK(on_windowed_button_press), NULL);
        gtk_widget_set_hexpand(buttons[i], TRUE);
        gtk_widget_set_vexpand(buttons[i], TRUE);
        gtk_grid_attach(GTK_GRID(grid), buttons[i], positions[i][0], positions[i][1], 1, 1);
        if (getenv("BL96_CLICK_ONLY"))
            g_signal_connect(buttons[i], "button-press-event", G_CALLBACK(click_menu), GINT_TO_POINTER(i));
    }

    if (getenv("BL96_CORNER")) {
        popup_index = atoi(getenv("BL96_CORNER"));
        if (!getenv("BL96_FLOATING")) gtk_window_fullscreen(GTK_WINDOW(window));
    }
    const char *windowed = getenv("BL96_WINDOWED_CORNER");
    if (windowed) {
        popup_index = atoi(windowed);
        if (popup_index < 0 || popup_index > 3) exit(2);
        windowed_corner = TRUE;
    }
    gtk_widget_show_all(window);
    printf("BL96_GTK3_READY\n");
    fflush(stdout);

    /* Start auto-opening menus 500ms after map, one every 300ms. */
    const char *corner = getenv("BL96_SINGLE_CORNER");
    if (corner) {
        popup_index = atoi(corner);
        if (popup_index < 0 || popup_index >= 4) exit(2);
        single_corner = TRUE;
    } else if (controlled) {
        GIOChannel *input = g_io_channel_unix_new(0);
        g_io_add_watch(input, G_IO_IN, on_trigger, NULL);
        g_io_channel_unref(input);
    } else if (!getenv("BL96_CLICK_ONLY") && !windowed_corner) {
        g_timeout_add(500, open_next_popup, NULL);
    }
}

int main(int argc, char **argv) {
    const char *corner = getenv("BL96_CONTROLLED_CORNER");
    if (corner) {
        popup_index = atoi(corner);
        if (popup_index < 0 || popup_index > 3) return 2;
        controlled = TRUE;
    }
    GtkApplication *app = gtk_application_new(
        "com.sankasi.bl96gtk3", G_APPLICATION_DEFAULT_FLAGS);
    g_signal_connect(app, "activate", G_CALLBACK(on_activate), NULL);
    int status = g_application_run(G_APPLICATION(app), argc, argv);
    g_object_unref(app);
    return status;
}