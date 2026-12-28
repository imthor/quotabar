package app.privatequota;

import android.graphics.*;
import android.hardware.Camera;
import android.os.*;
import android.view.*;
import com.facebook.react.bridge.*;
import com.facebook.react.uimanager.*;
import com.facebook.react.uimanager.events.RCTEventEmitter;
import com.google.zxing.*;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.util.*;

/** A camera view that reads QR codes on the phone. Much smaller than CameraX with ML Kit. */
@SuppressWarnings("deprecation") // The old camera API needs far less code and still works.
class Scanner extends TextureView
    implements TextureView.SurfaceTextureListener, Camera.PreviewCallback, LifecycleEventListener {
  static class Manager extends SimpleViewManager<Scanner> {
    public String getName() {
      return "QuotaScanner";
    }

    protected Scanner createViewInstance(ThemedReactContext c) {
      return new Scanner(c);
    }

    public Map<String, Object> getExportedCustomDirectEventTypeConstants() {
      return Collections.singletonMap(
          "topScan", Collections.singletonMap("registrationName", "onScan"));
    }

    public void onDropViewInstance(Scanner v) {
      super.onDropViewInstance(v);
      v.context.removeLifecycleEventListener(v);
      v.stop();
      v.thread.quitSafely();
    }
  }

  private final ThemedReactContext context;
  private final HandlerThread thread = new HandlerThread("scanner");
  private final Handler worker;
  private final QRCodeReader reader = new QRCodeReader();
  private final Map<DecodeHintType, Object> hints =
      Collections.singletonMap(DecodeHintType.TRY_HARDER, true);
  // Used on the worker thread only.
  private Camera camera;
  private Camera.Size size;
  private boolean inverted;

  Scanner(ThemedReactContext c) {
    super(c);
    context = c;
    thread.start();
    worker = new Handler(thread.getLooper());
    setSurfaceTextureListener(this);
    c.addLifecycleEventListener(this);
  }

  private void start() {
    SurfaceTexture texture = getSurfaceTexture();
    if (texture == null) return;
    int turn = getDisplay() == null ? 0 : getDisplay().getRotation() * 90;
    worker.post(
        () -> {
          if (camera != null) return;
          try {
            open(texture, turn);
          } catch (Exception e) {
            close();
            send("error", "camera");
          }
        });
  }

  private void open(SurfaceTexture texture, int turn) throws Exception {
    int id = 0;
    Camera.CameraInfo info = new Camera.CameraInfo();
    for (int i = Camera.getNumberOfCameras() - 1; i >= 0; i--) {
      Camera.getCameraInfo(i, info);
      id = i;
      if (info.facing == Camera.CameraInfo.CAMERA_FACING_BACK) break;
    }
    camera = Camera.open(id);
    Camera.Parameters p = camera.getParameters();
    // Enough detail for a dense code without slowing each read.
    size =
        Collections.min(
            p.getSupportedPreviewSizes(),
            Comparator.comparingInt(s -> Math.abs(s.width * s.height - 1280 * 720)));
    p.setPreviewSize(size.width, size.height);
    String focus = Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE;
    if (p.getSupportedFocusModes().contains(focus)) p.setFocusMode(focus);
    camera.setParameters(p);
    int angle =
        info.facing == Camera.CameraInfo.CAMERA_FACING_BACK
            ? (info.orientation - turn + 360) % 360
            : (720 - info.orientation - turn) % 360;
    camera.setDisplayOrientation(angle);
    camera.setPreviewTexture(texture);
    camera.addCallbackBuffer(new byte[size.width * size.height * 3 / 2]);
    camera.setPreviewCallbackWithBuffer(this);
    camera.startPreview();
    int w = angle % 180 == 0 ? size.width : size.height, h = size.width + size.height - w;
    post(() -> fill(w, h));
  }

  // Crops the picture to the view instead of stretching it.
  private void fill(float w, float h) {
    float scale = Math.max(getWidth() / w, getHeight() / h);
    Matrix m = new Matrix();
    m.setScale(
        w * scale / getWidth(), h * scale / getHeight(), getWidth() / 2f, getHeight() / 2f);
    setTransform(m);
  }

  public void onPreviewFrame(byte[] data, Camera from) {
    if (camera == null) return;
    LuminanceSource picture =
        new PlanarYUVLuminanceSource(
            data, size.width, size.height, 0, 0, size.width, size.height, false);
    // Terminals with a dark background show the code inverted.
    inverted = !inverted;
    if (inverted) picture = picture.invert();
    try {
      send("data", reader.decode(new BinaryBitmap(new HybridBinarizer(picture)), hints).getText());
    } catch (ReaderException none) {
      // No code in this picture.
    }
    camera.addCallbackBuffer(data);
  }

  private void send(String key, String value) {
    post(
        () -> {
          WritableMap event = Arguments.createMap();
          event.putString(key, value);
          context.getJSModule(RCTEventEmitter.class).receiveEvent(getId(), "topScan", event);
        });
  }

  private void close() {
    if (camera == null) return;
    camera.setPreviewCallbackWithBuffer(null);
    camera.release();
    camera = null;
  }

  private void stop() {
    worker.post(this::close);
  }

  public void onSurfaceTextureAvailable(SurfaceTexture t, int w, int h) {
    start();
  }

  public void onSurfaceTextureSizeChanged(SurfaceTexture t, int w, int h) {}

  public void onSurfaceTextureUpdated(SurfaceTexture t) {}

  public boolean onSurfaceTextureDestroyed(SurfaceTexture t) {
    // The camera must let go of the surface first.
    boolean later =
        worker.post(
            () -> {
              close();
              t.release();
            });
    return !later;
  }

  public void onHostResume() {
    start();
  }

  public void onHostPause() {
    stop();
  }

  public void onHostDestroy() {
    stop();
  }
}
