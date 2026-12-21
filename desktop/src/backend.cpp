#include "backend.h"

#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJSValue>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

#include <QProcess>
#include <QStandardPaths>
#include <QTimer>

#include "daemonclient.h"
#include "filepicker.h"
#include "kitwriter.h"

Backend::Backend(DaemonClient *daemon, QObject *parent, const QString &promptId)
    : QObject(parent), m_daemon(daemon), m_promptId(promptId) {
    connect(m_daemon, &DaemonClient::notification, this, &Backend::onNotification);
    m_strengthTimer = new QTimer(this);
    m_strengthTimer->setSingleShot(true);
    m_strengthTimer->setInterval(150);
    connect(m_strengthTimer, &QTimer::timeout, this, [this] {
        const int seq = ++m_strengthSeq;
        const QJsonObject params{{"password", m_strengthPassword}, {"context", QJsonArray::fromStringList(m_strengthContext)}};
        m_strengthPassword.clear();
        m_daemon->call("strength", params, [this, seq](const QJsonValue &r, const QString &error, int) {
            // Uma resposta antiga, de antes da última tecla, não vale mais.
            if (seq != m_strengthSeq || !error.isEmpty())
                return;
            m_draftStrength = r.toObject().toVariantMap();
            emit draftStrengthChanged();
        });
    });
    m_totpTimer = new QTimer(this);
    m_totpTimer->setInterval(1000);
    connect(m_totpTimer, &QTimer::timeout, this, [this] {
        if (m_totpCode.isEmpty()) {
            m_totpTimer->stop();
            return;
        }
        if (--m_totpRemaining <= 0)
            refreshTotp();
        else
            emit totpChanged();
    });
    connect(m_daemon, &DaemonClient::connectedChanged, this, [this] {
        emit connectedChanged();
        if (m_daemon->isConnected())
            refreshStatus();
        else
            m_ownPromptLoaded = false; // a restarted daemon may have dropped it
    });
    refreshStatus();
    // Not connected shortly after start: try to start the service once, and
    // keep the reason in the window if that fails.
    QTimer::singleShot(1500, this, [this] {
        if (!m_daemon->isConnected())
            tryStartDaemon();
    });
}

void Backend::tryStartDaemon() {
    if (m_triedStart)
        return;
    m_triedStart = true;
    auto *p = new QProcess(this);
    connect(p, &QProcess::finished, this, [this, p](int code, QProcess::ExitStatus) {
        if (code != 0) {
            const QString out = QString::fromUtf8(p->readAllStandardError()).trimmed();
            m_daemonStartError = out.isEmpty() ? tr("systemctl exited with code %1").arg(code) : out;
            emit connectedChanged();
        }
        p->deleteLater();
    });
    connect(p, &QProcess::errorOccurred, this, [this, p](QProcess::ProcessError) {
        m_daemonStartError = tr("Could not run systemctl: %1").arg(p->errorString());
        emit connectedChanged();
    });
    p->start("systemctl", {"--user", "start", "omapasswd.socket"});
}

bool Backend::connected() const { return m_daemon->isConnected(); }

void Backend::setBusy(bool busy) {
    if (m_busy != busy) {
        m_busy = busy;
        emit busyChanged();
        if (!busy && m_closeWhenIdle)
            setPromptGone();
    }
}

void Backend::setError(const QString &error) {
    if (m_error != error) {
        m_error = error;
        emit errorChanged();
    }
}

void Backend::clearError() { setError({}); }

void Backend::call(const QString &method, const QJsonValue &params, std::function<void(const QJsonValue &)> onOk) {
    m_daemon->call(method, params, [this, onOk](const QJsonValue &result, const QString &error, int) {
        if (!error.isEmpty()) {
            setError(error);
            return;
        }
        onOk(result);
    });
}

void Backend::loadOwnPrompt() {
    if (m_ownPromptLoaded)
        return;
    m_daemon->call("prompt.get", QJsonObject{{"id", m_promptId}}, [this](const QJsonValue &r, const QString &error, int code) {
        if (!error.isEmpty()) {
            if (code == -32006) // NOT_FOUND: answered elsewhere, timed out, or another panel has it
                setPromptGone();
            return;
        }
        m_ownPromptLoaded = true;
        offerPrompt(r.toObject().toVariantMap(), true);
    });
}

void Backend::setPromptGone() {
    m_closeWhenIdle = false;
    // Another request may have queued up behind this one: it goes on screen.
    if (m_prompt.value("id").toString() == m_promptId)
        m_prompt = m_promptQueue.isEmpty() ? QVariantMap() : m_promptQueue.takeFirst();
    m_promptGone = m_prompt.isEmpty();
    emit promptChanged();
}

void Backend::refreshStatus() {
    // A `--prompt <id>` window shows its own request first, not whichever is
    // pending, and before the status, which waits for a running sync.
    if (!m_promptId.isEmpty())
        loadOwnPrompt();
    m_daemon->call("status", QJsonValue(), [this](const QJsonValue &r, const QString &error, int) {
        if (!error.isEmpty())
            return;
        const QJsonObject s = r.toObject();
        const bool wasLocked = m_locked;
        m_statusKnown = true;
        m_locked = s.value("locked").toBool(true);
        m_accountCount = s.value("accounts").toInt();
        m_swapOnDisk = s.value("swap_on_disk").toBool();
        m_screenLock = s.value("screen_lock_integration").toBool();
        m_extensionConnected = s.value("extension_connected").toBool();
        m_legacyExtension = s.value("legacy_extension").toBool();
        m_missingTools.clear();
        for (const auto &t : s.value("missing_tools").toArray())
            m_missingTools.append(t.toString());
        m_wayland = s.value("wayland").toBool(true);
        m_promotions = s.value("promotions").toArray().toVariantList();
        m_clockSkew = s.value("clock_skew").toInt();
        m_securityKey = s.value("security_key").toObject().toVariantMap();
        m_quickUnlock = s.value("quick_unlock").toBool();
        m_fingerprint = s.value("fingerprint").toBool();
        m_quickUnlockEnabled = s.value("quick_unlock_enabled").toBool();
        // A GUI aberta depois de uma sync em segundo plano não recebeu o evento.
        const qint64 lastSync = qint64(s.value("last_sync_at").toDouble());
        if (lastSync > m_lastSync) {
            m_lastSync = lastSync;
            emit syncChanged();
        }
        if (m_accountCount > 0 && m_accounts.size() != m_accountCount)
            m_daemon->call("accounts", QJsonValue(), [this](const QJsonValue &r, const QString &error, int) {
                if (!error.isEmpty())
                    return;
                m_accounts = r.toArray().toVariantList();
                emit stateChanged();
            });
        emit stateChanged();
        if (!m_locked && (wasLocked || m_vaults.isEmpty()))
            reloadAll();
        if (m_locked)
            dropDecrypted();
    });
    if (!m_promptId.isEmpty())
        return;
    m_daemon->call("prompt.pending", QJsonValue(), [this](const QJsonValue &r, const QString &error, int) {
        if (!error.isEmpty())
            return;
        for (const QJsonValue &p : r.toArray())
            offerPrompt(p.toObject().toVariantMap());
    });
}

