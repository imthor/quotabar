import React from "react";
import { View } from "react-native";
import {
  Button,
  Choices,
  Heading,
  Late,
  Small,
  Subheading,
  SwitchRow,
  Txt,
  useTheme,
} from "./ui";

function Updates({ version, updates }) {
  const c = useTheme(),
    { update, info, busy, progress, ready, check, install, cancel } = updates;
  return (
    <View style={{ gap: 12 }}>
      <Subheading>App updates</Subheading>
      <Txt>
        {update
          ? `Version ${update.version} is available`
          : `Version ${version}`}
      </Txt>
      {update?.releaseNotes.map((text) => (
        <Txt key={text} color={c.sub}>
          {text}
        </Txt>
      ))}
      {!!info && <Small accessibilityLiveRegion="polite">{info}</Small>}
      {busy === "downloading" ? (
        <>
          <Txt>Downloading, {Math.round(progress * 100)}%</Txt>
          <View style={{ height: 4, backgroundColor: c.line }}>
            <View
              style={{
                height: 4,
                width: progress * 100 + "%",
                backgroundColor: c.accent,
              }}
            />
          </View>
          <Button label="Cancel download" onPress={cancel} />
        </>
      ) : update ? (
        <Button
          label={
            ready
              ? "Install update"
              : `Download update (${(update.sizeBytes / 1e6).toFixed(0)} MB)`
          }
          onPress={install}
        />
      ) : (
        <Button
          label="Check for updates"
          disabled={!!busy}
          onPress={() => check(true)}
        />
      )}
    </View>
  );
}

export function Settings({
  appearance,
  onAppearance,
  notifyAll,
  onNotifyAll,
  late,
  onAllowExact,
  version,
  updates,
}) {
  return (
    <View style={{ gap: 32 }}>
      <Heading>Settings</Heading>
      <View style={{ gap: 12 }}>
        <Subheading>Appearance</Subheading>
        <Choices
          items={[
            ["system", "System"],
            ["light", "Light"],
            ["dark", "Dark"],
          ]}
          value={appearance}
          onChange={onAppearance}
        />
      </View>
      <View style={{ gap: 4 }}>
        <Subheading>Notifications</Subheading>
        <SwitchRow
          label="Notify me when any quota resets"
          value={notifyAll}
          onChange={onNotifyAll}
        />
        {notifyAll && late && <Late onAllow={onAllowExact} />}
      </View>
      <Updates version={version} updates={updates} />
    </View>
  );
}
