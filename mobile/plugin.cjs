const {
  withAppBuildGradle,
  withAndroidManifest,
  withGradleProperties,
  withMainApplication,
  withDangerousMod,
} = require("expo/config-plugins");
const fs = require("node:fs"),
  path = require("node:path");
module.exports = (config) => {
  withAppBuildGradle(config, (c) => {
    c.modResults.contents = c.modResults.contents.replace(
      "minSdkVersion rootProject.ext.minSdkVersion",
      "minSdkVersion 31",
    );
    if (!c.modResults.contents.includes("abiFilters 'arm64-v8a'")) {
      c.modResults.contents = c.modResults.contents.replace(
        "minSdkVersion 31",
        `minSdkVersion 31
        if (project.findProperty('reactNativeArchitectures') == 'arm64-v8a') {
            ndk { abiFilters 'arm64-v8a' }
        }`,
      );
    }
    if (!c.modResults.contents.includes('resourceConfigurations += ["en"]')) {
      c.modResults.contents = c.modResults.contents.replace(
        /versionName\s+"[^"]+"/,
        (match) => `${match}\n        resourceConfigurations += ["en"]`,
      );
    }
    if (!c.modResults.contents.includes("QUOTA_KEYSTORE"))
      c.modResults.contents += `
// Optional private signing config for reviewed APKs (env vars or ~/.android/quotabar-release.properties).
def quotaPropsFile = file("\${System.getProperty('user.home')}/.android/quotabar-release.properties")
if (System.getenv("QUOTA_KEYSTORE")) {
 android.signingConfigs.create("quotaRelease") {
   storeFile file(System.getenv("QUOTA_KEYSTORE"))
   storePassword System.getenv("QUOTA_STORE_PASSWORD")
   keyAlias System.getenv("QUOTA_ALIAS")
   keyPassword System.getenv("QUOTA_KEY_PASSWORD")
 }
 android.buildTypes.release.signingConfig = android.signingConfigs.quotaRelease
} else if (quotaPropsFile.exists()) {
 def quotaProps = new Properties()
 quotaPropsFile.withInputStream { quotaProps.load(it) }
 android.signingConfigs.create("quotaRelease") {
   storeFile file(quotaProps['storeFile'])
   storePassword quotaProps['storePassword']
   keyAlias quotaProps['keyAlias']
   keyPassword quotaProps['keyPassword']
 }
 android.buildTypes.release.signingConfig = android.signingConfigs.quotaRelease
}
`;
    if (!c.modResults.contents.includes("com.google.zxing"))
      c.modResults.contents = c.modResults.contents.replace(
        /^dependencies \{/m,
        `dependencies {
    implementation("com.google.zxing:core:3.5.3")`,
      );
    if (!c.modResults.contents.includes("DebugProbesKt.bin")) {
      c.modResults.contents += `
// Compress code too. It takes a little more space once installed.
android.packagingOptions.dex.useLegacyPackaging = true
// Only resizes JPEGs, and the app has none.
android.packagingOptions.jniLibs.excludes += ['**/libnative-imagetranscoder.so']
android.packagingOptions.resources.excludes += [
    'org/apache/commons/codec/**',
    'META-INF/LICENSE*',
    'META-INF/NOTICE*',
    'META-INF/AL2.0',
    'META-INF/LGPL2.1',
    'DebugProbesKt.bin',
    'kotlin-tooling-metadata.json'
]
`;
    }
    return c;
  });
  withGradleProperties(config, (c) => {
    const setProp = (key, value) => {
      const existing = c.modResults.find(
        (p) => p.type === "property" && p.key === key,
      );
      if (existing) existing.value = value;
      else c.modResults.push({ type: "property", key, value });
    };
    setProp("android.enableMinifyInReleaseBuilds", "true");
    setProp("android.enableShrinkResourcesInReleaseBuilds", "true");
    setProp("android.enableBundleCompression", "true");
    setProp("expo.useLegacyPackaging", "true");
    setProp("expo.webp.enabled", "false");
    setProp("expo.webp.animated", "false");
    setProp("expo.gif.enabled", "false");
    setProp("reactNativeArchitectures", "arm64-v8a");
    return c;
  });
  withAndroidManifest(config, (c) => {
    const app = c.modResults.manifest.application[0];
    const receiver = (name, actions) => ({
      $: { "android:name": "." + name, "android:exported": "false" },
      "intent-filter": [
        {
          action: actions.map((x) => ({
            $: { "android:name": "android." + x },
          })),
        },
      ],
    });
    const widget = receiver("Widget", ["appwidget.action.APPWIDGET_UPDATE"]);
    widget["meta-data"] = [
      {
        $: {
          "android:name": "android.appwidget.provider",
          "android:resource": "@xml/widget",
        },
      },
    ];
    app.receiver = [
      ...(app.receiver || []).filter(
        (r) => ![".Alerts", ".Widget"].includes(r.$["android:name"]),
      ),
      widget,
      receiver("Alerts", [
        "intent.action.BOOT_COMPLETED",
        "intent.action.TIME_SET",
        "intent.action.TIMEZONE_CHANGED",
        "intent.action.MY_PACKAGE_REPLACED",
        "app.action.SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED",
      ]),
    ];
    app.service = [
      ...(app.service || []).filter((s) => s.$["android:name"] !== ".Refresh"),
      {
        $: {
          "android:name": ".Refresh",
          "android:exported": "false",
          "android:permission": "android.permission.BIND_JOB_SERVICE",
        },
      },
    ];
    app.provider = [
      ...(app.provider || []).filter(
        (r) => r.$["android:authorities"] !== "app.privatequota.updates",
      ),
      {
        $: {
          "android:name": "androidx.core.content.FileProvider",
          "android:authorities": "app.privatequota.updates",
          "android:exported": "false",
          "android:grantUriPermissions": "true",
        },
        "meta-data": [
          {
            $: {
              "android:name": "android.support.FILE_PROVIDER_PATHS",
              "android:resource": "@xml/update_paths",
            },
          },
        ],
      },
    ];
    return c;
  });
  withMainApplication(config, (c) => {
    const anchor = "PackageList(this).packages.apply {";
    if (!c.modResults.contents.includes(anchor))
      throw Error("Expo native package registration changed");
    if (!c.modResults.contents.includes("add(QuotaPackage())"))
      c.modResults.contents = c.modResults.contents.replace(
        anchor,
        anchor + "\n              add(QuotaPackage())",
      );
    return c;
  });
  return withDangerousMod(config, [
    "android",
    async (c) => {
      const dest = path.join(c.modRequest.platformProjectRoot, "app/src/main");
      const src = path.join(__dirname, "native");
      fs.cpSync(path.join(src, "res"), path.join(dest, "res"), {
        recursive: true,
      });
      const logos = path.join(dest, "res/drawable-nodpi");
      fs.mkdirSync(logos, { recursive: true });
      for (const tool of ["claude", "codex", "grok", "antigravity"])
        fs.copyFileSync(
          path.join(__dirname, "images", tool + ".png"),
          path.join(logos, `tool_${tool}.png`),
        );
      for (const file of fs.readdirSync(src).filter((f) => f.endsWith(".java")))
        fs.copyFileSync(
          path.join(src, file),
          path.join(dest, "java/app/privatequota", file),
        );
      return c;
    },
  ]);
};
