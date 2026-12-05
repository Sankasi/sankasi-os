/* BL96: minimal Qt6 app that auto-opens a QMenu at each of four corners.
 *
 * Creates a window with four corner buttons. After the window is shown,
 * a timer fires once per button (300ms apart) to open a menu at that button.
 * Each menu has items with a known background colour (#cc5500 orange) so the
 * compositor integration test can detect popup pixels.
 * BL96_SINGLE_CORNER selects one corner and waits for a real button press.
 * Prints BL96_QT6_READY after the window is presented.
 */
#include <QApplication>
#include <QMainWindow>
#include <QWidget>
#include <QGridLayout>
#include <QPushButton>
#include <QMenu>
#include <QAction>
#include <QTimer>
#include <QSocketNotifier>
#include <unistd.h>
#include <cstdio>
#include <cstdlib>

class MenuTestWindow : public QMainWindow {
    Q_OBJECT
public:
    MenuTestWindow() {
        setWindowTitle("BL96 Qt6 Menu Test");
        resize(400, 300);

        /* Apply stylesheet so menu items have a known background colour
         * (#cc5500 orange) that the compositor test can detect. */
        setStyleSheet(
            "QMainWindow { background-color: #222222; }"
            "QMenu { background-color: #cc5500; color: #ffffff; }"
            "QMenu::item:selected { background-color: #ff7722; }"
            "QPushButton { background-color: #444444; color: #ffffff; padding: 20px; }"
        );

        QWidget *central = new QWidget(this);
        QGridLayout *grid = new QGridLayout(central);

        const char *labels[] = {"TL", "TR", "BL", "BR"};
        int positions[][2] = {{0, 0}, {1, 0}, {0, 1}, {1, 1}};
        for (int i = 0; i < 4; i++) {
            QPushButton *btn = new QPushButton(labels[i]);
            btn->setObjectName(QString("btn_%1").arg(i));
            grid->addWidget(btn, positions[i][1], positions[i][0]);
            m_buttons[i] = btn;
            if (qEnvironmentVariableIsSet("BL96_CLICK_ONLY"))
                connect(btn, &QPushButton::clicked, this, [this, i]() { openClickedMenu(i); });
        }

        setCentralWidget(central);
    }

    void openMenuAtCorner(int i, bool controlled) {
        QMenu *menu = new QMenu(this);
        for (int j = 0; j < 5; j++) {
            menu->addAction(QString("Qt6 Item %1-%2").arg(i).arg(j + 1));
        }
        QPushButton *btn = m_buttons[i];
        QPoint point(0, btn->height());
        if (controlled) {
            point = QPoint(i % 2 ? btn->width() - 1 : 0, i >= 2 ? btn->height() - 1 : 0);
        }
        menu->popup(btn->mapToGlobal(point));
    }

