import React, { useCallback, useMemo, useRef, useState } from "react";
import { Pressable, ScrollView, View, useWindowDimensions } from "react-native";
import {
  account,
  hourName,
  monthDay,
  monthNames,
  plural,
  usage,
} from "./model";
import {
  Choices,
  Heading,
  Icon,
  Link,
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
      weeks === 12 ? (Math.min(width, 480) - 2 * PADDING + GAP) / 12 - GAP : 18,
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
    <ScrollView
      horizontal
      ref={scroll}
      showsHorizontalScrollIndicator={false}
      onContentSizeChange={() =>
        scroll.current?.scrollToEnd({ animated: false })
      }
      style={{ marginHorizontal: -PADDING }}
      contentContainerStyle={{ paddingHorizontal: PADDING }}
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
  );
}

export function Activity({ runs, failed }) {
  const c = useTheme(),
    [weeks, setWeeks] = useState(12),
    [tool, setTool] = useState(""),
    [day, setDay] = useState(""),
    [more, setMore] = useState(false);
  const pick = useCallback((id) => setDay((old) => (old === id ? "" : id)), []);
  const { total, days, hours, models } = useMemo(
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
    on = picked ? " on " + monthDay(picked.date) : "",
    visible = more ? models : models.slice(0, 6);
  return (
    <View style={{ gap: 16 }}>
      <Heading>
        {runs
          ? `${plural(total, "run")} in the last ${weeks === 12 ? "12 weeks" : "year"}`
          : "Loading runs"}
      </Heading>
      <Choices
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
        <Choices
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
      <Calendar key={weeks} days={days} weeks={weeks} day={day} onDay={pick} />
      <View style={{ ...row, minHeight: 44, justifyContent: "space-between" }}>
        <Subheading>By hour{on}</Subheading>
        {!!day && <Link label="Show all days" onPress={() => setDay("")} />}
      </View>
      <View>
        <View
          accessible
          accessibilityLabel={
            total
              ? `Busiest around ${hourName(hours.indexOf(most))}`
              : "No runs"
          }
          style={{ ...row, height: 90, alignItems: "flex-end", gap: 2 }}
        >
          {hours.map((n, h) => (
            <View
              key={h}
              style={{
                flex: 1,
                height: Math.max(1, (90 * n) / most),
                backgroundColor: n ? c.accent : c.line,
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
          <Subheading>By model{on}</Subheading>
          {visible.map((m) => (
            <View key={m.provider + m.model} style={{ ...row, gap: 12 }}>
              <Icon name={m.provider} size={20} />
              <Txt style={{ flex: 1 }}>{m.model}</Txt>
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