void Backend::offerPrompt(const QVariantMap &prompt, bool front) {
    const QString id = prompt.value("id").toString();
    if (id.isEmpty() || m_prompt.value("id").toString() == id)
        return;
    // Unlocking has a panel of its own; the main window may be hidden in the tray.
    if (m_promptId.isEmpty() && prompt.value("kind").toString() == "unlock")
        return;
    for (const QVariantMap &queued : std::as_const(m_promptQueue))
        if (queued.value("id").toString() == id)
            return;
    if (m_prompt.isEmpty()) {
        m_prompt = prompt;
    } else if (front) {
        m_promptQueue.prepend(m_prompt);
        m_prompt = prompt;
    } else {
        m_promptQueue.append(prompt);
        return;
    }
    emit promptChanged();
}

void Backend::dropDecrypted() {
    // Nothing decrypted stays in the window once the vault locks.
    m_vaults.clear();
    m_items.clear();
    m_vaultItems.clear();
    m_found.clear();
    m_counts.clear();
    m_selected.clear();
    m_history.clear();
    m_trash.clear();
    m_generated.clear();
    m_totpCode.clear();
    m_totpTimer->stop();
    m_revealed = false;
    m_kit.clear();
    m_pairing.clear();
    m_devices.clear();
    m_integrity.clear();
    m_members.clear();
    m_pendingShares.clear();
    m_promotions.clear();
    m_securityKeys.clear();
    m_wifi.clear();
    m_watchtower.clear();
    m_backups.clear();
    m_strengthTimer->stop();
    m_strengthPassword.clear();
    ++m_strengthSeq;
    m_draftStrength.clear();
    emit draftStrengthChanged();
    emit backupsChanged();
    emit wifiChanged();
    emit watchtowerChanged();
    emit securityKeysChanged();
    emit membersChanged();
    emit pendingSharesChanged();
    emit kitChanged();
    emit pairingChanged();
    emit devicesChanged();
    emit integrityChanged();
    emit vaultsChanged();
    emit itemsChanged();
    emit selectedChanged();
    emit historyChanged();
    emit trashChanged();
    emit generatedChanged();
    emit totpChanged();
}

void Backend::onNotification(const QString &method, const QJsonValue &params) {
    if (method == "locked" || method == "account_locked") {
        if (method == "locked") {
            m_locked = true;
            emit stateChanged();
            dropDecrypted();
        }
        refreshStatus();
    } else if (method == "unlocked") {
        refreshStatus();
    } else if (method == "legacy_extension") {
        m_legacyExtension = true;
        emit stateChanged();
        emit legacyExtensionConnected();
        refreshStatus();
    } else if (method == "backups_changed") {
        if (!m_backups.isEmpty())
            loadBackups();
    } else if (method == "watchtower_changed") {
        if (!m_watchtower.isEmpty())
            loadWatchtower();
    } else if (method == "vaults_changed") {
        loadVaults();
        loadItems();
        if (!m_members.isEmpty())
            loadMembers(m_members.value("vault_id").toString());
    } else if (method == "synced") {
        // The worst state of any account wins: outdated > error > offline.
        QString state = "idle";
        for (const auto &a : params.toArray()) {
            const QJsonObject o = a.toObject();
            if (!o.contains("error"))
                continue;
            if (!o.value("outdated").toString().isEmpty()) {
                state = "outdated";
                m_requiredVersion = o.value("outdated").toString();
            } else if (state != "outdated" && !o.value("offline").toBool()) {
                state = "error";
            } else if (state == "idle") {
                state = "offline";
            }
        }
        m_syncState = state;
        if (state == "idle")
            m_lastSync = QDateTime::currentMSecsSinceEpoch();
        emit syncChanged();
        loadItems();
        // A sync can bring new shared vaults, removals and promotions.
        loadVaults();
        loadPendingShares();
        refreshStatus();
    } else if (method == "prompt") {
        // A second request waits behind the one on screen instead of replacing it.
        offerPrompt(params.toObject().toVariantMap());
    } else if (method == "prompt_closed" || method == "prompt_focus") {
        if (m_promptId.isEmpty() || params.toObject().value("id").toString() != m_promptId)
            return;
        if (method == "prompt_focus")
            emit promptFocusRequested();
        else if (m_busy)
            m_closeWhenIdle = true;
        else
            setPromptGone();
    } else if (method == "paired" || method == "pair_failed") {
        if (params.toObject().value("pairing_id").toString() == m_pairing.value("pairing_id").toString()) {
            m_pairing.insert("state", method == "paired" ? "paired" : "failed");
            m_pairing.insert("error", params.toObject().value("error").toString());
            emit pairingChanged();
            if (method == "paired")
                loadDevices();
        }
    } else if (method == "fork") {
        setError(tr("Integrity alert: the server showed different versions of a vault. Syncing for it is paused."));
    }
}

void Backend::reloadAll() {
    loadVaults();
    loadItems();
    loadPendingShares();
}

void Backend::loadVaults() {
    call("vaults", QJsonValue(), [this](const QJsonValue &r) {
        m_vaults = r.toArray().toVariantList();
        emit vaultsChanged();
    });
}

void Backend::loadItems() {
    if (m_locked)
        return;
    // A lista sem busca do cofre atual dá as contagens da barra lateral.
    QJsonObject listParams;
    if (!m_currentVault.isEmpty())
        listParams.insert("vault", m_currentVault);
    call("list", listParams, [this](const QJsonValue &r) {
        m_vaultItems = r.toArray().toVariantList();
        QVariantMap counts{{"all", m_vaultItems.size()}, {"favorites", 0}};
        for (const auto &i : std::as_const(m_vaultItems)) {
            const auto item = i.toMap();
            if (item.value("favorite").toBool())
                counts["favorites"] = counts.value("favorites").toInt() + 1;
            const QString kind = item.value("kind").toString();
            if (!kind.isEmpty())
                counts[kind] = counts.value(kind).toInt() + 1;
        }
        m_counts = counts;
        if (m_query.isEmpty()) {
            m_found = m_vaultItems;
            applyFilter();
        } else {
            emit itemsChanged();
        }
    });
    if (m_query.isEmpty())
        return;
    call("search", QJsonObject{{"query", m_query}}, [this](const QJsonValue &r) {
        QJsonArray list = r.toArray();
        if (!m_currentVault.isEmpty()) {
            QJsonArray filtered;
            for (const auto &i : list)
                if (i.toObject().value("vault_id").toString() == m_currentVault)
                    filtered.append(i);
            list = filtered;
        }
        m_found = list.toVariantList();
        applyFilter();
    });
}

void Backend::applyFilter() {
    if (m_filter == "all") {
        m_items = m_found;
    } else {
        m_items.clear();
        for (const auto &i : std::as_const(m_found)) {
            const auto item = i.toMap();
            if (m_filter == "favorites" ? item.value("favorite").toBool() : item.value("kind").toString() == m_filter)
                m_items.append(i);
        }
    }
    emit itemsChanged();
}

