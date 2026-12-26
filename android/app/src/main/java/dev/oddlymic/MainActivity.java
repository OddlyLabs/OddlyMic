package dev.oddlymic;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.*;
import android.content.pm.PackageManager;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.os.*;
import android.provider.Settings;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.View;
import android.widget.*;
import java.util.ArrayList;
import java.util.Date;

public final class MainActivity extends Activity {
    private static final int PAIRING_SCAN = 30;

    private FrameLayout rootShell;
    private LinearLayout topBar;
    private FrameLayout brandBadge;
    private ImageView brandIcon;
    private TextView headerTitle, headerSubtitle;
    private FrameLayout quickModeBtn;
    private ImageView quickModeIcon;
    private FrameLayout workspaceShell;
    private ScrollView workspaceScroll;
    private LinearLayout workspaceContent;
    private final LinearLayout[] tabPages = new LinearLayout[QoderFloatingDock.TAB_COUNT];
    private QoderFloatingDock dock;

    private EditText host, port, key;
    private TextView status, statusDetail, rootStatus, connectionStatus, permissionNotice;
    private TextView statusBadgeText;
    private View statusDot;
    private Button start, resume, importPairing, scanPairing, connectionCheck;
    private Button batteryButton, rootInstall, rootDisable, rootCheck;
    private RootOperations.Snapshot displayedRoot;
    private CheckBox udp, opus, autoDiscover;
    private Switch mute, dockCompactSwitch;
    private boolean syncingMute, syncingDockCompact;
    private boolean resumeRequested;
    private RecordingStart recordingStart = new RecordingStart();
    private boolean resumed;
    private boolean scanPending;
    private AlertDialog permissionDialog;

    private int activeTab = 0;
    private int insetTop = 0, insetBottom = 0;
    private QoderTheme.Family themeFamily;
    private QoderTheme.ColorMode colorMode;
    private QoderTheme.DockAppearance dockAppearance;
    private boolean dockCompact;
    private QoderTheme theme;

    private final ArrayList<LinearLayout> cards = new ArrayList<>();
    private final ArrayList<TextView> cardTitles = new ArrayList<>();
    private final ArrayList<TextView> captions = new ArrayList<>();
    private final ArrayList<TextView> hints = new ArrayList<>();
    private final ArrayList<TextView> primaryTexts = new ArrayList<>();
    private final ArrayList<View> dividers = new ArrayList<>();
    private final ArrayList<Button> secondaryButtons = new ArrayList<>();
    private final ArrayList<Button> primaryButtons = new ArrayList<>();
    private final ArrayList<EditText> inputFields = new ArrayList<>();
    private final ArrayList<CheckBox> checkBoxes = new ArrayList<>();
    private final ArrayList<LinearLayout> segmentedTracks = new ArrayList<>();

    private final TextView[] modeSegments = new TextView[QoderTheme.ColorMode.values().length];
    private final TextView[] dockSegments = new TextView[QoderTheme.DockAppearance.values().length];
    private final ThemeCardHolder[] themeCards = new ThemeCardHolder[QoderTheme.Family.values().length];
    private TextView footerText;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Runnable refresh = new Runnable() {
        @Override public void run() {
            boolean active = MicService.active();
            refreshStatus(active);
            boolean isMuted = Config.muted(MainActivity.this);
            if (mute.isChecked() != isMuted) setMuteChecked(isMuted);
            refreshRoot();
            refreshConnectionCheck();
            handler.postDelayed(this, 1000);
        }
    };

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        scanPending = state != null && state.getBoolean("scan_pending");

        themeFamily = QoderTheme.savedFamily(this);
        colorMode = QoderTheme.savedColorMode(this);
        dockAppearance = QoderTheme.savedDockAppearance(this);
        dockCompact = QoderTheme.savedDockCompact(this);
        theme = QoderTheme.of(themeFamily, QoderTheme.isDark(this, colorMode));

        rootShell = new FrameLayout(this);
        rootShell.setClipChildren(false);

