import React, { useCallback, useMemo, useRef, useState } from "react";
import { Pressable, ScrollView, View, useWindowDimensions } from "react-native";
import {
  account,
  hourName,
  monthNames,
  plural,
  usage,
} from "./model";
import {
  Heading,
  Icon,
  Link,
  Menu,
  PADDING,
  Small,
  Subheading,
  Code,
  Txt,
  row,
  useTheme,
} from "./ui";

const GAP = 3;
// Memoised: a year has 371 of these, and a tap changes at most two.
const Day = React.memo(function Day({ id, text, color, ring, size, onPress }) {
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={text}
      accessibilityState={{ selected: !!ring }}
      onPress={() => onPress(id)}
      style={{
        width: size,
        height: size,
        backgroundColor: color,
        borderWidth: ring ? 2 : 0,
        borderColor: ring,
      }}
    />
  );
});
function Calendar({ days, weeks, day, onDay }) {
  const c = useTheme(),
    { width } = useWindowDimensions(),
    size =
      weeks === 12
        ? (Math.min(width, 480) - 2 * PADDING - 18 + GAP) / 12 - GAP
        : 18,
    step = size + GAP,
    shades = [
      c.line,
      c.accent + "40",
      c.accent + "80",
      c.accent + "bf",
      c.accent,
    ],
    scroll = useRef(null);
  return (
    <View style={{ ...row, alignItems: "flex-start" }}>
      <View
        accessible={false}
        importantForAccessibility="no-hide-descendants"
        accessibilityElementsHidden
        style={{ width: 14, marginRight: 4 }}
      >
        <View style={{ height: 20 }} />
        {["S", "M", "T", "W", "T", "F", "S"].map((letter, i) => (
          <Small
            key={letter + i}
            size={11}
            style={{ height: step, lineHeight: size, textAlign: "center" }}
          >
            {letter}
          </Small>
        ))}
      </View>
      <ScrollView
        horizontal
        ref={scroll}
        showsHorizontalScrollIndicator={false}
        onContentSizeChange={() =>
          scroll.current?.scrollToEnd({ animated: false })
        }
        style={{ flexGrow: 0 }}
      >
      <View style={{ width: weeks * step - GAP }}>
        <View style={{ height: 20 }}>
          {monthNames(days).map(([column, text]) => (
            <Small
              key={column}
              size={12}
              style={{ position: "absolute", left: column * step }}
            >
              {text}
            </Small>
          ))}
        </View>
        <View
          style={{
            height: 7 * step,
            flexDirection: "column",
            flexWrap: "wrap",
            gap: GAP,
          }}
        >
          {days.map((d) => (
            <Day
              key={d.key}
              id={d.key}
              text={d.text}
              color={shades[d.shade]}
              ring={d.key === day ? c.ink : undefined}
              size={size}
              onPress={onDay}
            />
          ))}
        </View>
      </View>
      </ScrollView>
    </View>
  );
}

