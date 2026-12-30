#pragma once

#include <QJsonValue>
#include <QObject>
#include <QVariantList>
#include <QVariantMap>

class DaemonClient;
class FilePicker;
class QTimer;

// Everything the window shows comes from the daemon. The backend keeps the
// current lists and selection, and drops all of it when the vault locks, so
// no decrypted item lingers in the GUI's memory.
class Backend : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    Q_PROPERTY(bool locked READ locked NOTIFY stateChanged)
    Q_PROPERTY(int accountCount READ accountCount NOTIFY stateChanged)
    // As contas deste dispositivo (e-mail e servidor), também com o cofre travado.
    Q_PROPERTY(QVariantList accounts READ accounts NOTIFY stateChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    Q_PROPERTY(QString syncState READ syncState NOTIFY syncChanged)
    Q_PROPERTY(qint64 lastSync READ lastSync NOTIFY syncChanged)
    Q_PROPERTY(QString requiredVersion READ requiredVersion NOTIFY syncChanged)
    Q_PROPERTY(bool swapOnDisk READ swapOnDisk NOTIFY stateChanged)
    Q_PROPERTY(bool screenLockIntegration READ screenLockIntegration NOTIFY stateChanged)
    Q_PROPERTY(QVariantList vaults READ vaults NOTIFY vaultsChanged)
    Q_PROPERTY(QString currentVault READ currentVault NOTIFY vaultsChanged)
    Q_PROPERTY(QVariantList items READ items NOTIFY itemsChanged)
    Q_PROPERTY(QString query READ query WRITE setQuery NOTIFY itemsChanged)
    // Filtro da barra lateral: "all", "favorites" ou um tipo de item ("login"…).
    Q_PROPERTY(QString filter READ filter WRITE setFilter NOTIFY itemsChanged)
    // Contagens do cofre atual, sem busca: all, favorites e uma por tipo.
    Q_PROPERTY(QVariantMap counts READ counts NOTIFY itemsChanged)
    Q_PROPERTY(QVariantMap selected READ selected NOTIFY selectedChanged)
    Q_PROPERTY(bool revealed READ revealed NOTIFY selectedChanged)
    Q_PROPERTY(QVariantList history READ history NOTIFY historyChanged)
    Q_PROPERTY(QVariantList trash READ trash NOTIFY trashChanged)
    Q_PROPERTY(QVariantMap prompt READ prompt NOTIFY promptChanged)
    // The window opened by `--prompt <id>` for a request that no longer exists.
    Q_PROPERTY(bool promptGone READ promptGone NOTIFY promptChanged)
    // The first status arrived: until then, "no accounts" only means "not known yet".
    Q_PROPERTY(bool statusKnown READ statusKnown NOTIFY stateChanged)
    Q_PROPERTY(QString generated READ generated NOTIFY generatedChanged)
    Q_PROPERTY(QString totpCode READ totpCode NOTIFY totpChanged)
    Q_PROPERTY(int totpRemaining READ totpRemaining NOTIFY totpChanged)
    Q_PROPERTY(int totpPeriod READ totpPeriod NOTIFY totpChanged)
    // Seconds the local clock is off from the server (0 when within 30 s).
    Q_PROPERTY(int clockSkew READ clockSkew NOTIFY stateChanged)
    Q_PROPERTY(bool extensionConnected READ extensionConnected NOTIFY stateChanged)
    // A extensão Chromium com o ID antigo, carregada à mão, ainda conecta.
    Q_PROPERTY(bool legacyExtension READ legacyExtension NOTIFY stateChanged)
    // "Iniciar com a sessão": o app sobe na bandeja ao entrar no Omarchy.
    Q_PROPERTY(bool autostart READ autostart WRITE setAutostart NOTIFY autostartChanged)
    Q_PROPERTY(QStringList missingTools READ missingTools NOTIFY stateChanged)
    Q_PROPERTY(bool wayland READ wayland NOTIFY stateChanged)
    Q_PROPERTY(QString daemonStartError READ daemonStartError NOTIFY connectedChanged)
    Q_PROPERTY(QVariantMap kit READ kit NOTIFY kitChanged)
    Q_PROPERTY(QVariantMap pairing READ pairing NOTIFY pairingChanged)
    Q_PROPERTY(QVariantList devices READ devices NOTIFY devicesChanged)
    Q_PROPERTY(QVariantMap settings READ settings NOTIFY settingsChanged)
    Q_PROPERTY(QVariantList integrity READ integrity NOTIFY integrityChanged)
    Q_PROPERTY(QVariantMap wifi READ wifi NOTIFY wifiChanged)
    Q_PROPERTY(QVariantMap watchtower READ watchtower NOTIFY watchtowerChanged)
    // Força da senha em edição: {score, length}, ou vazio. Vem de strengthFor().
    Q_PROPERTY(QVariantMap draftStrength READ draftStrength NOTIFY draftStrengthChanged)
    Q_PROPERTY(QVariantMap backups READ backups NOTIFY backupsChanged)
    Q_PROPERTY(bool watchtowerChecking READ watchtowerChecking NOTIFY watchtowerChanged)
    Q_PROPERTY(QVariantMap members READ members NOTIFY membersChanged)
    Q_PROPERTY(QVariantList pendingShares READ pendingShares NOTIFY pendingSharesChanged)
    Q_PROPERTY(QVariantList promotions READ promotions NOTIFY stateChanged)
    Q_PROPERTY(QString ownFingerprint READ ownFingerprint NOTIFY membersChanged)
    // Security keys: unlock button state (enrolled, password_required, library,
    // connected), the list in Settings and the second factor when signing in.
    Q_PROPERTY(QVariantMap securityKey READ securityKey NOTIFY stateChanged)
    Q_PROPERTY(bool quickUnlockAvailable READ quickUnlockAvailable NOTIFY stateChanged)
    Q_PROPERTY(bool fingerprint READ fingerprint NOTIFY stateChanged)
    Q_PROPERTY(bool quickUnlockEnabled READ quickUnlockEnabled NOTIFY stateChanged)
    Q_PROPERTY(QVariantMap securityKeys READ securityKeys NOTIFY securityKeysChanged)
    Q_PROPERTY(bool secondFactorNeeded READ secondFactorNeeded NOTIFY secondFactorChanged)

public:
    // `promptId`: the request a `--prompt <id>` window was opened for.
    explicit Backend(DaemonClient *daemon, QObject *parent = nullptr, const QString &promptId = {});

    bool connected() const;
    bool locked() const { return m_locked; }
    // The tray, the session start and the requests are this app's, not the
    // new one's. An older daemon has no choice to report.
    bool ownsBackground() const { return m_ownsBackground; }
    int accountCount() const { return m_accountCount; }
    QVariantList accounts() const { return m_accounts; }
    bool busy() const { return m_busy; }
    QString error() const { return m_error; }
    QString syncState() const { return m_syncState; }
    qint64 lastSync() const { return m_lastSync; }
    QString requiredVersion() const { return m_requiredVersion; }
    bool swapOnDisk() const { return m_swapOnDisk; }
    bool screenLockIntegration() const { return m_screenLock; }
    QVariantList vaults() const { return m_vaults; }
    QString currentVault() const { return m_currentVault; }
    QVariantList items() const { return m_items; }
    QString filter() const { return m_filter; }
    void setFilter(const QString &filter);
    QVariantMap counts() const { return m_counts; }
    QString query() const { return m_query; }
    QVariantMap selected() const { return m_selected; }
    bool revealed() const { return m_revealed; }
    QVariantList history() const { return m_history; }
    QVariantList trash() const { return m_trash; }
    QVariantMap prompt() const { return m_prompt; }
    bool promptGone() const { return m_promptGone; }
    bool statusKnown() const { return m_statusKnown; }
    QString generated() const { return m_generated; }
    QString totpCode() const { return m_totpCode; }
    int totpRemaining() const { return m_totpRemaining; }
    int totpPeriod() const { return m_totpPeriod; }
    int clockSkew() const { return m_clockSkew; }
    bool extensionConnected() const { return m_extensionConnected; }
    bool legacyExtension() const { return m_legacyExtension; }
    // Desligado por um arquivo do usuário em ~/.config/autostart com
    // Hidden=true, que cobre o /etc/xdg/autostart/omapasswd.desktop do pacote.
    bool autostart() const;
    void setAutostart(bool on);
    static QString autostartOverridePath();
    QStringList missingTools() const { return m_missingTools; }
    bool wayland() const { return m_wayland; }
    QString daemonStartError() const { return m_daemonStartError; }
    QVariantMap kit() const { return m_kit; }
    QVariantMap pairing() const { return m_pairing; }
    QVariantList devices() const { return m_devices; }
    QVariantMap settings() const { return m_settings; }
    QVariantList integrity() const { return m_integrity; }
    QVariantMap wifi() const { return m_wifi; }
    QVariantMap watchtower() const { return m_watchtower; }
    QVariantMap backups() const { return m_backups; }
    bool watchtowerChecking() const { return m_watchtowerChecking; }

    void setFilePicker(FilePicker *picker) { m_picker = picker; }

    void setQuery(const QString &query);

    Q_INVOKABLE void refreshStatus();
    Q_INVOKABLE void unlock(const QString &password);
    Q_INVOKABLE void unlockQuick();
    Q_INVOKABLE void lock();
    Q_INVOKABLE void sync();
    Q_INVOKABLE void addAccount(const QString &server, const QString &email, const QString &password,
                                const QString &secretKey, const QString &fingerprint,
                                const QString &securityKeyPin = QString());
    Q_INVOKABLE void selectVault(const QString &vaultId);
    Q_INVOKABLE void selectItem(const QString &vaultId, const QString &itemId);
    Q_INVOKABLE void reveal();
    Q_INVOKABLE void copy(const QString &field);
    Q_INVOKABLE void saveItem(const QVariantMap &item);
    Q_INVOKABLE QVariantMap newItem(const QString &kind) const;
    Q_INVOKABLE void deleteSelected();
    Q_INVOKABLE void loadHistory();
    Q_INVOKABLE void restoreRevision(qint64 rev);
    Q_INVOKABLE void loadTrash();
    Q_INVOKABLE void restoreFromTrash(const QString &vaultId, const QString &itemId);
    Q_INVOKABLE void generate(int length, bool symbols, int words);
    Q_INVOKABLE void answerPrompt(bool approved);
    // Answer with extra data, e.g. to remember an SSH approval until the vault locks.
    Q_INVOKABLE void answerPromptWith(const QVariantMap &answer);
    // Asks the daemon for the unlock panel, which runs in its own process.
    Q_INVOKABLE void showUnlock();
    Q_INVOKABLE void refreshTotp();
    // 2FA setup: validate a pasted secret, read a QR from the screen or an image.
    Q_INVOKABLE void checkTotp(const QString &text);
    Q_INVOKABLE void scanTotp(const QString &source);
    Q_INVOKABLE void markRecoveryCode(int index, bool used);
    Q_INVOKABLE void clearError();

    // Onboarding and devices.
    Q_INVOKABLE void registerAccount(const QString &server, const QString &invite, const QString &email,
                                     const QString &password, const QString &fingerprint);
    Q_INVOKABLE void joinPairing(const QString &qrText);
    Q_INVOKABLE void addAccountPaired(const QString &pairingId, const QString &password,
                                      const QString &securityKeyPin = QString());
    Q_INVOKABLE void scanQr(const QString &source);
    Q_INVOKABLE QVariantMap parseKitQr(const QString &text) const;
    Q_INVOKABLE void loadKit(const QString &password);
    Q_INVOKABLE void clearKit();
    Q_INVOKABLE void saveKitPdf();
    Q_INVOKABLE void startPairing();
    Q_INVOKABLE void cancelPairing();
    Q_INVOKABLE void loadDevices();
    Q_INVOKABLE void revokeDevice(const QString &deviceId, bool lostOrStolen);
    Q_INVOKABLE void loadSettings();
    Q_INVOKABLE void saveSettings(const QVariantMap &settings);
    Q_INVOKABLE void loadIntegrity();

    // Shared vaults.
    QVariantMap members() const { return m_members; }
    QVariantList pendingShares() const { return m_pendingShares; }
    QVariantList promotions() const { return m_promotions; }
    QString ownFingerprint() const { return m_ownFingerprint; }
    Q_INVOKABLE void loadOwnFingerprint();
    Q_INVOKABLE QVariantMap vaultById(const QString &vaultId) const;
    Q_INVOKABLE void createVault(const QString &name);
    Q_INVOKABLE void renameVault(const QString &vaultId, const QString &name);
    Q_INVOKABLE void loadMembers(const QString &vaultId);
    Q_INVOKABLE void shareVault(const QString &vaultId, const QString &email, const QString &permission,
                                const QString &fingerprint);
    Q_INVOKABLE void setMemberPermission(const QString &vaultId, const QString &accountId, const QString &permission);
    Q_INVOKABLE void removeMember(const QString &vaultId, const QString &accountId);
    Q_INVOKABLE void loadPendingShares();
    Q_INVOKABLE void acceptShare(const QString &vaultId, const QString &fingerprint);
    Q_INVOKABLE void dismissPromotion(const QString &vaultId, qint64 seq);
    QVariantMap securityKey() const { return m_securityKey; }
    bool quickUnlockAvailable() const { return m_quickUnlock; }
    bool fingerprint() const { return m_fingerprint; }
    bool quickUnlockEnabled() const { return m_quickUnlockEnabled; }
    QVariantMap securityKeys() const { return m_securityKeys; }
    bool secondFactorNeeded() const { return m_secondFactorNeeded; }
    Q_INVOKABLE void unlockWithSecurityKey(const QString &pin);
    Q_INVOKABLE void loadSecurityKeys();
    Q_INVOKABLE void addSecurityKey(const QString &name, const QString &pin);
    // `keep` lists the other keys that stay, as {method_id, pin}: each is touched again.
    Q_INVOKABLE void removeSecurityKey(const QString &methodId, const QString &password, const QVariantList &keep);
    Q_INVOKABLE void setRequireSecondFactor(bool required);
    // SSH keys: generated or imported by the daemon, which keeps the private key.
    Q_INVOKABLE void generateSshKey(const QString &title, const QString &kind);
    Q_INVOKABLE void pickSshKeyFile();
    Q_INVOKABLE void importSshKey(const QString &title, const QString &path, const QString &passphrase);
    // Wi-Fi: the system's networks and the vault's, backup, restore and the QR.
    Q_INVOKABLE void loadWifi();
    Q_INVOKABLE void backupWifi(const QStringList &ssids);
    Q_INVOKABLE void restoreWifi(const QVariantList &items, const QStringList &replace);
    Q_INVOKABLE void loadWifiQr(const QString &vaultId, const QString &itemId);
    Q_INVOKABLE void loadWatchtower();
    Q_INVOKABLE void checkWatchtower(bool force);
    Q_INVOKABLE void ignoreInWatchtower(const QString &vaultId, const QString &itemId, bool ignored);
    // Before saving a login with a new password: is it in a known breach?
    Q_INVOKABLE void checkBreach(const QString &password);
    // Estima a força da senha digitada, 150 ms depois da última tecla.
    Q_INVOKABLE void strengthFor(const QString &password, const QStringList &context = {});
    // O problema que a Watchtower apontou no item, pela prioridade vazada >
    // reutilizada > fraca > sem 2FA: {kind, count|others|strength}. kind é
    // "none" sem problema, "ignored" se o usuário dispensou; vazio enquanto a
    // Watchtower não carregou.
    Q_INVOKABLE QVariantMap watchtowerFor(const QString &vaultId, const QString &itemId) const;
    QVariantMap draftStrength() const { return m_draftStrength; }
    // Import: pick the file, preview (mapping is null until the user maps a
    // generic CSV), then commit or cancel.
    // Attachments of the selected item.
    Q_INVOKABLE void addAttachment();
    Q_INVOKABLE void saveAttachment(const QString &attachmentId, const QString &fileName);
    Q_INVOKABLE void removeAttachment(const QString &attachmentId);
    Q_INVOKABLE void pickImportFile();
    Q_INVOKABLE void previewImport(const QString &path, const QVariant &mapping, const QString &vaultId);
    Q_INVOKABLE void commitImport(const QString &id, const QString &vaultId, const QString &duplicates);
    Q_INVOKABLE void cancelImport(const QString &id);
    // Export: "backup" (password chosen now) or "json" (master password again).
    Q_INVOKABLE void exportData(const QString &format, const QString &vaultId, const QString &secret);
    Q_INVOKABLE void loadBackups();
    Q_INVOKABLE void runBackup();
    Q_INVOKABLE void verifyBackups();
    Q_INVOKABLE void chooseBackupFolder();
    Q_INVOKABLE void pickRestoreFile();
    Q_INVOKABLE void restoreBackup(const QString &path, const QString &password, const QString &masterPassword,
                                   const QString &secretKey);
    // Compromised account flow: new Secret Key, keys and Emergency Kit.
    Q_INVOKABLE void startCompromisedFlow(const QString &password, const QString &newPassword);

signals:
    void connectedChanged();
    void stateChanged();
    void busyChanged();
    void errorChanged();
    void syncChanged();
    void vaultsChanged();
    void itemsChanged();
    void selectedChanged();
    void historyChanged();
    void trashChanged();
    void promptChanged();
    // Someone else asked for the unlock while this panel was open.
    void promptFocusRequested();
    // The unlock panel can't help (no account, or no answer from the daemon).
    void unlockNeedsWindow();
    void generatedChanged();
    void totpChanged();
    void copied(const QString &field, int clearAfterSeconds);
    void saved(const QString &itemId);
    void needsFingerprint(const QString &fingerprint);
    void accountAdded();
    void kitChanged();
    void pairingChanged();
    void devicesChanged();
    void settingsChanged();
    void autostartChanged();
    // The Chromium extension with the old ID connected (once per daemon run).
    void legacyExtensionConnected();
    void integrityChanged();
    void wifiChanged();
    void wifiDone(const QString &action, const QVariantMap &result);
    void wifiFailed(const QString &message, bool denied);
    void wifiQrReady(const QString &ssid, const QString &svg);
    void watchtowerChanged();
    void attachmentDone(const QString &action, const QString &detail);
    void importPreviewed(const QString &path, const QVariantMap &preview);
    void importDone(const QVariantMap &result);
    void importFailed(const QString &message);
    void exportDone(const QString &format, const QVariantMap &result);
    void exportFailed(const QString &message);
    void backupsChanged();
    void backupsVerified(const QVariantList &results);
    void restoreInspected(const QString &path, const QVariantMap &kind);
    void restoreDone(const QVariantMap &result);
    void restoreFailed(const QString &message);
    // count: occurrences in breaches; -1 when unknown (check off or offline).
    void breachChecked(int count);
    void draftStrengthChanged();
    void qrScanned(const QString &text);
    void totpChecked(const QString &text, const QString &error);
    void totpScanned(const QString &text, const QString &issuer, const QString &account);
    void pairingJoined(const QString &pairingId, const QString &email, const QString &server);
    void kitSaved(const QString &path);
    void deviceRevoked(bool offerCompromisedFlow);
    void membersChanged();
    void pendingSharesChanged();
    void vaultCreated(const QString &vaultId);
    void shareNeedsConfirmation(const QString &email, const QString &fingerprint);
    void shared(const QString &email);
    void shareFailed(const QString &message, bool keyChanged);
    void compromisedFailed(const QString &message);
    void securityKeysChanged();
    void secondFactorChanged();
    void securityKeyAdded(const QString &name);
    void securityKeyRemoved();
    void securityKeyFailed(const QString &message);
    void sshKeyFilePicked(const QString &path);
    void sshKeyCreated(const QString &vaultId, const QString &itemId);
    void sshKeyFailed(const QString &message, bool needsPassphrase);

private:
    void onNotification(const QString &method, const QJsonValue &params);
    void reloadAll();
    void loadVaults();
    void loadItems();
    void dropDecrypted();
    void setBusy(bool busy);
    void setError(const QString &error);
    void call(const QString &method, const QJsonValue &params, std::function<void(const QJsonValue &)> onOk);
    void setKit(const QVariantMap &kit);
    void tryStartDaemon();
    // Shows a request, or queues it behind the one on screen (`front`: it goes first).
    void sendPromptAnswer(const QString &id, const QVariantMap &answer);
    // The vault was unlocked here: the panel's request gets its answer.
    void answerUnlockPrompt();
    void loadOwnPrompt();
    void setPromptGone();

    DaemonClient *m_daemon;
    bool m_locked = true;
    int m_accountCount = 0;
    QVariantList m_accounts;
    bool m_busy = false;
    QString m_error;
    QString m_syncState = "idle";
    qint64 m_lastSync = 0;
    QString m_requiredVersion;
    bool m_swapOnDisk = false;
    bool m_screenLock = false;
    QVariantList m_vaults;
    QString m_currentVault;
    QVariantList m_items;
    // A lista do cofre atual sem busca (para as contagens) e o resultado da
    // busca ou da lista antes do filtro da barra lateral.
    QVariantList m_vaultItems, m_found;
    QString m_filter = "all";
    QVariantMap m_counts;
    void applyFilter();
    QString m_query;
    QVariantMap m_selected;
    bool m_revealed = false;
    QVariantList m_history;
    QVariantList m_trash;
    QVariantMap m_prompt;
    QString m_promptId;
    bool m_ownPromptLoaded = false;
    bool m_promptGone = false;
    // The request ended while an unlock was still running; close after it.
    bool m_closeWhenIdle = false;
    bool m_statusKnown = false;
    int m_showSeq = 0;
    QString m_generated;
    QString m_totpCode;
    int m_totpRemaining = 0;
    int m_totpPeriod = 30;
    // Counts the current 2FA code down each second and fetches the next one.
    QTimer *m_totpTimer = nullptr;
    QTimer *m_strengthTimer = nullptr;
    QString m_strengthPassword;
    QStringList m_strengthContext;
    int m_strengthSeq = 0;
    QVariantMap m_draftStrength;
    int m_clockSkew = 0;
    bool m_extensionConnected = false;
    bool m_legacyExtension = false;
    QStringList m_missingTools;
    bool m_wayland = true;
    QString m_daemonStartError;
    bool m_triedStart = false;
    QVariantMap m_kit;
    QVariantMap m_pairing;
    QVariantList m_devices;
    QVariantMap m_settings;
    bool m_ownsBackground = true;
    QVariantList m_integrity;
    QVariantMap m_wifi;
    QVariantMap m_watchtower;
    QVariantMap m_backups;
    bool m_watchtowerChecking = false;
    QVariantMap m_members;
    QVariantList m_pendingShares;
    QVariantList m_promotions;
    QString m_ownFingerprint;
    QVariantMap m_securityKey;
    bool m_quickUnlock = false;
    bool m_fingerprint = false;
    bool m_quickUnlockEnabled = false;
    QVariantMap m_securityKeys;
    bool m_secondFactorNeeded = false;
    void setSecondFactorNeeded(bool needed);
    QString writableVault() const;
    void finishAddAccount(const QJsonValue &r, const QString &error, int code);
    FilePicker *m_picker = nullptr;
};