        LinearLayout shellColumn = new LinearLayout(this);
        shellColumn.setOrientation(LinearLayout.VERTICAL);
        rootShell.addView(shellColumn, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));

        // ── Top Compact Header Bar ─────────────────────────────────────
        topBar = new LinearLayout(this);
        topBar.setOrientation(LinearLayout.HORIZONTAL);
        topBar.setGravity(Gravity.CENTER_VERTICAL);
        topBar.setPadding(dp(16), dp(10), dp(16), dp(10));
        shellColumn.addView(topBar, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        brandBadge = new FrameLayout(this);
        brandIcon = new ImageView(this);
        brandIcon.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
        brandBadge.addView(brandIcon, new FrameLayout.LayoutParams(dp(20), dp(20), Gravity.CENTER));
        topBar.addView(brandBadge, new LinearLayout.LayoutParams(dp(36), dp(36)));

        LinearLayout titleCol = new LinearLayout(this);
        titleCol.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams titleColLp = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        titleColLp.leftMargin = dp(10);
        topBar.addView(titleCol, titleColLp);

        headerTitle = new TextView(this);
        headerTitle.setText(R.string.app_name);
        headerTitle.setTextSize(18);
        headerTitle.setTypeface(Typeface.DEFAULT_BOLD);
        headerTitle.setSingleLine(true);
        titleCol.addView(headerTitle);

        headerSubtitle = new TextView(this);
        headerSubtitle.setText(R.string.header_subtitle);
        headerSubtitle.setTextSize(12);
        headerSubtitle.setSingleLine(true);
        titleCol.addView(headerSubtitle);

        quickModeBtn = new FrameLayout(this);
        quickModeBtn.setClickable(true);
        quickModeBtn.setFocusable(true);
        quickModeBtn.setContentDescription("切换浅色与深色模式");
        quickModeIcon = new ImageView(this);
        quickModeIcon.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
        quickModeBtn.addView(quickModeIcon, new FrameLayout.LayoutParams(dp(19), dp(19), Gravity.CENTER));
        quickModeBtn.setOnClickListener(v -> {
            QoderTheme.ColorMode next = theme.dark ? QoderTheme.ColorMode.LIGHT : QoderTheme.ColorMode.DARK;
            colorMode = next;
            QoderTheme.setColorMode(this, next);
            applyTheme(QoderTheme.of(themeFamily, QoderTheme.isDark(this, colorMode)));
        });
        topBar.addView(quickModeBtn, new LinearLayout.LayoutParams(dp(38), dp(38)));

        // ── Inset Rounded Workspace ────────────────────────────────────
        workspaceShell = new FrameLayout(this);
        LinearLayout.LayoutParams wsLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f);
        wsLp.leftMargin = dp(8);
        wsLp.rightMargin = dp(8);
        shellColumn.addView(workspaceShell, wsLp);

        workspaceScroll = new ScrollView(this);
        workspaceScroll.setVerticalScrollBarEnabled(false);
        workspaceScroll.setClipToPadding(false);
        workspaceShell.addView(workspaceScroll, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));

        workspaceContent = new LinearLayout(this);
        workspaceContent.setOrientation(LinearLayout.VERTICAL);
        workspaceScroll.addView(workspaceContent, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT));

        for (int i = 0; i < QoderFloatingDock.TAB_COUNT; i++) {
            LinearLayout page = new LinearLayout(this);
            page.setOrientation(LinearLayout.VERTICAL);
            page.setVisibility(i == 0 ? View.VISIBLE : View.GONE);
            workspaceContent.addView(page, new LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
            tabPages[i] = page;
        }

        SharedPreferences preferences = Config.prefs(this);

        buildHomeTab(tabPages[0]);
        buildConnectionTab(tabPages[1], preferences);
        buildDaemonTab(tabPages[2]);
        buildAppearanceTab(tabPages[3]);

        // ── Floating Dock Overlay ──────────────────────────────────────
        dock = new QoderFloatingDock(this);
        dock.setCompact(dockCompact, false);
        dock.setListener(new QoderFloatingDock.Listener() {
            @Override public void onTabSelected(int index) {
                switchTab(index, false);
            }
            @Override public void onCompactToggled(boolean compact) {
                dockCompact = compact;
                QoderTheme.setDockCompact(MainActivity.this, compact);
                setDockCompactSwitchChecked(compact);
                updateWorkspacePadding();
            }
        });
        FrameLayout.LayoutParams dockLp = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        dockLp.bottomMargin = dp(14);
        rootShell.addView(dock, dockLp);

        setContentView(rootShell);
        rootShell.setOnApplyWindowInsetsListener((view, insets) -> {
            insetTop = insets.getSystemWindowInsetTop();
            insetBottom = insets.getSystemWindowInsetBottom();
            updateInsets();
            return insets;
        });

        // Keep an unsaved draft across rotation in memory without touching Config.prefs or Bundle.
        for (View view : new View[]{host, port, key, udp, opus, autoDiscover}) view.setSaveEnabled(false);
        Object retained = getLastNonConfigurationInstance();
        if (retained instanceof ConnectionDraft) {
            ConnectionDraft draft = (ConnectionDraft) retained;
            recordingStart = draft.recordingStart;
            resumeRequested = draft.resumeRequested;
            activeTab = draft.activeTab >= 0 && draft.activeTab < QoderFloatingDock.TAB_COUNT ? draft.activeTab : 0;
            host.setText(draft.host);
            port.setText(draft.port);
            key.setText(draft.key);
            udp.setChecked(draft.udp);
            opus.setChecked(draft.opus);
            opus.setEnabled(draft.udp);
            autoDiscover.setChecked(draft.autoDiscover);
        }

        TextWatcher connectionEdits = new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence text, int start, int count, int after) { }
            @Override public void onTextChanged(CharSequence text, int start, int before, int count) { refreshConnectionCheck(); }
            @Override public void afterTextChanged(Editable text) { }
        };
        host.addTextChangedListener(connectionEdits);
        port.addTextChangedListener(connectionEdits);
        key.addTextChangedListener(connectionEdits);
        udp.setOnCheckedChangeListener((button, checked) -> {
            boolean running = MicService.active() || recordingStart.pending() || Config.enabled(this);
            opus.setEnabled(checked && !running);
            if (!checked) opus.setChecked(false);
            refreshConnectionCheck();
        });
        opus.setOnCheckedChangeListener((button, checked) -> refreshConnectionCheck());
        autoDiscover.setOnCheckedChangeListener((button, checked) -> refreshConnectionCheck());

        switchTab(activeTab, true);
        updateWorkspacePadding();
        applyTheme(theme);
        refreshRoot();
        refreshConnectionCheck();
        refreshStatus(MicService.active());
        consumeResumeIntent(getIntent());
    }

    private void buildHomeTab(LinearLayout page) {
        LinearLayout statusCard = card(page, null, false);

        LinearLayout statusRow = row(statusCard);
        statusRow.setGravity(Gravity.CENTER_VERTICAL);
        statusDot = new View(this);
        statusRow.addView(statusDot, new LinearLayout.LayoutParams(dp(10), dp(10)));

        status = text(statusRow, "准备连接", 19, true);
        status.setId(R.id.recording_status);
        status.setTypeface(Typeface.DEFAULT_BOLD);
        LinearLayout.LayoutParams statusLp = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        statusLp.leftMargin = dp(10);
        status.setLayoutParams(statusLp);

        statusBadgeText = new TextView(this);
        statusBadgeText.setTextSize(11.5f);
        statusBadgeText.setTypeface(Typeface.DEFAULT_BOLD);
        statusBadgeText.setPadding(dp(8), dp(3), dp(8), dp(3));
        statusBadgeText.setSingleLine(true);
        statusRow.addView(statusBadgeText);

        statusDetail = text(statusCard, "", 13.5f, false);
        statusDetail.setPadding(0, dp(6), 0, dp(2));
        hints.add(statusDetail);

        start = button(statusCard, "开始连接", true, view -> {
            if (MicService.active() || recordingStart.pending() || Config.enabled(this)) stopAll();
            else requestStart();
        });
        start.setId(R.id.recording_start);
        ((LinearLayout.LayoutParams) start.getLayoutParams()).height = dp(56);
        ((LinearLayout.LayoutParams) start.getLayoutParams()).topMargin = dp(14);

        resume = button(statusCard, "恢复连接", true, view -> {
            if (!resumed || MicService.active() || recordingStart.pending()) return;
            if (BootReceiver.canResume(this)) {
                recordingStart.resumeExisting();
                dispatchStart();
            } else {
                refreshStatus(MicService.active());
            }
        });
        resume.setId(R.id.recording_resume);

        permissionNotice = new TextView(this);
        permissionNotice.setId(R.id.recording_permission);
        permissionNotice.setText(R.string.mic_permission_denied);
        permissionNotice.setTextSize(13);
        permissionNotice.setLineSpacing(0, 1.25f);
        permissionNotice.setPadding(dp(12), dp(10), dp(12), dp(10));
        LinearLayout.LayoutParams permLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        permLp.topMargin = dp(10);
        statusCard.addView(permissionNotice, permLp);

        addDashedDivider(statusCard);

        mute = new Switch(this);
        mute.setText("静音（保持连接，仅发送静音）");
        mute.setTextSize(14.5f);
        mute.setPadding(0, dp(6), 0, dp(2));
        setMuteChecked(Config.muted(this));
        mute.setOnCheckedChangeListener((button, checked) -> {
            if (syncingMute) return;
            try {
                Config.setMuted(this, checked);
                refreshStatus(MicService.active());
            } catch (RuntimeException e) {
                toast(e.getMessage());
                button.post(() -> setMuteChecked(Config.muted(this)));
            }
        });
        statusCard.addView(mute, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        hint(statusCard, "静音时仍占用麦克风，重连后保持静音。结束采集请点击停止。");

        LinearLayout pairingCard = card(page, "设备配对", true);
        scanPairing = button(pairingCard, getString(R.string.pairing_scan), true, view -> scanPairing());
        scanPairing.setId(R.id.pairing_scan);
        importPairing = button(pairingCard, "粘贴电脑配对码", false, view -> importPairing());
        hint(pairingCard, "在电脑端点击「显示配对二维码」或「复制配对码」。导入只填入设置，开始连接后才保存。");

        footerText = new TextView(this);
        footerText.setText("48 kHz · 单声道 · 加密传输\n会议软件选择 OddlyMic Microphone（自有驱动）或 CABLE Output（VB-CABLE）");
        footerText.setTextSize(11.5f);
        footerText.setLineSpacing(0, 1.25f);
        footerText.setGravity(Gravity.CENTER);
        footerText.setPadding(dp(8), dp(16), dp(8), dp(4));
        page.addView(footerText);
    }

    private void buildConnectionTab(LinearLayout page, SharedPreferences preferences) {
        LinearLayout connCard = card(page, "连接设置", false);

        autoDiscover = check(connCard, "自动寻找已配对电脑（同一局域网）");
        autoDiscover.setChecked(preferences.getBoolean("auto_discover", false));
        autoDiscover.setId(R.id.connection_auto);

        caption(connCard, "电脑 IP 地址 · USB 模式填 127.0.0.1");
        host = field(connCard, preferences.getString("host", ""), "自动查找时可留空",
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        host.setId(R.id.connection_host);

        caption(connCard, "接收端口");
        port = field(connCard, Integer.toString(preferences.getInt("port", 48763)), "48763",
                InputType.TYPE_CLASS_NUMBER);
        port.setId(R.id.connection_port);

        caption(connCard, "配对密钥 · 64 位十六进制");
        String savedKey = "";
        try { savedKey = PairingStorage.read(preferences); }
        catch (IllegalStateException error) { hint(connCard, error.getMessage()); }
        key = field(connCard, savedKey, "从 Windows 接收端复制",
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        key.setId(R.id.connection_key);

        addDashedDivider(connCard);

        caption(connCard, "传输模式（电脑端须相同，USB 使用默认 TCP）");
        udp = check(connCard, getString(R.string.transport_udp));
        udp.setChecked(preferences.getBoolean("udp", false));
        udp.setId(R.id.connection_udp);

        opus = check(connCard, getString(R.string.transport_opus));
        opus.setChecked(udp.isChecked() && preferences.getBoolean("opus", false));
        opus.setEnabled(udp.isChecked());
        opus.setId(R.id.connection_opus);
        hint(connCard, "Opus 适合语音、流量更小；音乐或原始音频可保留 PCM。");

        LinearLayout diagCard = card(page, "局域网诊断", true);
        connectionCheck = button(diagCard, "检查局域网连接（不录音）", false, view -> requestConnectionCheck());
        connectionCheck.setId(R.id.connection_check);

        connectionStatus = new TextView(this);
        connectionStatus.setId(R.id.connection_result);
        connectionStatus.setText("尚未检查连接");
        connectionStatus.setTextSize(13.5f);
        connectionStatus.setLineSpacing(0, 1.25f);
        connectionStatus.setPadding(dp(12), dp(10), dp(12), dp(10));
        LinearLayout.LayoutParams connResLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        connResLp.topMargin = dp(10);
        diagCard.addView(connectionStatus, connResLp);
        hint(diagCard, "填写 IP 时定向检查，否则搜索局域网；约 2 秒，不保存设置。");
    }

    private void buildDaemonTab(LinearLayout page) {
        LinearLayout bgCard = card(page, "后台运行", false);
        hint(bgCard, "连接中会持续显示通知；电脑离线时自动重试。音频只发送给持有同一密钥的接收端。");
        batteryButton = button(bgCard, "允许后台运行（关闭电池优化）", false, view -> {
            Intent battery = new Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS);
            try { startActivity(battery); }
            catch (RuntimeException e) { toast("请在系统设置中关闭 OddlyMic 电池优化"); }
        });

        LinearLayout rootCard = card(page, "Root 守护", true);
        hint(rootCard, "授权后安装开机模块。首次解锁后恢复未停止的连接；进程被杀会重启，必要时短暂打开此界面。仅支持主用户。");

        rootStatus = new TextView(this);
        rootStatus.setText(R.string.root_unchecked);
        rootStatus.setTextSize(13.5f);
        rootStatus.setLineSpacing(0, 1.25f);
        rootStatus.setPadding(dp(12), dp(10), dp(12), dp(10));
        LinearLayout.LayoutParams rootResLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        rootResLp.topMargin = dp(10);
        rootCard.addView(rootStatus, rootResLp);

        rootInstall = button(rootCard, "授权并安装 Root 守护", false, view -> rootOperation(RootOperations.Action.INSTALL));
        rootCheck = button(rootCard, getString(R.string.root_check), false, view -> rootOperation(RootOperations.Action.CHECK));
        rootDisable = button(rootCard, "禁用 Root 守护", false, view -> rootOperation(RootOperations.Action.DISABLE));
        secondaryButtons.remove(rootDisable);
        hint(rootCard, getString(R.string.root_check_help));
    }

    private void buildAppearanceTab(LinearLayout page) {
        LinearLayout themeCard = card(page, "外观与主题", false);
        caption(themeCard, "色彩模式");

        LinearLayout modeTrack = segmentedTrack(themeCard);
        QoderTheme.ColorMode[] modes = QoderTheme.ColorMode.values();
        for (int i = 0; i < modes.length; i++) {
            final QoderTheme.ColorMode mode = modes[i];
            TextView seg = segmentItem(modeTrack, mode.label);
            seg.setOnClickListener(v -> {
                if (colorMode == mode) return;
                colorMode = mode;
                QoderTheme.setColorMode(this, mode);
                applyTheme(QoderTheme.of(themeFamily, QoderTheme.isDark(this, colorMode)));
            });
            modeSegments[i] = seg;
        }

        addDashedDivider(themeCard);
        caption(themeCard, "主题色系");

        QoderTheme.Family[] families = QoderTheme.Family.values();
        for (int rowIndex = 0; rowIndex < 2; rowIndex++) {
            LinearLayout gridRow = new LinearLayout(this);
            gridRow.setOrientation(LinearLayout.HORIZONTAL);
            LinearLayout.LayoutParams rowLp = new LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
            if (rowIndex > 0) rowLp.topMargin = dp(10);
            themeCard.addView(gridRow, rowLp);

            for (int col = 0; col < 2; col++) {
                int idx = rowIndex * 2 + col;
                final QoderTheme.Family family = families[idx];
                ThemeCardHolder holder = createThemePreviewCard(family);
                LinearLayout.LayoutParams cellLp = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
                if (col > 0) cellLp.leftMargin = dp(10);
                gridRow.addView(holder.container, cellLp);
                holder.container.setOnClickListener(v -> {
                    if (themeFamily == family) return;
                    themeFamily = family;
                    QoderTheme.setFamily(this, family);
                    applyTheme(QoderTheme.of(themeFamily, QoderTheme.isDark(this, colorMode)));
                });
                themeCards[idx] = holder;
            }
        }
        hint(themeCard, "切换主题立即生效，不会中断连接或清空未保存的连接草稿。");

        LinearLayout dockCard = card(page, "悬浮导航栏", true);
        caption(dockCard, "Dock 风格");
        LinearLayout dockTrack = segmentedTrack(dockCard);
        QoderTheme.DockAppearance[] appearances = QoderTheme.DockAppearance.values();
        for (int i = 0; i < appearances.length; i++) {
            final QoderTheme.DockAppearance app = appearances[i];
            TextView seg = segmentItem(dockTrack, app.label);
            seg.setOnClickListener(v -> {
                if (dockAppearance == app) return;
                dockAppearance = app;
                QoderTheme.setDockAppearance(this, app);
                applyTheme(theme);
            });
            dockSegments[i] = seg;
        }

        addDashedDivider(dockCard);

        dockCompactSwitch = new Switch(this);
        dockCompactSwitch.setText("紧凑胶囊模式");
        dockCompactSwitch.setTextSize(14.5f);
        dockCompactSwitch.setPadding(0, dp(6), 0, dp(2));
        setDockCompactSwitchChecked(dockCompact);
        dockCompactSwitch.setOnCheckedChangeListener((button, checked) -> {
            if (syncingDockCompact) return;
            dockCompact = checked;
            QoderTheme.setDockCompact(this, checked);
            dock.setCompact(checked, true);
            updateWorkspacePadding();
        });
        dockCard.addView(dockCompactSwitch, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        hint(dockCard, "开启后导航栏折叠为底部极简指示点胶囊，轻点任意位置即可展开。");
    }

    private ThemeCardHolder createThemePreviewCard(QoderTheme.Family family) {
        LinearLayout container = new LinearLayout(this);
        container.setOrientation(LinearLayout.VERTICAL);
        container.setPadding(dp(8), dp(8), dp(8), dp(10));
        container.setClickable(true);
        container.setFocusable(true);

        FrameLayout swatchFrame = new AspectRatioFrameLayout(this, 8f / 5f);
        ThemeSwatchView swatch = new ThemeSwatchView(this, family);
        swatchFrame.addView(swatch, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));

        FrameLayout checkBadge = new FrameLayout(this);
        ImageView checkIcon = new ImageView(this);
        checkIcon.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
        checkBadge.addView(checkIcon, new FrameLayout.LayoutParams(dp(12), dp(12), Gravity.CENTER));
        FrameLayout.LayoutParams badgeLp = new FrameLayout.LayoutParams(dp(20), dp(20), Gravity.TOP | Gravity.END);
        badgeLp.topMargin = dp(6);
        badgeLp.rightMargin = dp(6);
        swatchFrame.addView(checkBadge, badgeLp);

        container.addView(swatchFrame, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        LinearLayout labelRow = new LinearLayout(this);
        labelRow.setOrientation(LinearLayout.HORIZONTAL);
        labelRow.setGravity(Gravity.CENTER_VERTICAL);
        labelRow.setPadding(dp(4), dp(8), dp(4), 0);

        TextView label = new TextView(this);
        label.setText(family.label);
        label.setTextSize(13.5f);
        label.setTypeface(Typeface.DEFAULT_BOLD);
        label.setSingleLine(true);
        labelRow.addView(label, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f));

        TextView sub = new TextView(this);
        sub.setText(family.subtitle);
        sub.setTextSize(11);
        sub.setSingleLine(true);
        labelRow.addView(sub);

        container.addView(labelRow, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        return new ThemeCardHolder(family, container, swatch, checkBadge, checkIcon, label, sub);
    }

    private void switchTab(int index, boolean syncDock) {
        if (index < 0 || index >= QoderFloatingDock.TAB_COUNT) return;
        activeTab = index;
        for (int i = 0; i < QoderFloatingDock.TAB_COUNT; i++) {
            tabPages[i].setVisibility(i == index ? View.VISIBLE : View.GONE);
        }
        workspaceScroll.scrollTo(0, 0);
        if (syncDock) dock.setSelectedTab(index, false);
    }

    private void updateInsets() {
        topBar.setPadding(dp(16), insetTop + dp(10), dp(16), dp(10));
        FrameLayout.LayoutParams dockLp = (FrameLayout.LayoutParams) dock.getLayoutParams();
        dockLp.bottomMargin = insetBottom + dp(14);
        dock.setLayoutParams(dockLp);
        updateWorkspacePadding();
    }

    private void updateWorkspacePadding() {
        int dockClearance = dockCompact ? dp(64) : dp(96);
        workspaceContent.setPadding(dp(14), dp(14), dp(14), insetBottom + dockClearance);
    }

    private void applyTheme(QoderTheme t) {
        this.theme = t;
        float d = getResources().getDisplayMetrics().density;
        int stroke1 = Math.max(1, dp(1));

        t.applySystemBars(this);
        rootShell.setBackground(t.shellBackdrop());

        brandBadge.setBackground(t.rounded(t.primaryBg, t.primaryBorder, dp(11), stroke1));
        brandIcon.setImageDrawable(QoderIcons.icon(QoderIcons.Glyph.BRAND_MARK, t.primaryText, dp(20)));
        headerTitle.setTextColor(t.text);
        headerSubtitle.setTextColor(t.text2);

        quickModeBtn.setBackground(t.rippleRounded(t.elevated, t.border2, dp(11), stroke1, QoderTheme.withAlpha(t.highlight, 0x1A)));
        quickModeIcon.setImageDrawable(QoderIcons.icon(
                t.dark ? QoderIcons.Glyph.SUN : QoderIcons.Glyph.MOON, t.text2, dp(18)));

        workspaceShell.setBackground(t.topRounded(t.content, t.border3, dp(22), stroke1));

        for (LinearLayout card : cards) {
            card.setBackground(t.rounded(t.elevated, t.border3, dp(16), stroke1));
        }
        for (TextView title : cardTitles) {
            title.setTextColor(t.primaryText);
        }
        for (TextView cap : captions) {
            cap.setTextColor(t.text2);
        }
        for (TextView h : hints) {
            h.setTextColor(t.text3);
        }
        for (TextView p : primaryTexts) {
            p.setTextColor(t.text);
        }
        for (View div : dividers) {
            div.setBackground(t.dashedDividerDrawable(d));
        }
        for (Button btn : primaryButtons) {
            btn.setTextColor(t.textOnPrimary);
            btn.setBackground(t.primaryButtonBg(d));
        }
        for (Button btn : secondaryButtons) {
            btn.setTextColor(t.text);
            btn.setBackground(t.secondaryButtonBg(d));
        }
        Drawable qrDrawable = QoderIcons.icon(QoderIcons.Glyph.QR, t.textOnPrimary, dp(18));
        qrDrawable.setBounds(0, 0, dp(18), dp(18));
        scanPairing.setCompoundDrawables(qrDrawable, null, null, null);
        scanPairing.setCompoundDrawablePadding(dp(8));
        scanPairing.setPadding(dp(18), 0, dp(18), 0);
        Drawable keyDrawable = QoderIcons.icon(QoderIcons.Glyph.KEY, t.text, dp(17));
        keyDrawable.setBounds(0, 0, dp(17), dp(17));
        importPairing.setCompoundDrawables(keyDrawable, null, null, null);
        importPairing.setCompoundDrawablePadding(dp(8));
        importPairing.setPadding(dp(18), 0, dp(18), 0);
        for (EditText et : inputFields) {
            et.setTextColor(t.enabledTextColors());
            et.setHintTextColor(t.text3);
            et.setBackground(t.inputFieldBg(d));
        }
        for (CheckBox cb : checkBoxes) {
            cb.setTextColor(t.enabledTextColors());
            cb.setButtonTintList(t.checkBoxTint());
        }
        for (LinearLayout track : segmentedTracks) {
            track.setBackground(t.rounded(t.fill3, t.border3, dp(12), stroke1));
        }

        mute.setTextColor(t.text);
        mute.setThumbTintList(t.switchThumbTint());
        mute.setTrackTintList(t.switchTrackTint());

        dockCompactSwitch.setTextColor(t.text);
        dockCompactSwitch.setThumbTintList(t.switchThumbTint());
        dockCompactSwitch.setTrackTintList(t.switchTrackTint());

        permissionNotice.setTextColor(t.warn);
        permissionNotice.setBackground(t.rounded(t.warnBg, QoderTheme.withAlpha(t.warn, 0x66), dp(10), stroke1));

        rootStatus.setTextColor(t.text);
        rootStatus.setBackground(t.rounded(t.content, t.border2, dp(10), stroke1));
        rootDisable.setTextColor(t.error);
        rootDisable.setBackground(t.tintedButtonBg(t.errorBg, QoderTheme.withAlpha(t.error, 0x70), t.error, d));

        if (footerText != null) footerText.setTextColor(t.text3);

        QoderTheme.ColorMode[] modes = QoderTheme.ColorMode.values();
        QoderIcons.Glyph[] modeGlyphs = {
                QoderIcons.Glyph.MONITOR, QoderIcons.Glyph.SUN, QoderIcons.Glyph.MOON
        };
        for (int i = 0; i < modes.length; i++) {
            boolean selected = modes[i] == colorMode;
            styleSegment(modeSegments[i], selected, t, stroke1);
            int iconColor = selected ? t.primaryText : t.text2;
            Drawable icon = QoderIcons.icon(modeGlyphs[i], iconColor, dp(14));
            icon.setBounds(0, 0, dp(14), dp(14));
            modeSegments[i].setCompoundDrawables(icon, null, null, null);
            modeSegments[i].setCompoundDrawablePadding(dp(5));
            modeSegments[i].setPadding(dp(10), 0, dp(10), 0);
        }

        // Update DockAppearance segmented control
        QoderTheme.DockAppearance[] apps = QoderTheme.DockAppearance.values();
        for (int i = 0; i < apps.length; i++) {
            boolean selected = apps[i] == dockAppearance;
            styleSegment(dockSegments[i], selected, t, stroke1);
        }

        // Update 2x2 Qoder theme preview cards
        boolean previewDark = t.dark;
        for (ThemeCardHolder holder : themeCards) {
            boolean selected = holder.family == themeFamily;
            QoderTheme sample = QoderTheme.of(holder.family, previewDark);
            holder.swatch.setSampleTheme(sample);
            holder.container.setBackground(t.rippleRounded(
                    selected ? t.primaryBg : t.content,
                    selected ? t.primary : t.border2,
                    dp(14), selected ? Math.max(2, dp(2)) : stroke1,
                    QoderTheme.withAlpha(t.primary, 0x22)));
            holder.label.setTextColor(selected ? t.primaryText : t.text);
            holder.subtitle.setTextColor(t.text3);
            if (selected) {
                GradientDrawable circle = new GradientDrawable();
                circle.setShape(GradientDrawable.OVAL);
                circle.setColor(t.primary);
                holder.checkBadge.setBackground(circle);
                holder.checkIcon.setImageDrawable(QoderIcons.icon(QoderIcons.Glyph.CHECK, t.textOnPrimary, dp(12)));
                holder.checkBadge.setVisibility(View.VISIBLE);
            } else {
                holder.checkBadge.setVisibility(View.GONE);
            }
        }

        dock.applyTheme(t, dockAppearance);
        refreshStatus(MicService.active());
        refreshConnectionCheck();
    }

    private void styleSegment(TextView seg, boolean selected, QoderTheme t, int stroke1) {
        seg.setTextColor(selected ? t.primaryText : t.text2);
        seg.setTypeface(selected ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        if (selected) {
            seg.setBackground(t.rounded(t.content, t.primaryBorder, dp(9), stroke1));
        } else {
            seg.setBackground(t.rippleRounded(0x00000000, 0x00000000, dp(9), 0, QoderTheme.withAlpha(t.highlight, 0x16)));
        }
    }

    private void setMuteChecked(boolean checked) {
        syncingMute = true;
        try { mute.setChecked(checked); }
        finally { syncingMute = false; }
    }

    private void setDockCompactSwitchChecked(boolean checked) {
        syncingDockCompact = true;
        try { dockCompactSwitch.setChecked(checked); }
        finally { syncingDockCompact = false; }
    }

    private void stopAll() {
        recordingStart.cancel();
        resumeRequested = false;
        MicService.stopByUser(this);
        refreshStatus(MicService.active());
    }

    private void refreshStatus(boolean active) {
        float d = getResources().getDisplayMetrics().density;
        int stroke1 = Math.max(1, dp(1));
        String detail = MicService.status == null ? "" : MicService.status;
        int color;
        int badgeBg;
        String headline;
        String badgeLabel;
        boolean dockActive = false;
        boolean dockWarn = false;

        if (recordingStart.pending()) {
            headline = "等待权限或返回前台…";
            badgeLabel = "等待中";
            color = theme.warn;
            badgeBg = theme.warnBg;
            dockWarn = true;
        } else if (active && Config.muted(this)) {
            headline = getString(R.string.mic_active) + " · 静音";
            badgeLabel = "已静音";
            color = theme.warn;
            badgeBg = theme.warnBg;
            dockWarn = true;
        } else if (active) {
            headline = getString(R.string.mic_active);
            badgeLabel = "传输中";
            color = theme.success;
            badgeBg = theme.successBg;
            dockActive = true;
        } else if (Config.enabled(this)) {
            headline = "连接待恢复";
            badgeLabel = "待恢复";
            color = theme.warn;
            badgeBg = theme.warnBg;
            dockWarn = true;
        } else {
            headline = getString(R.string.mic_stopped);
            badgeLabel = "就绪";
            color = theme.text2;
            badgeBg = theme.fill3;
        }

        status.setText(headline);
        status.setTextColor(active || recordingStart.pending() || Config.enabled(this) ? color : theme.text);
        statusBadgeText.setText(badgeLabel);
        statusBadgeText.setTextColor(color);
        statusBadgeText.setBackground(theme.rounded(badgeBg, QoderTheme.withAlpha(color, 0x55), dp(10), stroke1));

        if (!detail.contentEquals(statusDetail.getText())) statusDetail.setText(detail);
        statusDetail.setVisibility(detail.isEmpty() ? View.GONE : View.VISIBLE);

        GradientDrawable dot = new GradientDrawable();
        dot.setShape(GradientDrawable.OVAL);
        dot.setColor(color);
        statusDot.setBackground(dot);
        dock.setLiveState(dockActive, dockWarn);

        boolean running = active || recordingStart.pending() || Config.enabled(this);
        resume.setVisibility(!active && !recordingStart.pending() && Config.enabled(this) ? View.VISIBLE : View.GONE);
        permissionNotice.setVisibility(!running && PermissionGuidance.needsExplanation(this, Manifest.permission.RECORD_AUDIO)
                ? View.VISIBLE : View.GONE);

        start.setText(running ? "停止录音和自动连接" : "开始连接");
        if (running) {
            start.setTextColor(theme.error);
            start.setBackground(theme.tintedButtonBg(theme.errorBg, QoderTheme.withAlpha(theme.error, 0x99), theme.error, d));
        } else {
            start.setTextColor(theme.textOnPrimary);
            start.setBackground(theme.primaryButtonBg(d));
        }
        enable(start, true);
        for (View view : new View[]{host, port, key, udp, autoDiscover}) view.setEnabled(!running);
        opus.setEnabled(!running && udp.isChecked());
        enable(importPairing, !running && !scanPending);
        enable(scanPairing, !running && !scanPending);
    }

    private static final class ConnectionDraft {
        final String host, port, key;
        final boolean udp, opus, autoDiscover;
        final RecordingStart recordingStart;
        final boolean resumeRequested;
        final int activeTab;

        ConnectionDraft(String host, String port, String key, boolean udp, boolean opus, boolean autoDiscover,
                RecordingStart recordingStart, boolean resumeRequested, int activeTab) {
            this.host = host;
            this.port = port;
            this.key = key;
            this.udp = udp;
            this.opus = opus;
            this.autoDiscover = autoDiscover;
            this.recordingStart = recordingStart;
            this.resumeRequested = resumeRequested;
            this.activeTab = activeTab;
        }
    }

    @Override public Object onRetainNonConfigurationInstance() {
        return new ConnectionDraft(
                host.getText().toString(), port.getText().toString(), key.getText().toString(),
                udp.isChecked(), opus.isChecked(), autoDiscover.isChecked(),
                recordingStart, resumeRequested, activeTab);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        consumeResumeIntent(intent);
        if (resumed) applyResumeRequest();
    }

    private void consumeResumeIntent(Intent intent) {
        resumeRequested |= intent.getBooleanExtra("root_resume", false) || intent.getBooleanExtra("resume_recording", false);
        intent.removeExtra("root_resume");
        intent.removeExtra("resume_recording");
    }

    private void applyResumeRequest() {
        boolean enabled = BootReceiver.canResume(this);
        if (resumeRequested) {
            resumeRequested = false;
            if (enabled && !MicService.active()) recordingStart.resumeExisting();
        }
        dispatchStart();
    }

    @Override protected void onPostResume() {
        super.onPostResume();
        resumed = true;
        applyResumeRequest();
    }

    @Override protected void onResume() {
        super.onResume();
        handler.post(refresh);
    }

    @Override protected void onPause() {
        resumed = false;
        handler.removeCallbacks(refresh);
        super.onPause();
    }

    @Override protected void onDestroy() {
        if (permissionDialog != null) permissionDialog.dismiss();
        if (!isChangingConfigurations()) recordingStart.cancel();
        super.onDestroy();
    }

    private void requestStart() {
        requestStart(false);
    }

    private void requestStart(boolean explained) {
        try {
            if (MicService.active() || recordingStart.pending() || Config.enabled(this)) return;
            if (!resumed || isFinishing() || isDestroyed()) return;
            if (!explained && PermissionGuidance.needsExplanation(this, Manifest.permission.RECORD_AUDIO)) {
                if (permissionDialog == null || !permissionDialog.isShowing()) {
                    permissionDialog = PermissionGuidance.explain(this, Manifest.permission.RECORD_AUDIO,
                            R.string.mic_permission_title, R.string.mic_permission_rationale, R.string.mic_permission_unavailable,
                            () -> requestStart(true));
                }
                return;
            }
            String address = host.getText().toString().trim();
            int number = Integer.parseInt(port.getText().toString());
            if (number < 1 || number > 65535) throw new IllegalArgumentException("端口范围是 1–65535");
            String secret = key.getText().toString().trim();
            if (!secret.matches("[0-9a-fA-F]{64}")) throw new IllegalArgumentException("密钥应为 64 位十六进制字符");
            NativeBridge.validateSettings(address, number, secret, autoDiscover.isChecked());
            if (!PairingStorage.save(Config.prefs(this).edit(), secret)
                    .putString("host", address)
                    .putInt("port", number)
                    .putBoolean("udp", udp.isChecked())
                    .putBoolean("opus", udp.isChecked() && opus.isChecked())
                    .putBoolean("auto_discover", autoDiscover.isChecked())
                    .commit()) {
                throw new IllegalStateException("无法保存连接设置");
            }
            ArrayList<String> permissions = new ArrayList<>();
            if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                permissions.add(Manifest.permission.RECORD_AUDIO);
            }
            if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                permissions.add(Manifest.permission.POST_NOTIFICATIONS);
            }
            if (!permissions.isEmpty()) {
                int request = recordingStart.awaitPermission();
                try { requestPermissions(permissions.toArray(new String[0]), request); }
                catch (RuntimeException failure) { recordingStart.cancel(); throw failure; }
            } else {
                recordingStart.userStart();
                dispatchStart();
            }
            refreshStatus(MicService.active());
        } catch (RuntimeException e) {
            refreshStatus(MicService.active());
            toast(e.getMessage());
        }
    }

    private void importPairing() {
        float d = getResources().getDisplayMetrics().density;
        FrameLayout wrapper = new FrameLayout(this);
        wrapper.setPadding(dp(20), dp(12), dp(20), dp(4));
        EditText text = new EditText(this);
        text.setHint("粘贴 Windows 端复制的 ODDLYMIC1 配对码");
        text.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        text.setSingleLine(false);
        text.setTextColor(theme.text);
        text.setHintTextColor(theme.text3);
        text.setBackground(theme.inputFieldBg(d));
        text.setPadding(dp(12), dp(10), dp(12), dp(10));
        wrapper.addView(text, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT));
        AlertDialog dialog = new AlertDialog.Builder(this, QoderTheme.dialogThemeRes(this))
                .setTitle("导入配对码")
                .setMessage("配对码包含连接密钥，请仅在自己的设备之间传递。导入后仍需点击开始连接。")
                .setView(wrapper)
                .setNegativeButton("取消", null)
                .setPositiveButton("导入", null)
                .create();
        dialog.setOnShowListener(ignored -> dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(view -> {
            try {
                applyPairing(text.getText().toString());
                dialog.dismiss();
            } catch (RuntimeException e) {
                text.setError(e.getMessage());
            }
        }));
        dialog.show();
    }

    void applyPairing(String text) {
        if (MicService.active() || recordingStart.pending() || Config.enabled(this)) {
            throw new IllegalStateException("请先停止录音或完成录音权限请求，再更换配对");
        }
        PairingInvitation invitation = PairingInvitation.parse(text);
        host.setText(invitation.host);
        port.setText(invitation.port);
        key.setText(invitation.key);
        udp.setChecked(invitation.udp);
        opus.setChecked(invitation.opus);
        autoDiscover.setChecked(invitation.autoDiscover);
        toast("已填入连接设置，点击开始连接后保存");
    }

    private void scanPairing() {
        if (MicService.active() || recordingStart.pending() || Config.enabled(this) || scanPending) return;
        scanPending = true;
        try { startActivityForResult(new Intent(this, PairingScanActivity.class), PAIRING_SCAN); }
        catch (RuntimeException error) { scanPending = false; toast("无法打开扫码页，可继续使用文本导入"); }
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PAIRING_SCAN || !scanPending) return;
        scanPending = false;
        if (result == RESULT_OK && data != null) {
            try { applyPairing(data.getStringExtra(PairingScanActivity.RESULT_PAIRING)); }
            catch (RuntimeException error) { toast("无法填入配对设置，请停止录音后重新扫码"); }
        }
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        state.putBoolean("scan_pending", scanPending);
        super.onSaveInstanceState(state);
    }

    @Override public void onRequestPermissionsResult(int request, String[] names, int[] grants) {
        super.onRequestPermissionsResult(request, names, grants);
        if (isFinishing() || isDestroyed()) return;
        boolean permitted = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
        boolean completed = names.length > 0 && names.length == grants.length;
        for (int i = 0; i < Math.min(names.length, grants.length); i++) {
            if (Manifest.permission.RECORD_AUDIO.equals(names[i]) && grants[i] != PackageManager.PERMISSION_GRANTED) {
                permitted = false;
            }
        }
        if (!recordingStart.permissionResult(request, completed && permitted)) return;
        PermissionGuidance.recordResult(this, Manifest.permission.RECORD_AUDIO, names, grants);
        if (!permitted) MicService.stopAfterPermissionLoss(this);
        dispatchStart();
    }

    private void dispatchStart() {
        try {
            recordingStart.dispatch(resumed, new RecordingStart.Target() {
                @Override public boolean microphoneAllowed() {
                    return checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
                }
                @Override public boolean recoveryEnabled() { return Config.enabled(MainActivity.this); }
                @Override public void enable() { Config.setEnabled(MainActivity.this, true); }
                @Override public void launch() { startService(new Intent(MainActivity.this, MicService.class)); }
                @Override public void permissionLost() { MicService.stopAfterPermissionLoss(MainActivity.this); }
                @Override public void launchFailed() { MicService.stopAfterStartFailure(MainActivity.this); }
            });
        } catch (RuntimeException e) {
            toast("启动失败：" + e.getMessage());
        }
        refreshStatus(MicService.active());
    }

    private void requestConnectionCheck() {
        if (ConnectionDiagnostics.INSTANCE.snapshot().busy) return;
        try {
            ConnectionDiagnostics.Input input = new ConnectionDiagnostics.Input(
                    host.getText().toString(), port.getText().toString(), key.getText().toString(),
                    udp.isChecked(), opus.isChecked(), autoDiscover.isChecked());
            NativeBridge.validateSettings(input.host, input.port, input.key, input.autoDiscover);
            ConnectionDiagnostics.INSTANCE.start(input);
            refreshConnectionCheck();
        } catch (RuntimeException failure) {
            toast(failure.getMessage());
        } catch (LinkageError failure) {
            toast("无法加载连接检查组件，请重新安装完整应用");
        }
    }

    private void refreshConnectionCheck() {
        ConnectionDiagnostics.Snapshot current = ConnectionDiagnostics.INSTANCE.snapshot();
        enable(connectionCheck, !current.busy);
        String text;
        int stateKind = 0; // 0 = neutral, 1 = match, 2 = warn
        if (current.fingerprint == null) {
            text = "尚未检查连接";
        } else {
            boolean same = current.fingerprint.equals(ConnectionDiagnostics.fingerprint(
                    host.getText().toString(), port.getText().toString(), key.getText().toString(),
                    udp.isChecked(), opus.isChecked(), autoDiscover.isChecked()));
            if (!same) {
                text = current.busy ? "正在检查此前设置；当前设置已修改，完成后请重新检查。" : "设置已修改，请重新检查连接。";
                stateKind = 2;
            } else if (current.busy) {
                text = current.summary + "\n正在检查发现服务…";
                stateKind = 2;
            } else {
                String time = android.text.format.DateFormat.getDateFormat(this).format(new Date(current.finishedAt))
                        + " " + android.text.format.DateFormat.getTimeFormat(this).format(new Date(current.finishedAt));
                text = "检查于 " + time + "\n" + current.summary + "\n" + current.message;
                stateKind = text.contains("匹配") && !text.contains("不匹配") ? 1 : 2;
            }
        }
        if (!text.contentEquals(connectionStatus.getText())) connectionStatus.setText(text);
        int stroke1 = Math.max(1, dp(1));
        if (stateKind == 1) {
            connectionStatus.setTextColor(theme.text);
            connectionStatus.setBackground(theme.rounded(theme.successBg, QoderTheme.withAlpha(theme.success, 0x88), dp(10), stroke1));
        } else if (stateKind == 2) {
            connectionStatus.setTextColor(theme.text);
            connectionStatus.setBackground(theme.rounded(theme.warnBg, QoderTheme.withAlpha(theme.warn, 0x88), dp(10), stroke1));
        } else {
            connectionStatus.setTextColor(theme.text3);
            connectionStatus.setBackground(theme.rounded(theme.content, theme.border2, dp(10), stroke1));
        }
    }

    private void rootOperation(RootOperations.Action action) {
        RootManager.request(this, action);
        refreshRoot();
    }

    private void refreshRoot() {
        RootOperations.Snapshot current = RootManager.snapshot();
        if (current == displayedRoot) return;
        displayedRoot = current;
        enable(rootInstall, !current.busy);
        enable(rootDisable, !current.busy);
        enable(rootCheck, !current.busy);
        if (current.action == null) {
            rootStatus.setText(R.string.root_unchecked);
            return;
        }
        String action = getString(current.action == RootOperations.Action.INSTALL ? R.string.root_install_action
                : current.action == RootOperations.Action.DISABLE ? R.string.root_disable_action : R.string.root_check);
        if (current.busy) {
            rootStatus.setText(getString(R.string.root_request, action));
        } else {
            String time = android.text.format.DateFormat.getDateFormat(this).format(new Date(current.finishedAt))
                    + " " + android.text.format.DateFormat.getTimeFormat(this).format(new Date(current.finishedAt));
            String result = current.error != null ? current.error : current.result.describe();
            rootStatus.setText(getString(R.string.root_result, action, time, result));
        }
    }

    // ── View Helpers ───────────────────────────────────────────────────
    private LinearLayout card(LinearLayout parent, String title, boolean topSpace) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(dp(16), dp(16), dp(16), dp(16));
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        if (topSpace) params.topMargin = dp(12);
        parent.addView(card, params);
        cards.add(card);
        if (title != null) {
            TextView t = new TextView(this);
            t.setText(title);
            t.setTextSize(15);
            t.setTypeface(Typeface.DEFAULT_BOLD);
            t.setPadding(0, 0, 0, dp(4));
            card.addView(t);
            cardTitles.add(t);
        }
        return card;
    }

    private LinearLayout row(LinearLayout parent) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        parent.addView(row, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        return row;
    }

    private TextView text(LinearLayout parent, String value, float size, boolean primary) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(size);
        view.setLineSpacing(0, 1.2f);
        parent.addView(view);
        if (primary) primaryTexts.add(view);
        return view;
    }

    private void caption(LinearLayout parent, String value) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(12.5f);
        view.setTypeface(Typeface.DEFAULT_BOLD);
        view.setPadding(0, dp(12), 0, dp(6));
        parent.addView(view);
        captions.add(view);
    }

    private void hint(LinearLayout parent, String value) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(12);
        view.setLineSpacing(0, 1.25f);
        view.setPadding(0, dp(8), 0, 0);
        parent.addView(view);
        hints.add(view);
    }

    private void addDashedDivider(LinearLayout parent) {
        View line = new View(this);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, Math.max(2, dp(2)));
        lp.topMargin = dp(14);
        lp.bottomMargin = dp(8);
        parent.addView(line, lp);
        dividers.add(line);
    }

    private EditText field(LinearLayout parent, String value, String hintText, int input) {
        EditText view = new EditText(this);
        view.setText(value);
        view.setHint(hintText);
        view.setTextSize(15.5f);
        view.setSingleLine(true);
        view.setInputType(input);
        view.setPadding(dp(14), dp(11), dp(14), dp(11));
        parent.addView(view, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        inputFields.add(view);
        return view;
    }

    private CheckBox check(LinearLayout parent, String label) {
        CheckBox box = new CheckBox(this);
        box.setText(label);
        box.setTextSize(14.5f);
        box.setPadding(dp(6), dp(9), 0, dp(9));
        parent.addView(box, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        checkBoxes.add(box);
        return box;
    }

    private Button button(LinearLayout parent, String label, boolean primary, View.OnClickListener action) {
        Button view = new Button(this);
        view.setText(label);
        view.setAllCaps(false);
        view.setTextSize(15);
        view.setStateListAnimator(null);
        view.setOnClickListener(action);
        view.setTypeface(primary ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(48));
        params.topMargin = dp(10);
        parent.addView(view, params);
        if (primary) primaryButtons.add(view);
        else secondaryButtons.add(view);
        return view;
    }

    private LinearLayout segmentedTrack(LinearLayout parent) {
        LinearLayout track = new LinearLayout(this);
        track.setOrientation(LinearLayout.HORIZONTAL);
        track.setPadding(dp(4), dp(4), dp(4), dp(4));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(42));
        parent.addView(track, lp);
        segmentedTracks.add(track);
        return track;
    }

    private TextView segmentItem(LinearLayout track, String label) {
        TextView seg = new TextView(this);
        seg.setText(label);
        seg.setTextSize(13);
        seg.setGravity(Gravity.CENTER);
        seg.setSingleLine(true);
        seg.setClickable(true);
        seg.setFocusable(true);
        track.addView(seg, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, 1f));
        return seg;
    }

    private void enable(View view, boolean enabled) {
        view.setEnabled(enabled);
        view.setAlpha(enabled ? 1f : 0.45f);
    }

    private int dp(int value) {
        return Math.round(getResources().getDisplayMetrics().density * value);
    }

    private void toast(String value) {
        Toast.makeText(this, value, Toast.LENGTH_LONG).show();
    }

    private static final class ThemeCardHolder {
        final QoderTheme.Family family;
        final LinearLayout container;
        final ThemeSwatchView swatch;
        final FrameLayout checkBadge;
        final ImageView checkIcon;
        final TextView label;
        final TextView subtitle;

        ThemeCardHolder(QoderTheme.Family family, LinearLayout container, ThemeSwatchView swatch,
                FrameLayout checkBadge, ImageView checkIcon, TextView label, TextView subtitle) {
            this.family = family;
            this.container = container;
            this.swatch = swatch;
            this.checkBadge = checkBadge;
            this.checkIcon = checkIcon;
            this.label = label;
            this.subtitle = subtitle;
        }
    }

    private static final class AspectRatioFrameLayout extends FrameLayout {
        private final float ratio;

        AspectRatioFrameLayout(Context context, float ratio) {
            super(context);
            this.ratio = ratio;
        }

        @Override protected void onMeasure(int widthMeasureSpec, int heightMeasureSpec) {
            int width = MeasureSpec.getSize(widthMeasureSpec);
            if (width > 0) {
                int height = Math.round(width / ratio);
                super.onMeasure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
                        MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY));
            } else {
                super.onMeasure(widthMeasureSpec, heightMeasureSpec);
            }
        }
    }

    private static final class ThemeSwatchView extends View {
        private QoderTheme sample;
        private LinearGradient bgGradient;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint strokePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF rect = new RectF();
        private final float density;

        ThemeSwatchView(Context context, QoderTheme.Family family) {
            super(context);
            density = context.getResources().getDisplayMetrics().density;
            sample = QoderTheme.of(family, false);
            strokePaint.setStyle(Paint.Style.STROKE);
        }

        void setSampleTheme(QoderTheme sample) {
            this.sample = sample;
            rebuildShader(getHeight());
            invalidate();
        }

        private void rebuildShader(int h) {
            if (h > 0 && sample.swatchBgTop != sample.swatchBgBot) {
                bgGradient = new LinearGradient(0f, 0f, 0f, h, sample.swatchBgTop, sample.swatchBgBot, Shader.TileMode.CLAMP);
            } else {
                bgGradient = null;
            }
        }

        @Override protected void onSizeChanged(int w, int h, int oldw, int oldh) {
            super.onSizeChanged(w, h, oldw, oldh);
            rebuildShader(h);
        }

        @Override protected void onDraw(Canvas canvas) {
            float w = getWidth();
            float h = getHeight();
            if (w <= 0f || h <= 0f) return;

            float radius = 9f * density;
            float stroke = Math.max(1f, density);
            rect.set(stroke * 0.5f, stroke * 0.5f, w - stroke * 0.5f, h - stroke * 0.5f);

            paint.setStyle(Paint.Style.FILL);
            if (bgGradient != null) {
                paint.setShader(bgGradient);
            } else {
                paint.setShader(null);
                paint.setColor(sample.swatchBgTop);
            }
            canvas.drawRoundRect(rect, radius, radius, paint);
            paint.setShader(null);

            strokePaint.setStrokeWidth(stroke);
            strokePaint.setColor(sample.swatchBorder);
            canvas.drawRoundRect(rect, radius, radius, strokePaint);

            // Miniature Qoder sidebar rail
            float pad = 7f * density;
            float sideW = w * 0.24f;
            rect.set(pad, pad, pad + sideW, h - pad);
            paint.setColor(sample.swatchCard);
            canvas.drawRoundRect(rect, 4f * density, 4f * density, paint);
            canvas.drawRoundRect(rect, 4f * density, 4f * density, strokePaint);

            // Accent pill inside sidebar
            paint.setColor(sample.swatchAccent);
            rect.set(pad + 4f * density, pad + 6f * density, pad + sideW - 4f * density, pad + 11f * density);
            canvas.drawRoundRect(rect, 2.5f * density, 2.5f * density, paint);

            paint.setColor(sample.swatchLines);
            rect.set(pad + 4f * density, pad + 16f * density, pad + sideW - 7f * density, pad + 19.5f * density);
            canvas.drawRoundRect(rect, 1.75f * density, 1.75f * density, paint);
            rect.set(pad + 4f * density, pad + 23f * density, pad + sideW - 5f * density, pad + 26.5f * density);
            canvas.drawRoundRect(rect, 1.75f * density, 1.75f * density, paint);

            // Miniature main card
            float mainLeft = pad + sideW + 6f * density;
            float mainRight = w - pad;
            rect.set(mainLeft, pad, mainRight, h - pad);
            paint.setColor(sample.swatchCard);
            canvas.drawRoundRect(rect, 5f * density, 5f * density, paint);
            canvas.drawRoundRect(rect, 5f * density, 5f * density, strokePaint);

            // Accent header dot + lines inside main card
            float innerL = mainLeft + 7f * density;
            float innerR = mainRight - 7f * density;
            paint.setColor(sample.swatchAccent);
            canvas.drawCircle(innerL + 3.5f * density, pad + 11f * density, 3.5f * density, paint);

            paint.setColor(sample.swatchLines);
            rect.set(innerL + 11f * density, pad + 9f * density, innerL + (innerR - innerL) * 0.62f, pad + 13f * density);
            canvas.drawRoundRect(rect, 2f * density, 2f * density, paint);

            rect.set(innerL, pad + 20f * density, innerR, pad + 23.5f * density);
            canvas.drawRoundRect(rect, 1.75f * density, 1.75f * density, paint);

            rect.set(innerL, pad + 27.5f * density, innerL + (innerR - innerL) * 0.72f, pad + 31f * density);
            canvas.drawRoundRect(rect, 1.75f * density, 1.75f * density, paint);

            // Miniature CTA bar & floating dock cue
            paint.setColor(sample.swatchAccent);
            float barTop = h - pad - 14f * density;
            rect.set(innerL, barTop, innerL + (innerR - innerL) * 0.48f, barTop + 8f * density);
            canvas.drawRoundRect(rect, 4f * density, 4f * density, paint);

            // Tiny floating dock capsule cue at bottom center of swatch
            float dockW = w * 0.34f;
            float dockH = 6.5f * density;
            float dockL = (w - dockW) * 0.5f;
            float dockB = h - 3.5f * density;
            rect.set(dockL, dockB - dockH, dockL + dockW, dockB);
            paint.setColor(sample.dark ? 0xCC262926 : 0xEBFFFFFF);
            canvas.drawRoundRect(rect, dockH * 0.5f, dockH * 0.5f, paint);
            canvas.drawRoundRect(rect, dockH * 0.5f, dockH * 0.5f, strokePaint);
        }
    }
}
