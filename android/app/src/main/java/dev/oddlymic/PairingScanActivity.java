package dev.oddlymic;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Typeface;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.ViewOutlineProvider;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import com.google.zxing.BarcodeFormat;
import com.journeyapps.barcodescanner.BarcodeCallback;
import com.journeyapps.barcodescanner.BarcodeResult;
import com.journeyapps.barcodescanner.BarcodeView;
import com.journeyapps.barcodescanner.CameraPreview;
import com.journeyapps.barcodescanner.DefaultDecoderFactory;
import java.util.Collections;

/** Local camera preview only. No images, decoded secrets, or draft keys are saved. */
public final class PairingScanActivity extends Activity {
    static final String RESULT_PAIRING = "dev.oddlymic.pairing";
    private static final int CAMERA_REQUEST = 20;
    private BarcodeView scanner;
    private FrameLayout scannerCard;
    private TextView message;
    private Button retry, accept;
    private boolean resumed, askedCamera, cameraFailed, returning;
    private PairingInvitation pending;
    private AlertDialog permissionDialog;
    private QoderTheme theme;

    static DefaultDecoderFactory decoderFactory() {
        return new DefaultDecoderFactory(Collections.singletonList(BarcodeFormat.QR_CODE));
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        setResult(RESULT_CANCELED);
        askedCamera = state != null && state.getBoolean("camera_asked");
        Object retained = getLastNonConfigurationInstance();
        if (retained instanceof PairingInvitation) pending = (PairingInvitation) retained;

        theme = QoderTheme.resolve(this);
        theme.applySystemBars(this);
        float d = getResources().getDisplayMetrics().density;
        int stroke1 = Math.max(1, dp(1));

        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);

        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setBackground(theme.shellBackdrop());
        scroll.addView(page);

        int pad = dp(16);
        page.setPadding(pad, pad, pad, pad);
        page.setOnApplyWindowInsetsListener((view, insets) -> {
            view.setPadding(pad, pad + insets.getSystemWindowInsetTop(), pad, pad + insets.getSystemWindowInsetBottom());
            return insets;
        });

        // Header card
        LinearLayout headerCard = new LinearLayout(this);
        headerCard.setOrientation(LinearLayout.HORIZONTAL);
        headerCard.setGravity(Gravity.CENTER_VERTICAL);
        headerCard.setPadding(dp(14), dp(14), dp(14), dp(14));
        headerCard.setBackground(theme.rounded(theme.elevated, theme.border3, dp(16), stroke1));
        page.addView(headerCard, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        FrameLayout iconBadge = new FrameLayout(this);
        iconBadge.setBackground(theme.rounded(theme.primaryBg, theme.primaryBorder, dp(11), stroke1));
        ImageView qrIcon = new ImageView(this);
        qrIcon.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
        qrIcon.setImageDrawable(QoderIcons.icon(QoderIcons.Glyph.QR, theme.primaryText, dp(20)));
        iconBadge.addView(qrIcon, new FrameLayout.LayoutParams(dp(20), dp(20), Gravity.CENTER));
        headerCard.addView(iconBadge, new LinearLayout.LayoutParams(dp(38), dp(38)));

        LinearLayout headerTexts = new LinearLayout(this);
        headerTexts.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams htLp = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        htLp.leftMargin = dp(12);
        headerCard.addView(headerTexts, htLp);

        TextView title = new TextView(this);
        title.setText(R.string.scan_title);
        title.setTextSize(19);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextColor(theme.text);
        headerTexts.addView(title);

        TextView sub = new TextView(this);
        sub.setText("本机离线识别 · 不上传画面");
        sub.setTextSize(12);
        sub.setTextColor(theme.text2);
        headerTexts.addView(sub);

        // Message card
        message = new TextView(this);
        message.setId(R.id.scan_message);
        message.setText(R.string.scan_help);
        message.setTextSize(14);
        message.setLineSpacing(0, 1.3f);
        message.setTextColor(theme.text2);
        message.setPadding(dp(14), dp(12), dp(14), dp(12));
        message.setBackground(theme.rounded(theme.content, theme.border2, dp(14), stroke1));
        message.setSaveEnabled(false);
        LinearLayout.LayoutParams msgLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        msgLp.topMargin = dp(12);
        page.addView(message, msgLp);

        // Rounded viewfinder card wrapping BarcodeView
        scannerCard = new FrameLayout(this);
        scannerCard.setBackground(theme.rounded(theme.content, theme.border2, dp(18), stroke1));
        scannerCard.setOutlineProvider(ViewOutlineProvider.BACKGROUND);
        scannerCard.setClipToOutline(true);
        LinearLayout.LayoutParams previewCardLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f);
        previewCardLp.topMargin = dp(12);
        scannerCard.setMinimumHeight(dp(220));
        page.addView(scannerCard, previewCardLp);

