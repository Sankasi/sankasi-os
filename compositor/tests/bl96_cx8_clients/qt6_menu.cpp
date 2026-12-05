/* BL96: real QMenu opened by a click at the requested window corner. */
#include <QApplication>
#include <QMainWindow>
#include <QWidget>
#include <QGridLayout>
#include <QPushButton>
#include <QMenu>
#include <QSizePolicy>

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    if (!qEnvironmentVariableIsSet("BL96_CX8_CLICK_CORNER")) return 2;
    const int corner = qEnvironmentVariableIntValue("BL96_CX8_CLICK_CORNER");
    if (corner < 0 || corner > 3) return 2;
    QMainWindow window;
    window.setWindowTitle("BL96 Qt6 Menu Test");
    window.setWindowFlag(Qt::FramelessWindowHint);
    window.resize(400, 300);
    window.setStyleSheet(
        "QMainWindow { background-color: #222222; }"
        "QMenu { background-color: #cc5500; color: #ffffff; }"
        "QMenu::item:selected { background-color: #ff7722; }"
        "QPushButton { background-color: #444444; color: #ffffff; padding: 20px; }");
    QWidget *central = new QWidget(&window);
    QGridLayout *grid = new QGridLayout(central);
    const char *labels[] = {"TL", "TR", "BL", "BR"};
    for (int i = 0; i < 4; i++) {
        QPushButton *button = new QPushButton(labels[i]);
        button->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
        grid->addWidget(button, i / 2, i % 2);
        if (i == corner) QObject::connect(button, &QPushButton::clicked, &window, [&window, corner]() {
            QMenu *menu = new QMenu(&window);
            for (int j = 0; j < 5; j++) menu->addAction(QString("Qt6 Click Item %1").arg(j));
            menu->popup(window.mapToGlobal(QPoint(corner % 2 ? window.width() - 1 : 0,
                                                  corner / 2 ? window.height() - 1 : 0)));
        });
    }
    window.setCentralWidget(central);
    window.show();
    return app.exec();
}