    void startAutoPopups() {
        if (qEnvironmentVariableIsSet("BL96_WINDOWED_CORNER")) {
            const int corner = qEnvironmentVariableIntValue("BL96_WINDOWED_CORNER");
            QTimer::singleShot(2000, this, [this, corner]() {
                QMenu *menu = new QMenu(this);
                for (int j = 0; j < 5; j++)
                    menu->addAction(QString("Qt6 Windowed Item %1").arg(j));
                const QPoint edge((corner & 1) ? width() - 1 : 0,
                                  (corner & 2) ? height() - 1 : 0);
                menu->popup(mapToGlobal(edge));
                if (qEnvironmentVariableIsSet("BL96_REPAINT")) {
                    auto *input = new QSocketNotifier(STDIN_FILENO, QSocketNotifier::Read, menu);
                    connect(input, &QSocketNotifier::activated, menu, [menu, input]() {
                        char trigger;
                        input->setEnabled(false);
                        if (::read(STDIN_FILENO, &trigger, 1) == 1)
                            menu->setStyleSheet("QMenu, QMenu::item:selected { background-color: #2255cc; color: #ffffff; }");
                    });
                }
            });
            return;
        }
        if (qEnvironmentVariableIsSet("BL96_CLICK_ONLY")) return;
        if (qEnvironmentVariableIsSet("BL96_CONTROLLED_CORNER")) {
            const int corner = qEnvironmentVariableIntValue("BL96_CONTROLLED_CORNER");
            if (corner < 0 || corner > 3) { QApplication::exit(2); return; }
            auto *input = new QSocketNotifier(STDIN_FILENO, QSocketNotifier::Read, this);
            connect(input, &QSocketNotifier::activated, this, [this, input, corner]() {
                char trigger;
                input->setEnabled(false);
                if (::read(STDIN_FILENO, &trigger, 1) == 1) openMenuAtCorner(corner, true);
            });
            return;
        }

        if (qEnvironmentVariableIsSet("BL96_CORNER")) {
            const int corner = qEnvironmentVariableIntValue("BL96_CORNER");
            QTimer::singleShot(500, this, [this, corner]() {
                QMenu *menu = new QMenu(this);
                for (int j = 0; j < 5; j++) {
                    QAction *action = menu->addAction(QString("Qt6 Edge Item %1").arg(j));
                    connect(action, &QAction::triggered, menu, [j]() {
                        const auto path = qgetenv("BL96_ACTION_FILE");
                        if (!path.isEmpty()) {
                            FILE *out = fopen(path.constData(), "w");
                            if (out) { fprintf(out, "%d", j); fclose(out); }
                        }
                    });
                }
                const QPoint edge((corner & 1) ? width() - 1 : 0,
                                  (corner & 2) ? height() - 1 : 0);
                menu->popup(mapToGlobal(edge));
                if (qEnvironmentVariableIntValue("BL96_DISMISS_ESCAPE") == 0)
                    QTimer::singleShot(1200, menu, &QObject::deleteLater);
            });
            return;
        }
        /* Open one menu per corner, 300ms apart, starting 500ms after show. */
        const char *corner = std::getenv("BL96_SINGLE_CORNER");
        const int selected = corner ? std::atoi(corner) : -1;
        if (corner && (selected < 0 || selected >= 4)) std::exit(2);
        for (int i = 0; i < 4; i++) {
            if (corner && i != selected) continue;
            auto openMenu = [this, i, corner]() {
                QMenu *menu = new QMenu(this);
                for (int j = 0; j < 5; j++) {
                    menu->addAction(QString("Qt6 Item %1-%2").arg(i).arg(j + 1));
                }
                QPushButton *btn = m_buttons[i];
                /* Use popup() not exec() — popup() is non-blocking and creates
                 * an xdg_popup surface immediately without entering a local
                 * event loop that would block the compositor handshake. */
                QPoint anchor(0, btn->height());
                if (corner) {
                    const QSize size = menu->sizeHint();
                    anchor = QPoint(i % 2 == 0 ? -size.width() : btn->width(),
                                    i < 2 ? -size.height() : btn->height());
                }
                menu->popup(btn->mapToGlobal(anchor));
            };
            if (corner) {
                connect(m_buttons[i], &QPushButton::pressed, this, openMenu);
            } else {
                QTimer::singleShot(500 + i * 300, this, openMenu);
            }
        }
    }

    void openClickedMenu(int corner) {
        QMenu *menu = new QMenu(this);
        for (int j = 0; j < 5; j++)
            menu->addAction(QString("Qt6 Click Item %1-%2").arg(corner).arg(j + 1));
        QPushButton *button = m_buttons[corner];
        menu->popup(button->mapToGlobal(QPoint(0, button->height())));
    }

private:
    QPushButton *m_buttons[4] = {};
};

#include "qt6_menu.moc"

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    MenuTestWindow w;
    if (qEnvironmentVariableIsSet("BL96_CORNER") && !qEnvironmentVariableIsSet("BL96_FLOATING")) w.showFullScreen();
    else w.show();
    printf("BL96_QT6_READY\n");
    fflush(stdout);
    w.startAutoPopups();
    return app.exec();
}