        scanner = new BarcodeView(this);
        scanner.setId(R.id.scan_preview);
        scanner.setSaveEnabled(false);
        scanner.setDecoderFactory(decoderFactory());
        scannerCard.addView(scanner, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));

        scanner.addStateListener(new CameraPreview.StateListener() {
            @Override public void previewSized() { }
            @Override public void previewStarted() { }
            @Override public void previewStopped() { }
            @Override public void cameraClosed() { }
            @Override public void cameraError(Exception error) {
                if (!resumed || pending != null || returning) return;
                cameraFailed = true;
                scanner.pause();
                setPreviewVisible(false);
                message.setText(R.string.scan_camera_failed);
                styleMessage(false);
                retry.setText(R.string.scan_retry_camera);
                retry.setVisibility(View.VISIBLE);
            }
        });

        accept = styledButton(R.id.scan_accept, R.string.scan_accept, true, d);
        accept.setVisibility(View.GONE);
        accept.setOnClickListener(view -> {
            if (pending == null || returning || !resumed) return;
            returning = true;
            scanner.pause();
            setResult(RESULT_OK, new Intent().putExtra(RESULT_PAIRING, pending.canonical));
            pending = null;
            finish();
        });
        page.addView(accept, buttonParams(dp(12)));

        retry = styledButton(R.id.scan_retry, R.string.scan_retry, false, d);
        retry.setOnClickListener(view -> {
            if (!resumed || returning || isFinishing()) return;
            if (PermissionGuidance.needsExplanation(this, Manifest.permission.CAMERA)) {
                if (permissionDialog == null || !permissionDialog.isShowing()) {
                    permissionDialog = PermissionGuidance.explain(this, Manifest.permission.CAMERA,
                            R.string.scan_permission_title, R.string.scan_permission, R.string.scan_permission_unavailable,
                            this::retryScanner);
                }
            } else retryScanner();
        });
        page.addView(retry, buttonParams(dp(10)));

        Button cancel = styledButton(R.id.scan_cancel, R.string.scan_cancel, false, d);
        cancel.setOnClickListener(view -> finish());
        page.addView(cancel, buttonParams(dp(10)));

        setContentView(scroll);
        if (pending != null) showConfirmation();
    }

    private Button styledButton(int id, int textRes, boolean primary, float density) {
        Button button = new Button(this);
        button.setId(id);
        button.setText(textRes);
        button.setAllCaps(false);
        button.setTextSize(15);
        button.setStateListAnimator(null);
        button.setTypeface(primary ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        button.setTextColor(primary ? theme.textOnPrimary : theme.text);
        button.setBackground(primary ? theme.primaryButtonBg(density) : theme.secondaryButtonBg(density));
        return button;
    }

    private LinearLayout.LayoutParams buttonParams(int topMargin) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(48));
        lp.topMargin = topMargin;
        return lp;
    }

    private void setPreviewVisible(boolean visible) {
        scanner.setVisibility(visible ? View.VISIBLE : View.GONE);
        scannerCard.setVisibility(visible ? View.VISIBLE : View.GONE);
    }

    private void styleMessage(boolean confirmation) {
        int stroke1 = Math.max(1, dp(1));
        if (confirmation) {
            message.setTextColor(theme.text);
            message.setBackground(theme.rounded(theme.primaryBg, theme.primaryBorder, dp(14), stroke1));
        } else {
            message.setTextColor(theme.text2);
            message.setBackground(theme.rounded(theme.content, theme.border2, dp(14), stroke1));
        }
    }

    private void retryScanner() {
        if (!resumed || returning || isFinishing() || isDestroyed()) return;
        pending = null;
        cameraFailed = false;
        returning = false;
        accept.setVisibility(View.GONE);
        resumeScanner(true);
    }

    private void resumeScanner(boolean explicitRetry) {
        if (!resumed || returning || isFinishing() || pending != null || cameraFailed) return;
        if (!getPackageManager().hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
            setPreviewVisible(false);
            message.setText(R.string.scan_no_camera);
            styleMessage(false);
            retry.setVisibility(View.GONE);
            return;
        }
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            setPreviewVisible(false);
            boolean explain = PermissionGuidance.needsExplanation(this, Manifest.permission.CAMERA);
            message.setText(explain ? R.string.scan_permission_denied : R.string.scan_permission);
            styleMessage(false);
            retry.setText(explain ? R.string.permission_help : R.string.scan_grant);
            retry.setVisibility(View.VISIBLE);
            if (explicitRetry || (!askedCamera && !explain)) {
                askedCamera = true;
                try { requestPermissions(new String[]{Manifest.permission.CAMERA}, CAMERA_REQUEST); }
                catch (RuntimeException failure) {
                    message.setText(R.string.scan_permission_failed);
                    retry.setText(R.string.permission_retry);
                }
            }
            return;
        }
        setPreviewVisible(true);
        retry.setVisibility(View.GONE);
        message.setText(R.string.scan_help);
        styleMessage(false);
        scanner.decodeContinuous(new BarcodeCallback() {
            @Override public void barcodeResult(BarcodeResult result) { receiveDecoded(result.getText()); }
        });
        try { scanner.resume(); }
        catch (RuntimeException error) {
            cameraFailed = true;
            scanner.pause();
            setPreviewVisible(false);
            message.setText(R.string.scan_camera_failed);
            styleMessage(false);
            retry.setText(R.string.scan_retry_camera);
            retry.setVisibility(View.VISIBLE);
        }
    }

    // The same path is exercised with synthetic camera-frame decoding in instrumentation.
    void receiveDecoded(String text) {
        if (!resumed || returning || isFinishing() || pending != null) return;
        try { pending = PairingInvitation.parse(text); }
        catch (RuntimeException error) {
            message.setText(R.string.scan_invalid);
            styleMessage(false);
            return;
        }
        scanner.stopDecoding();
        scanner.pause();
        showConfirmation();
    }

    private void showConfirmation() {
        setPreviewVisible(false);
        message.setText(pending.summary(this));
        styleMessage(true);
        accept.setVisibility(View.VISIBLE);
        retry.setText(R.string.scan_retry);
        retry.setVisibility(View.VISIBLE);
    }

    private int dp(int value) {
        return Math.round(getResources().getDisplayMetrics().density * value);
    }

    @Override protected void onResume() { super.onResume(); resumed = true; resumeScanner(false); }
    @Override protected void onPause() { resumed = false; scanner.pause(); super.onPause(); }
    @Override protected void onDestroy() {
        if (permissionDialog != null) permissionDialog.dismiss();
        super.onDestroy();
    }
    @Override protected void onSaveInstanceState(Bundle state) {
        state.putBoolean("camera_asked", askedCamera);
        super.onSaveInstanceState(state);
    }
    @Override public Object onRetainNonConfigurationInstance() { return pending; }
    @Override public void onRequestPermissionsResult(int request, String[] names, int[] grants) {
        super.onRequestPermissionsResult(request, names, grants);
        if (request != CAMERA_REQUEST) return;
        PermissionGuidance.recordResult(this, Manifest.permission.CAMERA, names, grants);
        if (resumed && !returning && pending == null) resumeScanner(false);
    }
}
