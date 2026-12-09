#include <QApplication>
#include <QBuffer>
#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QIcon>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMainWindow>
#include <QMimeDatabase>
#include <QObject>
#include <QProcess>
#include <QStandardPaths>
#include <QUrl>
#include <QWebChannel>
#include <QWebEnginePage>
#include <QWebEngineProfile>
#include <QWebEngineSettings>
#include <QWebEngineUrlRequestJob>
#include <QWebEngineUrlScheme>
#include <QWebEngineUrlSchemeHandler>
#include <QWebEngineView>

#include <cstdlib>
#include <unistd.h>
#include <vector>

namespace {

struct AppPaths {
    QString appDir;
    QString webDir;
    QString sharedDir;
    QString sdkDir;
};

AppPaths resolveAppPaths(const QString &exePath) {
    const QFileInfo exeInfo(exePath);
    const QDir binDir = exeInfo.absoluteDir();

    const QString envAppDir = qEnvironmentVariable("YUOS_WORKSPACE_APP_DIR");
    if (!envAppDir.isEmpty() && QFileInfo::exists(envAppDir + "/main.py")) {
        const QDir root(envAppDir);
        const QString packagedWeb = root.filePath("web");
        if (QFileInfo::exists(packagedWeb + "/index.html")) {
            return {root.absolutePath(), packagedWeb, packagedWeb + "/shared", "/usr/lib/yuos/python"};
        }
        const QDir prodDir(root.filePath("../.."));
        const QDir repoDir(prodDir.filePath("../.."));
        return {
            root.absolutePath(),
            prodDir.filePath("web"),
            repoDir.filePath("shared/web"),
            repoDir.filePath("yuos-sdk/python/src"),
        };
    }

    // Packaged layout: /usr/lib/yuos/apps/workspace/bin/yuos-workspace
    const QDir pkgDir(binDir.filePath(".."));
    if (QFileInfo::exists(pkgDir.filePath("main.py"))) {
        const QString webDir = pkgDir.filePath("web");
        return {
            pkgDir.absolutePath(),
            webDir,
            webDir + "/shared",
            "/usr/lib/yuos/python",
        };
    }

    // Local development build fallback inside yuos-app/build/...
    QDir probe = binDir;
    for (int i = 0; i < 6; ++i) {
        if (QFileInfo::exists(probe.filePath("products/workspace/apps/workspace/main.py"))) {
            return {
                probe.filePath("products/workspace/apps/workspace"),
                probe.filePath("products/workspace/web"),
                probe.filePath("shared/web"),
                probe.filePath("yuos-sdk/python/src"),
            };
        }
        if (!probe.cdUp()) {
            break;
        }
    }

    return {
        "/usr/lib/yuos/apps/workspace",
        "/usr/lib/yuos/apps/workspace/web",
        "/usr/lib/yuos/apps/workspace/web/shared",
        "/usr/lib/yuos/python",
    };
}

QString buildPythonPath(const AppPaths &paths) {
    QStringList parts;
    parts << paths.appDir;
    if (QFileInfo(paths.sdkDir).isDir()) {
        parts << paths.sdkDir;
    }
    if (QFileInfo("/usr/lib/yuos/python").isDir() && !parts.contains("/usr/lib/yuos/python")) {
        parts << "/usr/lib/yuos/python";
    }
    const QString inherited = qEnvironmentVariable("PYTHONPATH");
    if (!inherited.isEmpty()) {
        parts << inherited;
    }
    return parts.join(':');
}

[[noreturn]] void execMcpServer(const char *argv0) {
    char resolved[4096];
    ssize_t n = ::readlink("/proc/self/exe", resolved, sizeof(resolved) - 1);
    const QString exePath = (n > 0) ? QString::fromUtf8(resolved, n) : QString::fromLocal8Bit(argv0);
    const AppPaths paths = resolveAppPaths(exePath);
    const QByteArray pyPath = buildPythonPath(paths).toUtf8();
    ::setenv("PYTHONPATH", pyPath.constData(), 1);
    ::setenv("PYTHONDONTWRITEBYTECODE", "1", 1);
    ::setenv("PYTHONNOUSERSITE", "1", 1);

    const QByteArray appDirBytes = paths.appDir.toUtf8();
    if (::chdir(appDirBytes.constData()) != 0) {
        std::exit(1);
    }

    const QByteArray script = (paths.appDir + "/server.py").toUtf8();
    const char *pythonBin = "/usr/bin/python3";
    char *const args[] = {
        const_cast<char *>(pythonBin),
        const_cast<char *>("-B"),
        const_cast<char *>(script.constData()),
        nullptr,
    };
    ::execv(pythonBin, args);
    std::exit(127);
}

QByteArray buildClientJs(const QString &manifestPath) {
    QByteArray channelScript;
    QFile qrcFile(":/qtwebchannel/qwebchannel.js");
    if (qrcFile.open(QIODevice::ReadOnly)) {
        channelScript = qrcFile.readAll();
    }

    QByteArray toolsJson = "[]";
    QFile manifestFile(manifestPath);
    if (manifestFile.open(QIODevice::ReadOnly)) {
        const QJsonDocument doc = QJsonDocument::fromJson(manifestFile.readAll());
        const QJsonArray tools = doc.object().value("mcp").toObject().value("tools").toArray();
        toolsJson = QJsonDocument(tools).toJson(QJsonDocument::Compact);
    }

    QByteArray shim;
    shim.append(channelScript);
    shim.append("\n(function() {\n"
                "  'use strict';\n"
                "  const tools = ");
    shim.append(toolsJson);
    shim.append(";\n"
                "  const appMeta = Object.freeze({ id: 'workspace', name: 'Workspace', tools });\n"
                "  const pending = new Map();\n"
                "  let seq = 0;\n"
                "  let bridgeObj = null;\n"
                "  const ready = new Promise((resolve, reject) => {\n"
                "    if (typeof QWebChannel === 'undefined' || !window.qt || !window.qt.webChannelTransport) {\n"
                "      reject(new Error('Native Workspace WebChannel is unavailable'));\n"
                "      return;\n"
                "    }\n"
                "    new QWebChannel(window.qt.webChannelTransport, (channel) => {\n"
                "      bridgeObj = channel.objects.workspaceBridge;\n"
                "      bridgeObj.settled.connect((id, ok, payload) => {\n"
                "        const entry = pending.get(id);\n"
                "        if (!entry) return;\n"
                "        pending.delete(id);\n"
                "        if (!ok) {\n"
                "          entry.reject(new Error(payload || 'Workspace call failed'));\n"
                "          return;\n"
                "        }\n"
                "        try { entry.resolve(JSON.parse(payload)); }\n"
                "        catch (e) { entry.reject(e); }\n"
                "      });\n"
                "      resolve(appMeta);\n"
                "    });\n"
                "  });\n"
                "  async function call(name, args) {\n"
                "    await ready;\n"
                "    const id = 'req-' + (++seq);\n"
                "    return new Promise((resolve, reject) => {\n"
                "      pending.set(id, { resolve, reject });\n"
                "      bridgeObj.invoke(id, String(name), JSON.stringify(args || {}));\n"
                "    });\n"
                "  }\n"
                "  function tool(app, name) {\n"
                "    return (app && app.tools || tools).find(t => t.name === name || t.command === name) || null;\n"
                "  }\n"
                "  window.YuOsApp = Object.freeze({ ready, call, tool, unwrap: (v) => v });\n"
                "})();\n");
    return shim;
}

class WorkspaceSchemeHandler final : public QWebEngineUrlSchemeHandler {
public:
    WorkspaceSchemeHandler(AppPaths paths, QObject *parent = nullptr)
        : QWebEngineUrlSchemeHandler(parent),
          m_paths(std::move(paths)),
          m_clientJs(buildClientJs(m_paths.appDir + "/app.json")) {}