void Backend::setFilter(const QString &filter) {
    const QString f = filter.isEmpty() ? QStringLiteral("all") : filter;
    if (m_filter == f)
        return;
    m_filter = f;
    applyFilter();
}

void Backend::setQuery(const QString &query) {
    if (m_query == query)
        return;
    m_query = query;
    emit itemsChanged();
    loadItems();
}

void Backend::unlock(const QString &password) {
    setBusy(true);
    clearError();
    m_daemon->call("unlock", QJsonObject{{"password", password}}, [this](const QJsonValue &, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            setError(error);
            return;
        }
        // A CLI or extension waiting for the unlock gets its answer now.
        answerUnlockPrompt();
        refreshStatus();
    });
}

void Backend::showUnlock() {
    // Without an account there is nothing to unlock, and without the daemon
    // nobody to open the panel: the window shows what to do.
    if (!m_daemon->isConnected() || (m_statusKnown && m_accountCount == 0)) {
        emit unlockNeedsWindow();
        return;
    }
    // Whichever comes first, the answer or the deadline; the other is ignored.
    const int seq = ++m_showSeq;
    QTimer::singleShot(3000, this, [this, seq] {
        if (seq != m_showSeq)
            return;
        ++m_showSeq;
        emit unlockNeedsWindow();
    });
    m_daemon->call("unlock.show", QJsonValue(), [this, seq](const QJsonValue &, const QString &error, int) {
        if (seq != m_showSeq)
            return;
        ++m_showSeq;
        if (!error.isEmpty())
            emit unlockNeedsWindow();
    });
}

void Backend::unlockWithSecurityKey(const QString &pin) {
    setBusy(true);
    clearError();
    m_daemon->call("unlock.fido2", QJsonObject{{"pin", pin}}, [this](const QJsonValue &, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty())
            setError(error);
        else
            answerUnlockPrompt();
        refreshStatus();
    });
}

void Backend::loadSecurityKeys() {
    call("security_keys", QJsonObject{}, [this](const QJsonValue &r) {
        m_securityKeys = r.toObject().toVariantMap();
        emit securityKeysChanged();
    });
}

void Backend::addSecurityKey(const QString &name, const QString &pin) {
    setBusy(true);
    m_daemon->call("security_keys.add", QJsonObject{{"name", name}, {"pin", pin}},
                   [this, name](const QJsonValue &, const QString &error, int) {
                       setBusy(false);
                       if (!error.isEmpty()) {
                           emit securityKeyFailed(error);
                           return;
                       }
                       emit securityKeyAdded(name);
                       loadSecurityKeys();
                       refreshStatus();
                   });
}

void Backend::removeSecurityKey(const QString &methodId, const QString &password, const QVariantList &keep) {
    setBusy(true);
    QJsonObject p{{"method_id", methodId}, {"password", password}, {"keep", QJsonArray::fromVariantList(keep)}};
    m_daemon->call("security_keys.remove", p, [this](const QJsonValue &, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            emit securityKeyFailed(error);
            return;
        }
        emit securityKeyRemoved();
        loadSecurityKeys();
        refreshStatus();
    });
}

void Backend::setRequireSecondFactor(bool required) {
    m_daemon->call("security_keys.require", QJsonObject{{"required", required}},
                   [this](const QJsonValue &, const QString &error, int) {
                       if (!error.isEmpty())
                           emit securityKeyFailed(error);
                       loadSecurityKeys();
                   });
}

QString Backend::writableVault() const {
    const QString current = m_currentVault;
    if (!current.isEmpty() && vaultById(current).value("permission").toString() != "read")
        return current;
    for (const auto &v : m_vaults) {
        const QVariantMap m = v.toMap();
        if (m.value("permission").toString() != "read")
            return m.value("vault_id").toString();
    }
    return {};
}

void Backend::generateSshKey(const QString &title, const QString &kind) {
    setBusy(true);
    m_daemon->call("ssh.generate", QJsonObject{{"vault", writableVault()}, {"title", title}, {"kind", kind}},
                   [this](const QJsonValue &r, const QString &error, int) {
                       setBusy(false);
                       if (!error.isEmpty()) {
                           emit sshKeyFailed(error, false);
                           return;
                       }
                       const QJsonObject o = r.toObject();
                       loadItems();
                       emit sshKeyCreated(o.value("vault_id").toString(), o.value("id").toString());
                       selectItem(o.value("vault_id").toString(), o.value("id").toString());
                   });
}

void Backend::pickSshKeyFile() {
    if (!m_picker)
        return;
    m_picker->openFile(tr("Import SSH key"), tr("OpenSSH private key"), {"*"}, [this](const QString &path) {
        if (!path.isEmpty())
            emit sshKeyFilePicked(path);
    });
}

void Backend::importSshKey(const QString &title, const QString &path, const QString &passphrase) {
    setBusy(true);
    QJsonObject p{{"vault", writableVault()}, {"title", title}, {"path", path}};
    if (!passphrase.isEmpty())
        p.insert("passphrase", passphrase);
    m_daemon->call("ssh.import", p, [this](const QJsonValue &r, const QString &error, int code) {
        setBusy(false);
        if (!error.isEmpty()) {
            emit sshKeyFailed(error, code == -32015);  // PASSPHRASE_REQUIRED
            return;
        }
        const QJsonObject o = r.toObject();
        loadItems();
        emit sshKeyCreated(o.value("vault_id").toString(), o.value("id").toString());
        selectItem(o.value("vault_id").toString(), o.value("id").toString());
    });
}

void Backend::unlockQuick() {
    setBusy(true);
    m_daemon->call("unlock.quick", QJsonValue(), [this](const QJsonValue &, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty())
            setError(error);
        else
            answerUnlockPrompt();
        refreshStatus();
    });
}

void Backend::lock() {
    call("lock", QJsonValue(), [this](const QJsonValue &) { refreshStatus(); });
}

void Backend::sync() {
    m_syncState = "syncing";
    emit syncChanged();
    m_daemon->call("sync", QJsonValue(), [this](const QJsonValue &, const QString &error, int) {
        if (!error.isEmpty()) {
            m_syncState = "offline";
            emit syncChanged();
        }
    });
}

void Backend::addAccount(const QString &server, const QString &email, const QString &password,
                         const QString &secretKey, const QString &fingerprint, const QString &securityKeyPin) {
    setBusy(true);
    clearError();
    QJsonObject p{{"server_url", server}, {"email", email}, {"password", password}, {"secret_key", secretKey}};
    if (!fingerprint.isEmpty())
        p.insert("fingerprint", fingerprint);
    if (m_secondFactorNeeded)
        p.insert("security_key_pin", securityKeyPin);
    m_daemon->call("account.add", p, [this](const QJsonValue &r, const QString &error, int code) {
        finishAddAccount(r, error, code);
    });
}

void Backend::setSecondFactorNeeded(bool needed) {
    if (m_secondFactorNeeded == needed)
        return;
    m_secondFactorNeeded = needed;
    emit secondFactorChanged();
}

