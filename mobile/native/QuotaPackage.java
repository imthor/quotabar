package app.privatequota;

import com.facebook.react.ReactPackage;
import com.facebook.react.bridge.*;
import com.facebook.react.uimanager.ViewManager;
import java.util.*;

public class QuotaPackage implements ReactPackage {
  public List<NativeModule> createNativeModules(ReactApplicationContext c) {
    return Collections.singletonList(new QuotaModule(c));
  }

  public List<ViewManager> createViewManagers(ReactApplicationContext c) {
    return Collections.singletonList(new Scanner.Manager());
  }
}
