import React, { createContext, useContext, useState } from "react";
import { Image, Pressable, Switch, Text, View } from "react-native";

// The same colours as web/style.css.
export const palettes = {
  light: {
    bg: "#ffffff",
    ink: "#1c282d",
    sub: "#59666e",
    line: "#e6eaec",
    hover: "#f4f6f7",
    accent: "#7250af",
    onAccent: "#ffffff",
    green: "#097746",
    amber: "#8a5a00",
    red: "#bc333d",
  },
  dark: {
    bg: "#111416",
    ink: "#f5f6f7",
    sub: "#abb4b9",
    line: "#2b3135",
    hover: "#1a1e21",
    accent: "#b79be9",
    onAccent: "#1b1230",
    green: "#7cdeb1",
    amber: "#f0c14a",
    red: "#ff8689",
  },
};
export const Theme = createContext(palettes.light);
export const useTheme = () => useContext(Theme);
export const PADDING = 20;
export const row = { flexDirection: "row", alignItems: "center" };

const images = {
  Claude: require("./images/claude.png"),
  Codex: require("./images/codex.png"),
  "Grok Build": require("./images/grok.png"),
  Antigravity: require("./images/antigravity.png"),
  quotas: require("./images/quotas.png"),
  activity: require("./images/activity.png"),
  devices: require("./images/devices.png"),
  settings: require("./images/settings.png"),
  open: require("./images/open.png"),
  back: require("./images/back.png"),
};
export function Icon({ name, size = 24, color }) {
  const c = useTheme(),
    box = { width: size, height: size };
  return images[name] ? (
    <Image
      source={images[name]}
      style={box}
      tintColor={color || c.ink}
      fadeDuration={0}
    />
  ) : (
    <View style={box} />
  );
}

export function Txt({ size = 15, color, bold, style, ...props }) {
  const c = useTheme();
  return (
    <Text
      {...props}
      style={[
        {
          fontSize: size,
          color: color || c.ink,
          fontWeight: bold ? "700" : "400",
          fontVariant: ["tabular-nums"],
        },
        style,
      ]}
    />
  );
}
export const Small = (props) => {
  const c = useTheme();
  return <Txt size={13} color={c.sub} {...props} />;
};
export const Heading = (props) => (
  <Txt size={26} bold accessibilityRole="header" {...props} />
);
export const Subheading = (props) => (
  <Txt size={18} bold accessibilityRole="header" {...props} />
);
export const Code = (props) => (
  <Text {...props} style={{ fontFamily: "monospace" }} />
);

export function Button({ label, onPress, primary, disabled, hint }) {
  const c = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={hint}
      accessibilityState={{ disabled: !!disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => ({
        minHeight: 48,
        paddingHorizontal: 16,
        borderRadius: 10,
        alignItems: "center",
        justifyContent: "center",
        opacity: disabled ? 0.5 : pressed ? 0.8 : 1,
        backgroundColor: primary ? c.accent : c.hover,
      })}
    >
      <Txt bold color={primary ? c.onAccent : c.ink}>
        {label}
      </Txt>
    </Pressable>
  );
}
export function Link({ label, onPress, hint }) {
  const c = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={hint}
      onPress={onPress}
      hitSlop={{ left: 12, right: 12 }}
      style={{ minHeight: 44, justifyContent: "center" }}
    >
      <Txt color={c.accent} bold>
        {label}
      </Txt>
    </Pressable>
  );
}
export function SwitchRow({ label, value, onChange }) {
  const c = useTheme();
  // The whole row is the control, so touches pass through the switch.
  return (
    <Pressable
      accessibilityRole="switch"
      accessibilityState={{ checked: value }}
      onPress={() => onChange(!value)}
      style={{ ...row, minHeight: 48, justifyContent: "space-between" }}
    >
      <Txt>{label}</Txt>
      <View
        pointerEvents="none"
        importantForAccessibility="no-hide-descendants"
      >
        <Switch
          value={value}
          trackColor={{ true: c.accent, false: c.line }}
          thumbColor={value ? c.onAccent : c.sub}
        />
      </View>
    </Pressable>
  );
}
export const Late = ({ onAllow }) => (
  <View>
    <Small>Android may deliver these notifications late.</Small>
    <Link label="Allow exact alarms" onPress={onAllow} />
  </View>
);
// A compact labelled menu. The closed control shows the current choice.
export function Menu({ label, items, value, onChange }) {
  const c = useTheme(),
    [open, setOpen] = useState(false),
    current = items.find(([id]) => id === value)?.[1] || "";
  return (
    <View style={{ flex: 1, minWidth: 0, gap: 4 }}>
      <Small>{label}</Small>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={`${label}, ${current}`}
        accessibilityState={{ expanded: open }}
        onPress={() => setOpen((v) => !v)}
        style={{
          minHeight: 44,
          paddingHorizontal: 12,
          borderRadius: 8,
          backgroundColor: c.line,
          ...row,
          justifyContent: "space-between",
        }}
      >
        <Txt>{current}</Txt>
        <Txt accessibilityElementsHidden importantForAccessibility="no">
          {open ? "▴" : "▾"}
        </Txt>
      </Pressable>
      {open &&
        items.map(([id, text]) => {
          const on = id === value;
          return (
            <Pressable
              key={String(id)}
              accessibilityRole="menuitem"
              accessibilityState={{ selected: on }}
              onPress={() => {
                setOpen(false);
                onChange(id);
              }}
              style={{
                minHeight: 44,
                paddingHorizontal: 12,
                borderRadius: 8,
                justifyContent: "center",
                backgroundColor: on ? c.hover : "transparent",
              }}
            >
              <Txt bold={on}>{text}</Txt>
            </Pressable>
          );
        })}
    </View>
  );
}
// One choice from a few, such as a range or a tool.
export function Choices({ items, value, onChange }) {
  const c = useTheme();
  return (
    <View style={{ ...row, flexWrap: "wrap", gap: 8 }}>
      {items.map(([id, label]) => {
        const on = id === value;
        return (
          <Pressable
            key={id}
            accessibilityRole="button"
            accessibilityState={{ selected: on }}
            onPress={() => onChange(id)}
            hitSlop={{ top: 6, bottom: 6 }}
            style={{
              height: 36,
              paddingHorizontal: 12,
              borderRadius: 8,
              justifyContent: "center",
              backgroundColor: on ? c.line : "transparent",
            }}
          >
            <Txt color={on ? c.ink : c.sub}>{label}</Txt>
          </Pressable>
        );
      })}
    </View>
  );
}