// Shared end of the sign-in paths: fingerprint check, the account's security
// key requirement, or the account ready to use.
void Backend::finishAddAccount(const QJsonValue &r, const QString &error, int code) {
    setBusy(false);
    if (code == -32010) {  // SECOND_FACTOR
        setSecondFactorNeeded(true);
        return;
    }
    if (!error.isEmpty()) {
        setError(error);
        return;
    }
    if (r.toObject().value("needs_confirmation").toBool()) {
        emit needsFingerprint(r.toObject().value("fingerprint").toString());
        return;
    }
    setSecondFactorNeeded(false);
    emit accountAdded();
    refreshStatus();
    sync();
}

void Backend::selectVault(const QString &vaultId) {
    m_currentVault = vaultId;
    emit vaultsChanged();
    loadItems();
}

void Backend::selectItem(const QString &vaultId, const QString &itemId) {
    m_revealed = false;
    m_history.clear();
    emit historyChanged();
    call("get", QJsonObject{{"vault", vaultId}, {"item", itemId}}, [this](const QJsonValue &r) {
        m_selected = r.toObject().toVariantMap();
        emit selectedChanged();
        refreshTotp();
    });
}

void Backend::reveal() {
    const QString vault = m_selected.value("vault_id").toString();
    const QString id = m_selected.value("item").toMap().value("id").toString();
    if (id.isEmpty())
        return;
    call("get", QJsonObject{{"vault", vault}, {"item", id}, {"reveal", true}}, [this](const QJsonValue &r) {
        m_selected = r.toObject().toVariantMap();
        m_revealed = true;
        emit selectedChanged();
    });
}

void Backend::copy(const QString &field) {
    const QString vault = m_selected.value("vault_id").toString();
    const QString id = m_selected.value("item").toMap().value("id").toString();
    if (id.isEmpty())
        return;
    call("copy", QJsonObject{{"vault_id", vault}, {"item_id", id}, {"field", field}}, [this, field](const QJsonValue &r) {
        emit copied(field, r.toObject().value("clear_after_secs").toInt());
    });
}

QVariantMap Backend::newItem(const QString &kind) const {
    QVariantMap data{{"type", kind}};
    const auto blank = [&data](std::initializer_list<const char *> keys) {
        for (const char *k : keys)
            data.insert(k, QString());
    };
    if (kind == "login") {
        blank({"username", "password"});
        data.insert("urls", QVariantList());
        data.insert("totp", QVariant());
        data.insert("recovery_codes", QVariantList());
    } else if (kind == "card") {
        blank({"holder", "number", "expiry", "cvv", "pin", "brand", "kind", "issuer", "valid_from"});
    } else if (kind == "identity") {
        blank({"full_name", "email", "phone", "birth_date", "address_line1", "address_number", "address_line2",
               "neighborhood", "city", "state", "postal_code", "country", "cpf", "rg", "rg_issuer", "rg_state",
               "cnh_number", "cnh_category", "cnh_expiry", "passport_number", "passport_expiry", "other_document"});
    } else if (kind == "wifi_network") {
        blank({"ssid", "password"});
        data.insert("security", "wpa_psk");
        data.insert("hidden", false);
    }
    return QVariantMap{{"id", ""}, {"title", ""}, {"tags", QVariantList()}, {"favorite", false}, {"notes", ""},
                       {"fields", QVariantList()}, {"attachments", QVariantList()}, {"data", data}};
}

void Backend::saveItem(const QVariantMap &item) {
    QString vault = m_selected.value("vault_id").toString();
    if (vault.isEmpty() || item.value("id").toString().isEmpty())
        vault = m_currentVault.isEmpty() && !m_vaults.isEmpty() ? m_vaults.first().toMap().value("vault_id").toString() : m_currentVault;
    call("item.save", QJsonObject{{"vault", vault}, {"item", QJsonObject::fromVariantMap(item)}}, [this](const QJsonValue &r) {
        const QJsonObject o = r.toObject();
        emit saved(o.value("id").toString());
        loadItems();
        if (!m_watchtower.isEmpty())
            loadWatchtower();
        selectItem(o.value("vault_id").toString(), o.value("id").toString());
    });
}

void Backend::deleteSelected() {
    const QString vault = m_selected.value("vault_id").toString();
    const QString id = m_selected.value("item").toMap().value("id").toString();
    call("delete", QJsonObject{{"vault", vault}, {"item", id}}, [this](const QJsonValue &) {
        m_selected.clear();
        emit selectedChanged();
        loadItems();
    });
}

void Backend::loadHistory() {
    const QString vault = m_selected.value("vault_id").toString();
    const QString id = m_selected.value("item").toMap().value("id").toString();
    call("history", QJsonObject{{"vault", vault}, {"item", id}}, [this](const QJsonValue &r) {
        m_history = r.toArray().toVariantList();
        emit historyChanged();
    });
}

void Backend::restoreRevision(qint64 rev) {
    const QString vault = m_selected.value("vault_id").toString();
    const QString id = m_selected.value("item").toMap().value("id").toString();
    call("history.restore", QJsonObject{{"vault", vault}, {"item", id}, {"rev", rev}}, [this, vault, id](const QJsonValue &) {
        selectItem(vault, id);
        loadItems();
    });
}

void Backend::loadTrash() {
    call("trash", QJsonValue(), [this](const QJsonValue &r) {
        m_trash = r.toArray().toVariantList();
        emit trashChanged();
    });
}

void Backend::restoreFromTrash(const QString &vaultId, const QString &itemId) {
    call("trash.restore", QJsonObject{{"vault", vaultId}, {"item", itemId}}, [this](const QJsonValue &) {
        loadTrash();
        loadItems();
    });
}

void Backend::generate(int length, bool symbols, int words) {
    QJsonObject p;
    if (words > 0)
        p = {{"kind", "passphrase"}, {"words", words}};
    else
        p = {{"kind", "password"}, {"length", length}, {"symbols", symbols}};
    call("generate", p, [this](const QJsonValue &r) {
        m_generated = r.toString();
        emit generatedChanged();
    });
}

void Backend::refreshTotp() {
    const QVariantMap item = m_selected.value("item").toMap();
    const QVariant totp = item.value("data").toMap().value("totp");
    if (!totp.isValid() || totp.isNull()) {
        m_totpTimer->stop();
        if (!m_totpCode.isEmpty()) {
            m_totpCode.clear();
            emit totpChanged();
        }
        return;
    }
    call("totp", QJsonObject{{"vault", m_selected.value("vault_id").toString()}, {"item", item.value("id").toString()}},
         [this](const QJsonValue &r) {
             m_totpCode = r.toObject().value("code").toString();
             m_totpRemaining = r.toObject().value("remaining").toInt();
             m_totpPeriod = r.toObject().value("period").toInt(30);
             m_totpTimer->start();
             emit totpChanged();
         });
}

void Backend::checkTotp(const QString &text) {
    if (text.trimmed().isEmpty()) {
        emit totpChecked(text, {});
        return;
    }
    m_daemon->call("totp.parse", QJsonObject{{"text", text}}, [this, text](const QJsonValue &, const QString &error, int) {
        emit totpChecked(text, error);
    });
}