export function Activity({ runs, failed }) {
  const c = useTheme(),
    [weeks, setWeeks] = useState(12),
    [tool, setTool] = useState(""),
    [day, setDay] = useState(""),
    [more, setMore] = useState(false);
  const pick = useCallback((id) => setDay((old) => (old === id ? "" : id)), []);
  const { total, dayCount, days, hours, models } = useMemo(
    () => usage(runs, { weeks, tool, day }),
    [runs, weeks, tool, day],
  );
  if (!runs && failed) return <Heading>Can't load runs</Heading>;
  if (runs && !total && !tool && weeks === 12)
    return (
      <View style={{ gap: 12 }}>
        <Heading>No runs yet</Heading>
        <Txt color={c.sub}>
          See when you use each tool and which models you use most. Run{" "}
          <Code>quotabar setup</Code> on your computer to start recording.
        </Txt>
      </View>
    );
  const tools = [...new Map((runs || []).map((r) => [account(r), r]))],
    several = (r) =>
      tools.filter(([, x]) => x.provider === r.provider).length > 1,
    most = Math.max(1, ...hours),
    picked = days.find((d) => d.key === day),
    shown = day ? dayCount || 0 : total,
    peak = hours.reduce((best, n, i) => (n > hours[best] ? i : best), 0),
    visible = more ? models : models.slice(0, 6);
  return (
    <View style={{ gap: 16 }}>
      <Heading>
        {runs
          ? `${plural(total, "run")} in the last ${weeks === 12 ? "12 weeks" : "year"}`
          : "Loading runs"}
      </Heading>
      <View style={{ ...row, gap: 12, alignItems: "flex-start" }}>
        <Menu
          label="Range"
          items={[
            [12, "12 weeks"],
            [53, "1 year"],
          ]}
          value={weeks}
          onChange={(n) => {
            setWeeks(n);
            setDay("");
          }}
        />
        {tools.length > 1 && (
          <Menu
            label="Tool"
            items={[
              ["", "All tools"],
              ...tools.map(([id, r]) => [
                id,
                r.provider + (several(r) ? ` (${r.account})` : ""),
              ]),
            ]}
            value={tool}
            onChange={setTool}
          />
        )}
      </View>
      <Calendar key={weeks} days={days} weeks={weeks} day={day} onDay={pick} />
      <View style={{ ...row, justifyContent: "space-between" }}>
        <Small>Less</Small>
        {[0, 1, 2, 3, 4].map((n) => (
          <View
            key={n}
            style={{
              width: 12,
              height: 12,
              backgroundColor:
                n === 0
                  ? c.line
                  : n === 4
                    ? c.accent
                    : c.accent + ["40", "80", "bf"][n - 1],
            }}
          />
        ))}
        <Small>More</Small>
        <View style={{ flex: 1 }} />
        <Small>Tap a day</Small>
      </View>
      {!!picked && (
        <View
          style={{
            ...row,
            justifyContent: "space-between",
            gap: 12,
            minHeight: 64,
            padding: 12,
            borderWidth: 1,
            borderColor: c.line,
            borderRadius: 12,
          }}
        >
          <View style={{ flex: 1 }}>
            <Small>
              Selected day ·{" "}
              {picked.date.toLocaleDateString([], {
                weekday: "short",
                month: "short",
                day: "numeric",
              })}
            </Small>
            <Txt size={22} bold>
              {plural(dayCount || 0, "run")}
            </Txt>
          </View>
          <Link label="Show all days" onPress={() => setDay("")} />
        </View>
      )}
      <Subheading>By hour</Subheading>
      <View>
        <View
          accessible
          accessibilityRole="image"
          accessibilityLabel={
            shown ? `Busiest around ${hourName(peak)}` : "No runs"
          }
          style={{ ...row, height: 90, alignItems: "flex-end", gap: 2 }}
        >
          {hours.map((n, h) => (
            <View
              key={h}
              style={{
                flex: 1,
                height: n ? (90 * n) / most : 0,
                backgroundColor: n ? c.accent : "transparent",
              }}
            />
          ))}
        </View>
        <View style={{ ...row, marginTop: 4 }}>
          {[0, 6, 12, 18].map((h) => (
            <Small key={h} size={12} style={{ flex: 1 }}>
              {hourName(h)}
            </Small>
          ))}
        </View>
      </View>
      {models.length > 0 && (
        <View style={{ gap: 12, marginTop: 8 }}>
          <Subheading>By model</Subheading>
          {visible.map((m) => (
            <View key={m.provider + "\0" + m.model} style={{ ...row, gap: 12 }}>
              <Icon name={m.provider} size={20} />
              <Txt style={{ flex: 1, flexShrink: 1 }}>
                {m.model || "Model not reported"}
              </Txt>
              <Txt color={c.sub}>{plural(m.count, "run")}</Txt>
            </View>
          ))}
          {models.length > visible.length && (
            <Link
              label={`Show ${models.length - visible.length} more`}
              onPress={() => setMore(true)}
            />
          )}
        </View>
      )}
    </View>
  );
}