    void requestStarted(QWebEngineUrlRequestJob *job) override {
        QString rel = job->requestUrl().path();
        while (rel.startsWith('/')) {
            rel.remove(0, 1);
        }
        if (rel.isEmpty()) {
            rel = "index.html";
        }
        if (rel.split('/').contains("..")) {
            job->fail(QWebEngineUrlRequestJob::RequestDenied);
            return;
        }
        if (rel == "shared/client.js") {
            replyBytes(job, "text/javascript; charset=utf-8", m_clientJs);
            return;
        }

        const QString base = rel.startsWith("shared/") ? m_paths.sharedDir : m_paths.webDir;
        const QString sub = rel.startsWith("shared/") ? rel.mid(7) : rel;
        const QString fullPath = QDir(base).filePath(sub);
        QFile file(fullPath);
        if (!file.exists() || !file.open(QIODevice::ReadOnly)) {
            job->fail(QWebEngineUrlRequestJob::UrlNotFound);
            return;
        }
        const QByteArray body = file.readAll();
        QByteArray mime = "application/octet-stream";
        if (fullPath.endsWith(".html")) mime = "text/html; charset=utf-8";
        else if (fullPath.endsWith(".css")) mime = "text/css; charset=utf-8";
        else if (fullPath.endsWith(".js")) mime = "text/javascript; charset=utf-8";
        else if (fullPath.endsWith(".svg")) mime = "image/svg+xml";
        else if (fullPath.endsWith(".json")) mime = "application/json; charset=utf-8";
        else {
            mime = m_mimeDb.mimeTypeForFile(fullPath).name().toUtf8();
        }
        replyBytes(job, mime, body);
    }

private:
    static void replyBytes(QWebEngineUrlRequestJob *job, const QByteArray &mime, const QByteArray &data) {
        auto *buf = new QBuffer(job);
        buf->setData(data);
        buf->open(QIODevice::ReadOnly);
        job->reply(mime, buf);
    }