void Backend::scanTotp(const QString &source) {
    auto scan = [this](const QJsonObject &params) {
        setBusy(true);
        m_daemon->call("totp.scan", params, [this](const QJsonValue &r, const QString &error, int) {
            setBusy(false);
            if (!error.isEmpty()) {
                setError(error);
                return;
            }
            const QJsonObject o = r.toObject();
            emit totpScanned(o.value("text").toString(), o.value("issuer").toString(), o.value("account").toString());
        });
    };
    if (source != "file") {
        scan(QJsonObject{{"source", "screen"}});
        return;
    }
    if (!m_picker)
        return;
    m_picker->openFile(tr("Open QR code image"), tr("Images"), {"*.png", "*.jpg", "*.jpeg"}, [scan](const QString &path) {
        if (!path.isEmpty())
            scan(QJsonObject{{"source", "file"}, {"path", path}});
    });
}

void Backend::markRecoveryCode(int index, bool used) {
    const QString vault = m_selected.value("vault_id").toString();
    const QString id = m_selected.value("item").toMap().value("id").toString();
    if (id.isEmpty())
        return;
    const bool wasRevealed = m_revealed;
    call("recovery_code.mark", QJsonObject{{"vault", vault}, {"item", id}, {"index", index}, {"used", used}},
         [this, vault, id, wasRevealed](const QJsonValue &) {
             call("get", QJsonObject{{"vault", vault}, {"item", id}, {"reveal", wasRevealed}}, [this](const QJsonValue &r) {
                 m_selected = r.toObject().toVariantMap();
                 emit selectedChanged();
             });
         });
}

void Backend::answerPrompt(bool approved) { answerPromptWith({{"approved", approved}}); }

void Backend::answerPromptWith(const QVariantMap &answer) {
    const QString id = m_prompt.value("id").toString();
    m_prompt = m_promptQueue.isEmpty() ? QVariantMap() : m_promptQueue.takeFirst();
    emit promptChanged();
    sendPromptAnswer(id, answer);
}

void Backend::sendPromptAnswer(const QString &id, const QVariantMap &answer) {
    if (id.isEmpty())
        return;
    m_daemon->call("prompt.answer", QJsonObject{{"id", id}, {"answer", QJsonObject::fromVariantMap(answer)}},
                   [](const QJsonValue &, const QString &, int) {});
}

void Backend::answerUnlockPrompt() {
    if (m_prompt.value("kind").toString() == "unlock")
        answerPrompt(true);
}

void Backend::registerAccount(const QString &server, const QString &invite, const QString &email,
                              const QString &password, const QString &fingerprint) {
    setBusy(true);
    clearError();
    QJsonObject p{{"server_url", server.trimmed()}, {"invite", invite.trimmed()}, {"email", email.trimmed()},
                  {"password", password}};
    if (!fingerprint.isEmpty())
        p.insert("fingerprint", fingerprint);
    m_daemon->call("account.register", p, [this](const QJsonValue &r, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            setError(error);
            return;
        }
        const QJsonObject o = r.toObject();
        if (o.value("needs_confirmation").toBool()) {
            emit needsFingerprint(o.value("fingerprint").toString());
            return;
        }
        // The Kit stays on screen until the user confirms it was saved.
        QVariantMap kit = o.value("kit").toObject().toVariantMap();
        kit.insert("fresh", true);
        setKit(kit);
        emit accountAdded();
        refreshStatus();
    });
}

void Backend::joinPairing(const QString &qrText) {
    setBusy(true);
    clearError();
    m_daemon->call("pair.join", QJsonObject{{"qr", qrText.trimmed()}}, [this](const QJsonValue &r, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            setError(error);
            return;
        }
        const QJsonObject o = r.toObject();
        emit pairingJoined(o.value("pairing").toString(), o.value("email").toString(), o.value("server_url").toString());
    });
}

void Backend::addAccountPaired(const QString &pairingId, const QString &password, const QString &securityKeyPin) {
    setBusy(true);
    clearError();
    QJsonObject p{{"pairing", pairingId}, {"password", password}};
    if (m_secondFactorNeeded)
        p.insert("security_key_pin", securityKeyPin);
    m_daemon->call("account.add", p, [this](const QJsonValue &r, const QString &error, int code) {
        finishAddAccount(r, error, code);
    });
}

void Backend::scanQr(const QString &source) {
    setBusy(true);
    clearError();
    m_daemon->call("qr.scan", QJsonObject{{"source", source}}, [this](const QJsonValue &r, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            setError(error);
            return;
        }
        emit qrScanned(r.toObject().value("text").toString());
    });
}

QVariantMap Backend::parseKitQr(const QString &text) const {
    const QString prefix = "omapasswd-kit:1:";
    if (!text.startsWith(prefix))
        return {};
    const QStringList parts = text.mid(prefix.size()).split('|');
    if (parts.size() != 3)
        return {};
    return {{"server_url", parts[0]}, {"email", parts[1]}, {"secret_key", parts[2]}};
}

void Backend::setKit(const QVariantMap &kit) {
    m_kit = kit;
    emit kitChanged();
    if (kit.isEmpty())
        return;
    call("qr.encode", QJsonObject{{"text", KitWriter::qrText(kit)}}, [this](const QJsonValue &r) {
        if (m_kit.isEmpty())
            return;
        m_kit.insert("qr_svg", r.toObject().value("svg").toString());
        emit kitChanged();
    });
}

void Backend::loadKit(const QString &password) {
    setBusy(true);
    clearError();
    m_daemon->call("account.kit", QJsonObject{{"password", password}}, [this](const QJsonValue &r, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            setError(error);
            return;
        }
        setKit(r.toObject().toVariantMap());
    });
}

void Backend::clearKit() { setKit({}); }

void Backend::saveKitPdf() {
    if (m_kit.isEmpty() || !m_picker)
        return;
    const QString name = QStringLiteral("omapasswd-emergency-kit-%1.pdf").arg(m_kit.value("email").toString().section('@', 0, 0));
    m_picker->saveFile(tr("Save Emergency Kit"), name, tr("PDF document"), "*.pdf", [this](const QString &path) {
        if (path.isEmpty() || m_kit.isEmpty())
            return;
        QString error;
        if (!KitWriter::write(path, m_kit, m_kit.value("qr_svg").toString().toUtf8(), &error)) {
            setError(error);
            return;
        }
        emit kitSaved(path);
    });
}

void Backend::startPairing() {
    m_pairing = {{"state", "starting"}};
    emit pairingChanged();
    m_daemon->call("pair.start", QJsonObject{}, [this](const QJsonValue &r, const QString &error, int) {
        if (!error.isEmpty()) {
            m_pairing = {{"state", "failed"}, {"error", error}};
            emit pairingChanged();
            return;
        }
        const QJsonObject o = r.toObject();
        m_pairing = {{"state", "waiting"},
                     {"pairing_id", o.value("pairing_id").toString()},
                     {"expires_at", QDateTime::currentMSecsSinceEpoch() + o.value("expires_in").toInteger() * 1000}};
        emit pairingChanged();
        const QString id = o.value("pairing_id").toString();
        call("qr.encode", QJsonObject{{"text", o.value("qr").toString()}}, [this, id](const QJsonValue &q) {
            if (m_pairing.value("pairing_id").toString() != id)
                return;
            m_pairing.insert("qr_svg", q.toObject().value("svg").toString());
            emit pairingChanged();
        });
    });
}

