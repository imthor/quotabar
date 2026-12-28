import React, { useRef, useState } from "react";
import {
  PermissionsAndroid,
  TextInput,
  View,
  requireNativeComponent,
} from "react-native";
import { parsePairingCode } from "./data";
import {
  Button,
  Code,
  Heading,
  Link,
  Small,
  Subheading,
  Txt,
  row,
  useTheme,
} from "./ui";

const Scanner = requireNativeComponent("QuotaScanner");

function Field({ label, name, ...props }) {
  const c = useTheme();
  return (
    <View style={{ gap: 6 }}>
      <Txt>{label}</Txt>
      <TextInput
        accessibilityLabel={name}
        autoCapitalize="none"
        autoCorrect={false}
        placeholderTextColor={c.sub}
        style={{
          minHeight: 48,
          paddingHorizontal: 12,
          borderRadius: 10,
          borderWidth: 1,
          borderColor: c.line,
          color: c.ink,
          fontSize: 15,
        }}
        {...props}
      />
    </View>
  );
}

// `onAdd` resolves to an error message, or nothing once the device is added.
function AddDevice({ onAdd }) {
  const c = useTheme(),
    [mode, setMode] = useState(""),
    [url, setUrl] = useState(""),
    [token, setToken] = useState(""),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false),
    scanned = useRef(false);
  const open = (next) => {
    setError("");
    setMode(next);
  };
  async function add(device) {
    setError("");
    setBusy(true);
    const problem = await onAdd(device);
    // Success leaves this page.
    if (problem) {
      setBusy(false);
      setError(problem);
    }
  }
  async function scan() {
    const answer = await PermissionsAndroid.request(
      PermissionsAndroid.PERMISSIONS.CAMERA,
    );
    if (answer !== "granted")
      return setError("Allow camera access in Android settings to scan a code");
    scanned.current = false;
    open("scan");
  }
  function onScan({ nativeEvent: { data, error } }) {
    if (scanned.current) return;
    scanned.current = true;
    open("");
    if (error) return setError("Can't open the camera");
    const device = parsePairingCode(data);
    if (device) add(device);
    else setError("That isn't a QuotaBar code. Run quotabar pair to get one.");
  }
  const problem = !!error && (
    <Txt color={c.red} accessibilityLiveRegion="polite">
      {error}
    </Txt>
  );
  if (mode === "scan")
    return (
      <View style={{ gap: 12 }}>
        <View style={{ height: 300, overflow: "hidden" }}>
          <Scanner style={{ flex: 1 }} onScan={onScan} />
        </View>
        <Button label="Cancel" onPress={() => open("")} />
      </View>
    );
  if (mode === "type")
    return (
      <View style={{ gap: 16 }}>
        <Field
          label="Address"
          name="Address"
          keyboardType="url"
          placeholder="https://device.tailnet.ts.net"
          value={url}
          onChangeText={setUrl}
        />
        <Field
          label={
            <>
              Token from <Code>quotabar token</Code>
            </>
          }
          name="Token from quotabar token"
          secureTextEntry
          value={token}
          onChangeText={setToken}
        />
        {problem}
        <Button
          primary
          label="Add device"
          disabled={busy}
          onPress={() => add({ url, token })}
        />
        <Link label="Scan a code instead" onPress={() => open("")} />
      </View>
    );
  return (
    <View style={{ gap: 16 }}>
      <Txt color={c.sub}>
        Run <Code>quotabar pair</Code> on your computer, then scan the code it
        shows.
      </Txt>
      {problem}
      <Button primary label="Scan code" disabled={busy} onPress={scan} />
      <Link label="Enter an address instead" onPress={() => open("type")} />
    </View>
  );
}

export function Devices({ hosts, name, problems, onAdd, onRemove, onSample }) {
  const c = useTheme();
  return (
    <View style={{ gap: 32 }}>
      {hosts.length > 0 && (
        <View style={{ gap: 8 }}>
          <Heading>Devices</Heading>
          {hosts.map((h) => (
            <View key={h.url} style={{ ...row, gap: 12, minHeight: 56 }}>
              <View style={{ flex: 1 }}>
                <Txt bold>{name(h)}</Txt>
                {name(h) !== h.url && h.url !== "sample" && (
                  <Small>{h.url}</Small>
                )}
                {!!problems[h.url] && (
                  <Small color={c.red}>
                    {problems[h.url] === "denied"
                      ? "Token rejected. Remove this device and add it again."
                      : "Offline"}
                  </Small>
                )}
              </View>
              <Link
                label="Remove"
                hint={"Remove " + name(h)}
                onPress={() => onRemove(h)}
              />
            </View>
          ))}
        </View>
      )}
      <View style={{ gap: 12 }}>
        {hosts.length ? (
          <Subheading>Add a device</Subheading>
        ) : (
          <Heading>Connect to QuotaBar</Heading>
        )}
        <AddDevice onAdd={onAdd} />
        {!hosts.length && (
          <Link label="Explore sample data" onPress={onSample} />
        )}
      </View>
    </View>
  );
}