    AppPaths m_paths;
    QByteArray m_clientJs;
    QMimeDatabase m_mimeDb;
};

} // namespace

class WorkspaceBridge final : public QObject {
    Q_OBJECT
public:
    WorkspaceBridge(const AppPaths &paths, const QStringList &initialFiles, QObject *parent = nullptr)
        : QObject(parent) {
        QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
        env.insert("PYTHONPATH", buildPythonPath(paths));
        env.insert("PYTHONDONTWRITEBYTECODE", "1");
        env.insert("PYTHONNOUSERSITE", "1");
        env.insert("PYTHONUNBUFFERED", "1");
        if (!initialFiles.isEmpty()) {
            QJsonArray arr;
            for (const QString &f : initialFiles) {
                arr.append(f);
            }
            env.insert("YUOS_INITIAL_FILES", QString::fromUtf8(QJsonDocument(arr).toJson(QJsonDocument::Compact)));
        }
        m_worker.setProcessEnvironment(env);
        m_worker.setWorkingDirectory(paths.appDir);
        connect(&m_worker, &QProcess::readyReadStandardOutput, this, &WorkspaceBridge::onStdout);
        connect(&m_worker, &QProcess::readyReadStandardError, this, [this]() {
            m_stderr.append(m_worker.readAllStandardError());
            if (m_stderr.size() > 4096) {
                m_stderr = m_stderr.right(4096);
            }
        });
        m_worker.start("/usr/bin/python3", {"-B", "-u", paths.appDir + "/main.py", "--stdio-bridge"});
    }

    ~WorkspaceBridge() override {
        if (m_worker.state() != QProcess::NotRunning) {
            m_worker.closeWriteChannel();
            if (!m_worker.waitForFinished(1500)) {
                m_worker.terminate();
                m_worker.waitForFinished(500);
            }
        }
    }

    Q_INVOKABLE void invoke(const QString &id, const QString &name, const QString &argsJson) {
        if (m_worker.state() != QProcess::Running) {
            const QString detail = QString::fromUtf8(m_stderr).trimmed();
            emit settled(id, false, detail.isEmpty() ? "Workspace backend process is not running" : detail);
            return;
        }
        QJsonObject envelope;
        envelope.insert("id", id);
        envelope.insert("name", name);
        const QJsonDocument parsedArgs = QJsonDocument::fromJson(argsJson.toUtf8());
        envelope.insert("args", parsedArgs.isObject() ? parsedArgs.object() : QJsonObject());
        QByteArray line = QJsonDocument(envelope).toJson(QJsonDocument::Compact);
        line.append('\n');
        m_worker.write(line);
    }

signals:
    void settled(const QString &id, bool ok, const QString &payload);

private slots:
    void onStdout() {
        m_buffer.append(m_worker.readAllStandardOutput());
        int nl = -1;
        while ((nl = m_buffer.indexOf('\n')) >= 0) {
            const QByteArray line = m_buffer.left(nl).trimmed();
            m_buffer.remove(0, nl + 1);
            if (line.isEmpty()) {
                continue;
            }
            const QJsonDocument doc = QJsonDocument::fromJson(line);
            if (!doc.isObject()) {
                continue;
            }
            const QJsonObject obj = doc.object();
            const QString id = obj.value("id").toString();
            const bool ok = obj.value("ok").toBool();
            if (ok) {
                const QByteArray resJson = QJsonDocument(obj.value("result").toObject()).toJson(QJsonDocument::Compact);
                emit settled(id, true, QString::fromUtf8(resJson));
            } else {
                emit settled(id, false, obj.value("error").toString("Workspace request failed"));
            }
        }
    }

private:
    QProcess m_worker;
    QByteArray m_buffer;
    QByteArray m_stderr;
};