void Backend::cancelPairing() {
    // The daemon's offer expires on its own; the window just forgets it.
    m_pairing.clear();
    emit pairingChanged();
}

void Backend::loadDevices() {
    call("devices", QJsonObject{}, [this](const QJsonValue &r) {
        m_devices = r.toArray().toVariantList();
        emit devicesChanged();
    });
}

void Backend::revokeDevice(const QString &deviceId, bool lostOrStolen) {
    call("device.revoke", QJsonObject{{"device_id", deviceId}, {"lost_or_stolen", lostOrStolen}},
         [this](const QJsonValue &r) {
             emit deviceRevoked(r.toObject().value("offer_compromised_flow").toBool());
             loadDevices();
         });
}

void Backend::loadSettings() {
    call("settings", QJsonValue(), [this](const QJsonValue &r) {
        m_settings = r.toObject().toVariantMap();
        emit settingsChanged();
    });
}

void Backend::saveSettings(const QVariantMap &settings) {
    call("settings.set", QJsonObject::fromVariantMap(settings), [this](const QJsonValue &r) {
        m_settings = r.toObject().toVariantMap();
        emit settingsChanged();
    });
}

// ---- Início com a sessão ----

QString Backend::autostartOverridePath() {
    return QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + "/autostart/omapasswd.desktop";
}

bool Backend::autostart() const {
    QFile file(autostartOverridePath());
    if (!file.open(QIODevice::ReadOnly))
        return true;
    for (const QByteArray &line : file.readAll().split('\n'))
        if (line.trimmed() == "Hidden=true")
            return false;
    return true;
}

void Backend::setAutostart(bool on) {
    if (on == autostart())
        return;
    const QString path = autostartOverridePath();
    if (on) {
        if (!QFile::remove(path)) {
            setError(tr("Could not change the session start: %1").arg(path));
            return;
        }
    } else {
        QDir().mkpath(QFileInfo(path).absolutePath());
        QFile file(path);
        if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
            setError(tr("Could not change the session start: %1").arg(path));
            return;
        }
        // Mesmo nome do arquivo do sistema: pela regra do XDG, este o cobre.
        file.write("[Desktop Entry]\nType=Application\nName=omapasswd\nExec=omapasswd-gui --tray\nHidden=true\n");
    }
    emit autostartChanged();
}

// ---- Wi-Fi ----

void Backend::loadWifi() {
    m_daemon->call("wifi.status", QJsonValue(), [this](const QJsonValue &r, const QString &error, int) {
        QVariantMap w = r.toObject().toVariantMap();
        w.insert("loaded", true);
        if (!error.isEmpty())
            w.insert("error", error);
        m_wifi = w;
        emit wifiChanged();
    });
}

void Backend::backupWifi(const QStringList &ssids) {
    setBusy(true);
    m_daemon->call("wifi.backup", QJsonObject{{"vault", writableVault()}, {"ssids", QJsonArray::fromStringList(ssids)}},
                   [this](const QJsonValue &r, const QString &error, int code) {
                       setBusy(false);
                       if (!error.isEmpty()) {
                           emit wifiFailed(error, code == -32004);  // DENIED
                           return;
                       }
                       loadItems();
                       loadWifi();
                       emit wifiDone("backup", r.toObject().toVariantMap());
                   });
}

void Backend::restoreWifi(const QVariantList &items, const QStringList &replace) {
    setBusy(true);
    QJsonObject p{{"items", QJsonArray::fromVariantList(items)}, {"replace", QJsonArray::fromStringList(replace)}};
    m_daemon->call("wifi.restore", p, [this, items](const QJsonValue &r, const QString &error, int code) {
        setBusy(false);
        if (!error.isEmpty()) {
            emit wifiFailed(error, code == -32004);
            return;
        }
        QVariantMap result = r.toObject().toVariantMap();
        // The dialog asking to replace needs the same items to send again.
        result.insert("items", items);
        loadWifi();
        emit wifiDone("restore", result);
    });
}

void Backend::loadWifiQr(const QString &vaultId, const QString &itemId) {
    call("wifi.qr", QJsonObject{{"vault_id", vaultId}, {"id", itemId}}, [this](const QJsonValue &r) {
        const QJsonObject o = r.toObject();
        emit wifiQrReady(o.value("ssid").toString(), o.value("svg").toString());
    });
}

// ---- Attachments ----

void Backend::addAttachment() {
    const QString vault = m_selected.value("vault_id").toString();
    const QString id = m_selected.value("item").toMap().value("id").toString();
    if (!m_picker || id.isEmpty())
        return;
    m_picker->openFile(tr("Attach a file"), tr("Any file"), {"*"}, [this, vault, id](const QString &path) {
        if (path.isEmpty())
            return;
        setBusy(true);
        m_daemon->call("attachment.add", QJsonObject{{"vault", vault}, {"item", id}, {"path", path}},
                       [this, vault, id](const QJsonValue &r, const QString &error, int) {
                           setBusy(false);
                           if (!error.isEmpty()) {
                               setError(error);
                               return;
                           }
                           selectItem(vault, id);
                           emit attachmentDone("added", r.toObject().value("file_name").toString());
                       });
    });
}

void Backend::saveAttachment(const QString &attachmentId, const QString &fileName) {
    const QString vault = m_selected.value("vault_id").toString();
    const QString id = m_selected.value("item").toMap().value("id").toString();
    if (!m_picker || id.isEmpty())
        return;
    const QString pattern = fileName.contains('.') ? "*." + fileName.section('.', -1) : "*";
    m_picker->saveFile(tr("Save attachment"), fileName, tr("Attachment"), pattern,
                       [this, vault, id, attachmentId](const QString &path) {
                           if (path.isEmpty())
                               return;
                           QJsonObject p{{"vault", vault}, {"item", id}, {"attachment", attachmentId}, {"path", path}};
                           call("attachment.save", p, [this, path](const QJsonValue &) { emit attachmentDone("saved", path); });
                       });
}

void Backend::removeAttachment(const QString &attachmentId) {
    const QString vault = m_selected.value("vault_id").toString();
    const QString id = m_selected.value("item").toMap().value("id").toString();
    call("attachment.remove", QJsonObject{{"vault", vault}, {"item", id}, {"attachment", attachmentId}},
         [this, vault, id](const QJsonValue &) {
             selectItem(vault, id);
             emit attachmentDone("removed", QString());
         });
}

// ---- Import, export and backups ----

void Backend::pickImportFile() {
    if (!m_picker)
        return;
    m_picker->openFile(tr("Import from another password manager"), tr("1Password, Apple Passwords, Bitwarden or CSV"),
                       {"*.1pux", "*.csv", "*.json"}, [this](const QString &path) {
                           if (!path.isEmpty())
                               previewImport(path, QVariant(), QString());
                       });
}

