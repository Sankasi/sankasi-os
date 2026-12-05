/* Real Qt6 QMenu client for BL96 windowed edge/pixel regressions. */
#include <QApplication>
#include <QMainWindow>
#include <QWidget>
#include <QGridLayout>
#include <QPushButton>
#include <QSizePolicy>
#include <QMenu>
#include <QTimer>
#include <cstdlib>

class WindowedMenuTest : public QMainWindow {
public:
    explicit WindowedMenuTest(int corner) {
        setWindowTitle("BL96 Qt6 Windowed Menu Test");
        resize(400, 300);
        setStyleSheet(
            "QMainWindow { background-color: #222222; }"
            "QMenu { background-color: #cc5500; color: #ffffff; }"
            "QMenu::item:selected { background-color: #ff7722; }"
            "QPushButton { background-color: #444444; color: #ffffff; padding: 20px; }");
        QWidget *central = new QWidget(this);
        QGridLayout *grid = new QGridLayout(central);
        const char *labels[] = {"TL", "TR", "BL", "BR"};
        QPushButton *buttons[4];
        for (int index = 0; index < 4; ++index) {
            buttons[index] = new QPushButton(labels[index]);
            buttons[index]->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
            grid->addWidget(buttons[index], index / 2, index % 2);
        }
        setCentralWidget(central);
        QPushButton *button = buttons[corner];
        QTimer::singleShot(500, this, [this, button, corner]() {
            QMenu *menu = new QMenu(this);
            for (int item = 0; item < 5; ++item)
                menu->addAction(QString("Qt6 Item %1-%2").arg(corner).arg(item + 1));
            QPoint anchor(corner % 2 ? button->width() - 1 : 0,
                          corner >= 2 ? button->height() - 1 : 0);
            menu->popup(button->mapToGlobal(anchor));
        });
    }
};

int main(int argc, char **argv) {
    const char *requested = std::getenv("BL96_WINDOWED_CORNER");
    int corner = requested ? std::atoi(requested) : 0;
    if (corner < 0 || corner > 3) return 2;
    QApplication application(argc, argv);
    WindowedMenuTest window(corner);
    window.show();
    return application.exec();
}