int main(int argc, char *argv[]) {
    if (qEnvironmentVariable("YUOS_MCP_SERVER") == "1") {
        execMcpServer(argc > 0 ? argv[0] : "yuos-workspace");
    }

    // Strip the leading --gui selector forwarded by the Yu OS GUI Host.
    std::vector<char *> filteredArgv;
    filteredArgv.reserve(static_cast<size_t>(argc) + 1);
    QStringList initialFiles;
    if (argc > 0) {
        filteredArgv.push_back(argv[0]);
    }
    for (int i = 1; i < argc; ++i) {
        const QString arg = QString::fromLocal8Bit(argv[i]);
        if (i == 1 && arg == "--gui") {
            continue;
        }
        if (arg.startsWith('/')) {
            initialFiles.append(arg);
        } else if (arg.startsWith("file://")) {
            initialFiles.append(QUrl(arg).toLocalFile());
        }
        filteredArgv.push_back(argv[i]);
    }
    const QByteArray envArgsJson = qgetenv("YUOS_ARGS_JSON");
    if (!envArgsJson.isEmpty()) {
        const QJsonDocument doc = QJsonDocument::fromJson(envArgsJson);
        if (doc.isArray()) {
            for (const QJsonValue &v : doc.array()) {
                const QString s = v.toString();
                if (s.startsWith('/') && !initialFiles.contains(s)) {
                    initialFiles.append(s);
                }
            }
        }
    }
    filteredArgv.push_back(nullptr);
    int qtArgc = static_cast<int>(filteredArgv.size()) - 1;

    // Yu OS already confines GUI apps inside bubblewrap + seccomp, where nested
    // user/mount namespaces are denied. Disable Chromium's inner sandbox cleanly.
    qputenv("QTWEBENGINE_DISABLE_SANDBOX", "1");
    QByteArray flags = qgetenv("QTWEBENGINE_CHROMIUM_FLAGS");
    if (!flags.contains("--no-sandbox")) {
        if (!flags.isEmpty()) flags.append(' ');
        flags.append("--no-sandbox --disable-features=TranslateUI");
        qputenv("QTWEBENGINE_CHROMIUM_FLAGS", flags);
    }

    QWebEngineUrlScheme scheme("yuos-workspace");
    scheme.setSyntax(QWebEngineUrlScheme::Syntax::Host);
    scheme.setDefaultPort(QWebEngineUrlScheme::PortUnspecified);
    scheme.setFlags(
        QWebEngineUrlScheme::SecureScheme |
        QWebEngineUrlScheme::LocalScheme |
        QWebEngineUrlScheme::LocalAccessAllowed |
        QWebEngineUrlScheme::CorsEnabled |
        QWebEngineUrlScheme::FetchApiAllowed
    );
    QWebEngineUrlScheme::registerScheme(scheme);

    QApplication app(qtArgc, filteredArgv.data());
    QCoreApplication::setApplicationName("Workspace");
    QGuiApplication::setApplicationDisplayName("Workspace");
    QGuiApplication::setDesktopFileName("com.yuos.Workspace");

    const AppPaths paths = resolveAppPaths(QCoreApplication::applicationFilePath());
    const QString iconCandidate = paths.appDir + "/resources/usr/share/icons/hicolor/scalable/apps/com.yuos.Workspace.svg";
    if (QFileInfo::exists(iconCandidate)) {
        app.setWindowIcon(QIcon(iconCandidate));
    } else {
        app.setWindowIcon(QIcon::fromTheme("com.yuos.Workspace"));
    }

    QString dataRoot = qEnvironmentVariable("YUOS_DATA_DIR");
    if (dataRoot.isEmpty()) {
        const QString xdg = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
        dataRoot = xdg + "/yuos-dev/apps/workspace";
    }
    QDir().mkpath(dataRoot + "/web-profile");

    auto *profile = new QWebEngineProfile("workspace", &app);
    profile->setPersistentStoragePath(dataRoot + "/web-profile");
    profile->setCachePath(dataRoot + "/web-cache");
    profile->setHttpCacheType(QWebEngineProfile::MemoryHttpCache);
    auto *schemeHandler = new WorkspaceSchemeHandler(paths, profile);
    profile->installUrlSchemeHandler("yuos-workspace", schemeHandler);

    WorkspaceBridge bridge(paths, initialFiles);

    QMainWindow window;
    window.setWindowTitle("Workspace");
    window.resize(1440, 900);
    window.setMinimumSize(860, 560);

    auto *view = new QWebEngineView(&window);
    auto *page = new QWebEnginePage(profile, view);
    page->setBackgroundColor(QColor(0xf2, 0xf4, 0xf7));
    page->settings()->setAttribute(QWebEngineSettings::LocalContentCanAccessRemoteUrls, false);
    page->settings()->setAttribute(QWebEngineSettings::JavascriptCanAccessClipboard, true);

    auto *channel = new QWebChannel(page);
    channel->registerObject("workspaceBridge", &bridge);
    page->setWebChannel(channel);

    view->setPage(page);
    view->setContextMenuPolicy(Qt::NoContextMenu);
    window.setCentralWidget(view);

    view->load(QUrl("yuos-workspace://app/index.html"));
    window.show();

    return app.exec();
}

#include "main.moc"