void Backend::previewImport(const QString &path, const QVariant &mapping, const QString &vaultId) {
    QJsonObject p{{"path", path}, {"vault", vaultId.isEmpty() ? writableVault() : vaultId}};
    // Um array vindo do QML chega como QJSValue, que o fromVariant vira null.
    const QVariant m = mapping.metaType() == QMetaType::fromType<QJSValue>() ? mapping.value<QJSValue>().toVariant() : mapping;
    if (m.isValid() && !m.isNull())
        p.insert("mapping", QJsonValue::fromVariant(m));
    setBusy(true);
    m_daemon->call("import.preview", p, [this, path](const QJsonValue &r, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            emit importFailed(error);
            return;
        }
        emit importPreviewed(path, r.toObject().toVariantMap());
    });
}

void Backend::commitImport(const QString &id, const QString &vaultId, const QString &duplicates) {
    setBusy(true);
    m_daemon->call("import.commit", QJsonObject{{"id", id}, {"vault", vaultId}, {"duplicates", duplicates}},
                   [this](const QJsonValue &r, const QString &error, int) {
                       setBusy(false);
                       if (!error.isEmpty()) {
                           emit importFailed(error);
                           return;
                       }
                       loadItems();
                       emit importDone(r.toObject().toVariantMap());
                   });
}

void Backend::cancelImport(const QString &id) {
    m_daemon->call("import.cancel", QJsonObject{{"id", id}}, [](const QJsonValue &, const QString &, int) {});
}

void Backend::exportData(const QString &format, const QString &vaultId, const QString &secret) {
    if (!m_picker)
        return;
    const bool json = format == "json";
    const QString name = QStringLiteral("omapasswd-%1.%2")
                             .arg(QDate::currentDate().toString(Qt::ISODate), json ? "json" : "opwbackup");
    m_picker->saveFile(json ? tr("Export as plain JSON") : tr("Export encrypted backup"), name,
                       json ? tr("JSON file") : tr("omapasswd backup"), json ? "*.json" : "*.opwbackup",
                       [this, json, format, vaultId, secret](const QString &path) {
                           if (path.isEmpty())
                               return;
                           QJsonObject p{{"path", path}, {json ? "master_password" : "password", secret}};
                           if (!vaultId.isEmpty())
                               p.insert("vault", vaultId);
                           setBusy(true);
                           m_daemon->call(json ? "export.json" : "export.backup", p,
                                          [this, format](const QJsonValue &r, const QString &error, int) {
                                              setBusy(false);
                                              if (!error.isEmpty()) {
                                                  emit exportFailed(error);
                                                  return;
                                              }
                                              emit exportDone(format, r.toObject().toVariantMap());
                                          });
                       });
}

void Backend::loadBackups() {
    m_daemon->call("backups.status", QJsonValue(), [this](const QJsonValue &r, const QString &error, int) {
        if (!error.isEmpty())
            return;
        m_backups = r.toObject().toVariantMap();
        emit backupsChanged();
    });
}

void Backend::runBackup() {
    setBusy(true);
    m_daemon->call("backups.run", QJsonValue(), [this](const QJsonValue &, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty())
            setError(error);
        loadBackups();
    });
}

void Backend::verifyBackups() {
    setBusy(true);
    m_daemon->call("backups.verify", QJsonValue(), [this](const QJsonValue &r, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            setError(error);
            return;
        }
        loadBackups();
        emit backupsVerified(r.toArray().toVariantList());
    });
}

void Backend::chooseBackupFolder() {
    if (!m_picker)
        return;
    m_picker->openFolder(tr("Folder for automatic backups"), [this](const QString &path) {
        if (path.isEmpty())
            return;
        QVariantMap s = m_settings;
        s.insert("backup_dir", path);
        call("settings.set", QJsonObject::fromVariantMap(s), [this](const QJsonValue &r) {
            m_settings = r.toObject().toVariantMap();
            emit settingsChanged();
            loadBackups();
        });
    });
}

void Backend::pickRestoreFile() {
    if (!m_picker)
        return;
    m_picker->openFile(tr("Restore a backup"), tr("omapasswd backup"), {"*.opwbackup"}, [this](const QString &path) {
        if (path.isEmpty())
            return;
        m_daemon->call("backup.inspect", QJsonObject{{"path", path}},
                       [this, path](const QJsonValue &r, const QString &error, int) {
                           if (!error.isEmpty()) {
                               emit restoreFailed(error);
                               return;
                           }
                           emit restoreInspected(path, r.toObject().toVariantMap());
                       });
    });
}

void Backend::restoreBackup(const QString &path, const QString &password, const QString &masterPassword,
                            const QString &secretKey) {
    QJsonObject p{{"path", path}};
    if (!password.isEmpty())
        p.insert("password", password);
    if (!masterPassword.isEmpty())
        p.insert("master_password", masterPassword);
    if (!secretKey.isEmpty())
        p.insert("secret_key", secretKey);
    setBusy(true);
    m_daemon->call("backup.restore", p, [this](const QJsonValue &r, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            emit restoreFailed(error);
            return;
        }
        loadVaults();
        loadItems();
        emit restoreDone(r.toObject().toVariantMap());
    });
}

// ---- Watchtower ----

void Backend::loadWatchtower() {
    m_daemon->call("watchtower", QJsonValue(), [this](const QJsonValue &r, const QString &error, int) {
        QVariantMap w = r.toObject().toVariantMap();
        w.insert("loaded", true);
        if (!error.isEmpty())
            w.insert("error", error);
        m_watchtower = w;
        emit watchtowerChanged();
    });
}

void Backend::checkWatchtower(bool force) {
    m_watchtowerChecking = true;
    emit watchtowerChanged();
    m_daemon->call("watchtower.check", QJsonObject{{"force", force}},
                   [this](const QJsonValue &r, const QString &error, int) {
                       m_watchtowerChecking = false;
                       if (!error.isEmpty()) {
                           m_watchtower.insert("error", error);
                           emit watchtowerChanged();
                           return;
                       }
                       QVariantMap w = r.toObject().toVariantMap();
                       w.insert("loaded", true);
                       m_watchtower = w;
                       emit watchtowerChanged();
                   });
}

void Backend::ignoreInWatchtower(const QString &vaultId, const QString &itemId, bool ignored) {
    call("watchtower.ignore", QJsonObject{{"vault", vaultId}, {"item", itemId}, {"ignored", ignored}},
         [this](const QJsonValue &) { loadWatchtower(); });
}

void Backend::strengthFor(const QString &password, const QStringList &context) {
    if (password.isEmpty()) {
        m_strengthTimer->stop();
        m_strengthPassword.clear();
        ++m_strengthSeq;
        if (!m_draftStrength.isEmpty()) {
            m_draftStrength.clear();
            emit draftStrengthChanged();
        }
        return;
    }
    m_strengthPassword = password;
    m_strengthContext = context;
    m_strengthTimer->start();
}

QVariantMap Backend::watchtowerFor(const QString &vaultId, const QString &itemId) const {
    if (!m_watchtower.value("loaded").toBool() || m_watchtower.contains("error"))
        return {};
    auto find = [&](const QVariantList &list) -> QVariantMap {
        for (const auto &v : list) {
            const auto m = v.toMap();
            if (m.value("vault_id").toString() == vaultId && m.value("id").toString() == itemId)
                return m;
        }
        return {};
    };
    if (!find(m_watchtower.value("ignored").toList()).isEmpty())
        return {{"kind", "ignored"}};
    const auto breached = find(m_watchtower.value("breached").toList());
    if (!breached.isEmpty())
        return {{"kind", "breached"}, {"count", breached.value("count")}};
    for (const auto &g : m_watchtower.value("reused").toList()) {
        const auto items = g.toMap().value("items").toList();
        if (!find(items).isEmpty()) {
            const int total = g.toMap().value("total", items.size()).toInt();
            return {{"kind", "reused"}, {"others", qMax(1, total - 1)}};
        }
    }
    const auto weak = find(m_watchtower.value("weak").toList());
    if (!weak.isEmpty())
        return {{"kind", "weak"}, {"strength", weak.value("strength")}};
    if (!find(m_watchtower.value("no_2fa").toList()).isEmpty())
        return {{"kind", "no_2fa"}};
    return {{"kind", "none"}};
}

void Backend::checkBreach(const QString &password) {
    m_daemon->call("watchtower.password", QJsonObject{{"password", password}},
                   [this](const QJsonValue &r, const QString &error, int) {
                       // Offline or switched off: saving goes on without the warning.
                       const QJsonValue count = r.toObject().value("count");
                       emit breachChecked(!error.isEmpty() || count.isNull() ? -1 : count.toInt());
                   });
}

void Backend::loadIntegrity() {
    call("integrity", QJsonValue(), [this](const QJsonValue &r) {
        m_integrity = r.toArray().toVariantList();
        emit integrityChanged();
    });
}

// ---- Shared vaults ----

QVariantMap Backend::vaultById(const QString &vaultId) const {
    for (const auto &v : m_vaults) {
        const QVariantMap m = v.toMap();
        if (m.value("vault_id").toString() == vaultId)
            return m;
    }
    return {};
}

void Backend::createVault(const QString &name) {
    setBusy(true);
    m_daemon->call("vault.create", QJsonObject{{"name", name}}, [this](const QJsonValue &r, const QString &error, int) {
        setBusy(false);
        if (!error.isEmpty()) {
            setError(error);
            return;
        }
        const QString id = r.toObject().value("vault_id").toString();
        loadVaults();
        emit vaultCreated(id);
    });
}

void Backend::renameVault(const QString &vaultId, const QString &name) {
    call("vault.rename", QJsonObject{{"vault", vaultId}, {"name", name}}, [this](const QJsonValue &) { loadVaults(); });
}

void Backend::loadMembers(const QString &vaultId) {
    call("vault.members", QJsonObject{{"vault", vaultId}}, [this](const QJsonValue &r) {
        m_members = r.toObject().toVariantMap();
        emit membersChanged();
    });
}

void Backend::shareVault(const QString &vaultId, const QString &email, const QString &permission,
                         const QString &fingerprint) {
    QJsonObject params{{"vault", vaultId}, {"email", email}, {"permission", permission}};
    if (!fingerprint.isEmpty())
        params.insert("fingerprint", fingerprint);
    setBusy(true);
    m_daemon->call("vault.share", params, [this, vaultId](const QJsonValue &r, const QString &error, int code) {
        setBusy(false);
        if (!error.isEmpty()) {
            // -32009: the server presented another key for an account already checked.
            emit shareFailed(error, code == -32009);
            return;
        }
        const QJsonObject o = r.toObject();
        if (o.value("needs_confirmation").toBool()) {
            emit shareNeedsConfirmation(o.value("email").toString(), o.value("fingerprint").toString());
            return;
        }
        emit shared(o.value("email").toString());
        loadMembers(vaultId);
        loadVaults();
    });
}

void Backend::setMemberPermission(const QString &vaultId, const QString &accountId, const QString &permission) {
    call("vault.set_permission", QJsonObject{{"vault", vaultId}, {"account_id", accountId}, {"permission", permission}},
         [this, vaultId](const QJsonValue &) { loadMembers(vaultId); });
}

void Backend::removeMember(const QString &vaultId, const QString &accountId) {
    setBusy(true);
    m_daemon->call("vault.remove_member", QJsonObject{{"vault", vaultId}, {"account_id", accountId}},
                   [this, vaultId](const QJsonValue &, const QString &error, int) {
                       setBusy(false);
                       if (!error.isEmpty()) {
                           setError(error);
                           return;
                       }
                       loadMembers(vaultId);
                       loadVaults();
                   });
}

void Backend::loadPendingShares() {
    if (m_locked)
        return;
    m_daemon->call("shares.pending", QJsonValue(), [this](const QJsonValue &r, const QString &error, int) {
        // Offline is not an error here: the list just stays as it was.
        if (!error.isEmpty())
            return;
        m_pendingShares = r.toArray().toVariantList();
        emit pendingSharesChanged();
    });
}

void Backend::acceptShare(const QString &vaultId, const QString &fingerprint) {
    setBusy(true);
    m_daemon->call("shares.accept", QJsonObject{{"vault_id", vaultId}, {"fingerprint", fingerprint}},
                   [this](const QJsonValue &, const QString &error, int) {
                       setBusy(false);
                       if (!error.isEmpty()) {
                           setError(error);
                           return;
                       }
                       loadPendingShares();
                       loadVaults();
                       loadItems();
                   });
}

void Backend::dismissPromotion(const QString &vaultId, qint64 seq) {
    call("promotion.dismiss", QJsonObject{{"vault", vaultId}, {"seq", seq}}, [this](const QJsonValue &) { refreshStatus(); });
}

void Backend::loadOwnFingerprint() {
    call("account.fingerprint", QJsonValue(), [this](const QJsonValue &r) {
        m_ownFingerprint = r.toObject().value("fingerprint").toString();
        emit membersChanged();
    });
}

void Backend::startCompromisedFlow(const QString &password, const QString &newPassword) {
    setBusy(true);
    m_daemon->call("account.compromised", QJsonObject{{"password", password}, {"new_password", newPassword}},
                   [this](const QJsonValue &r, const QString &error, int) {
                       setBusy(false);
                       if (!error.isEmpty()) {
                           emit compromisedFailed(error);
                           return;
                       }
                       const QJsonObject o = r.toObject();
                       QVariantMap kit = o.value("kit").toObject().toVariantMap();
                       // The Kit screen also tells what is still pending elsewhere.
                       kit.insert("waiting_for_manager", o.value("waiting_for_manager").toArray().toVariantList());
                       kit.insert("failed", o.value("failed").toArray().toVariantList());
                       setKit(kit);
                       loadDevices();
                       loadVaults();
                   });
}
