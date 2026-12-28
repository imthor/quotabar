import React, { useEffect, useMemo, useState } from "react";
import { Pressable, Switch, View, useWindowDimensions } from "react-native";
import {
  DAY,
  clock,
  headline,
  label,
  level,
  lines,
  note,
  now,
  passed,
  percent,
  readout,
  resets,
  split,
  ticks,
} from "./model";
import {
  Choices,
  Heading,
  Icon,
  Link,
  PADDING,
  Small,
  Subheading,
  Txt,
  row,
  useTheme,
} from "./ui";

function Cell({ w, width }) {
  const c = useTheme(),
    state = level(w),
    color = state === "old" ? c.sub : state ? c.red : c.green;
  return (
    <View style={{ width, gap: 4 }}>
      <Small>{label(w)} left</Small>
      <Txt size={22} bold color={color}>
        {passed(w) ? "–" : percent(w.left)}
      </Txt>
      <View style={{ height: 4, backgroundColor: c.line }}>
        <View
          style={{
            height: 4,
            width: (passed(w) ? 0 : w.left) + "%",
            backgroundColor: color,
          }}
        />
      </View>
      <Small>{resets(w)}</Small>
    </View>
  );
}

export function Quotas({ rows, loading, troubles, onOpen }) {
  const c = useTheme(),
    { width } = useWindowDimensions(),
    half = (width - 2 * PADDING - 24) / 2;
  if (!rows.length && loading)
    return (
      <View accessibilityLabel="Loading quotas" style={{ gap: 24 }}>
        {[32, 120, 120, 120].map((height, i) => (
          <View
            key={i}
            style={{ height, borderRadius: 8, backgroundColor: c.hover }}
          />
        ))}
      </View>
    );
  const several = (r) =>
    rows.filter((x) => x.provider === r.provider).length > 1;
  return (
    <View style={{ gap: 16 }}>
      <Heading>{rows.length ? headline(rows) : "No quotas yet"}</Heading>
      {troubles}
      <View>
        {lines(rows).map((l, i) => {
          const details = l.repeat
            ? [l.name]
            : [several(l.r) && l.r.account, l.name, note(l.r)];
          return (
            <Pressable
              key={l.key || l.r.provider + l.r.account}
              accessibilityRole={l.key ? "button" : undefined}
              disabled={!l.key}
              onPress={() => onOpen(l.key)}
              style={({ pressed }) => ({
                marginHorizontal: -PADDING,
                paddingHorizontal: PADDING,
                paddingVertical: 18,
                gap: 12,
                borderTopWidth: i ? 1 : 0,
                borderColor: c.line,
                backgroundColor: pressed ? c.hover : c.bg,
              })}
            >
              <View style={{ ...row, gap: 12 }}>
                <Icon name={l.repeat ? "" : l.r.provider} />
                <View style={{ flex: 1 }}>
                  {!l.repeat && (
                    <Txt size={16} bold>
                      {l.r.provider}
                    </Txt>
                  )}
                  {details.filter(Boolean).map((text) => (
                    <Small key={text}>{text}</Small>
                  ))}
                </View>
                {!!l.key && <Icon name="open" size={20} color={c.sub} />}
              </View>
              {l.windows.length > 0 && (
                <View style={{ ...row, flexWrap: "wrap", gap: 24, rowGap: 16 }}>
                  {l.windows.map((w) => (
                    <Cell key={w.key} w={w} width={half} />
                  ))}
                </View>
              )}
            </Pressable>
          );
        })}
      </View>
    </View>
  );
}

const HEIGHT = 170,
  LEFT = 44,
  TOP = 8,
  BOTTOM = 26;
const Chart = React.memo(function Chart({ points, days, end, name, onPick }) {
  const c = useTheme(),
    { width: screen } = useWindowDimensions(),
    width = screen - 2 * PADDING,
    start = end - days * DAY;
  const x = (t) => LEFT + ((t - start) / (end - start)) * (width - LEFT - 4),
    y = (n) => TOP + (1 - n / 100) * (HEIGHT - TOP - BOTTOM);
  const [picked, setPicked] = useState(null);
  useEffect(() => setPicked(null), [points]);
  const pick = (p) => {
    setPicked(p);
    onPick(p);
  };
  const touch = (e) => {
    if (!points.length) return;
    const at = e.nativeEvent.locationX;
    pick(
      points.reduce((a, b) =>
        Math.abs(x(b[0]) - at) < Math.abs(x(a[0]) - at) ? b : a,
      ),
    );
  };
  const drawing = useMemo(() => {
    const line = (key, x1, y1, x2, y2) => {
      const length = Math.hypot(x2 - x1, y2 - y1) + 1;
      return (
        <View
          key={key}
          style={{
            position: "absolute",
            left: (x1 + x2 - length) / 2,
            top: (y1 + y2) / 2 - 1,
            width: length,
            height: 2,
            backgroundColor: c.accent,
            transform: [{ rotate: Math.atan2(y2 - y1, x2 - x1) + "rad" }],
          }}
        />
      );
    };
    return split(points, days).map((part) => {
      // A flat stretch needs only its two ends.
      const bends = part.filter(
        (p, i) => part[i - 1]?.[1] !== p[1] || part[i + 1]?.[1] !== p[1],
      );
      if (bends.length === 1) {
        const [t, left] = bends[0];
        return (
          <View
            key={t}
            style={{
              position: "absolute",
              left: x(t) - 3,
              top: y(left) - 3,
              width: 6,
              height: 6,
              backgroundColor: c.accent,
            }}
          />
        );
      }
      return bends
        .slice(1)
        .map((p, i) =>
          line(p[0], x(bends[i][0]), y(bends[i][1]), x(p[0]), y(p[1])),
        );
    });
  }, [points, days, end, width, c]);
  return (
    <View
      accessible
      accessibilityRole="image"
      accessibilityLabel={name}
      onStartShouldSetResponder={() => true}
      onMoveShouldSetResponder={() => true}
      onResponderGrant={touch}
      onResponderMove={touch}
      onResponderRelease={() => pick(null)}
      onResponderTerminate={() => pick(null)}
      style={{ height: HEIGHT }}
    >
      <View pointerEvents="none" style={{ flex: 1 }}>
        {[0, 50, 100].map((n) => (
          <View key={n} style={{ ...row, position: "absolute", top: y(n) - 8 }}>
            <Small
              size={12}
              style={{ width: LEFT - 8, height: 16, textAlign: "right" }}
            >
              {n}%
            </Small>
            <View
              style={{
                width: width - LEFT,
                height: 1,
                marginLeft: 8,
                backgroundColor: c.line,
              }}
            />
          </View>
        ))}
        {ticks(start, days)
          .filter(([t]) => x(t) > LEFT + 20 && x(t) < width - 24)
          .map(([t, text]) => (
            <Small
              key={t}
              size={12}
              style={{
                position: "absolute",
                left: x(t) - 30,
                width: 60,
                bottom: 0,
                textAlign: "center",
              }}
            >
              {text}
            </Small>
          ))}
        {drawing}
        {picked && (
          <>
            <View
              style={{
                position: "absolute",
                left: x(picked[0]),
                top: TOP,
                width: 1,
                height: HEIGHT - TOP - BOTTOM,
                backgroundColor: c.sub,
              }}
            />
            <View
              style={{
                position: "absolute",
                left: x(picked[0]) - 4,
                top: y(picked[1]) - 4,
                width: 8,
                height: 8,
                backgroundColor: c.accent,
              }}
            />
          </>
        )}
      </View>
    </View>
  );
});

const NONE = [];
function Window({ w, days, data, alert, onAlert }) {
  const [picked, setPicked] = useState(null);
  useEffect(() => setPicked(null), [data]);
  const name = label(w),
    range = days === 1 ? "24 hours" : "7 days";
  return (
    <View style={{ gap: 8 }}>
      <View
        style={{
          ...row,
          alignItems: "baseline",
          justifyContent: "space-between",
          flexWrap: "wrap",
          columnGap: 12,
        }}
      >
        <Subheading>{name}</Subheading>
        <Small>
          {picked
            ? `${percent(picked[1])} left at ${clock(picked[0])}`
            : readout(w)}
        </Small>
      </View>
      <View>
        <Chart
          points={data?.points || NONE}
          days={days}
          end={data?.end || now()}
          name={`${name} quota left over the last ${range}`}
          onPick={setPicked}
        />
        {data && !data.points.length && (
          <Small
            style={{
              position: "absolute",
              top: 44,
              left: LEFT,
              right: 0,
              textAlign: "center",
            }}
          >
            {data.error || "No history in this range"}
          </Small>
        )}
      </View>
      {(w.reset > now() || alert) && (
        <Pressable
          accessibilityRole="switch"
          accessibilityState={{ checked: alert }}
          onPress={() => onAlert(!alert)}
          style={{ ...row, minHeight: 48, justifyContent: "space-between" }}
        >
          <Txt>Notify me when it resets</Txt>
          <Toggle value={alert} />
        </Pressable>
      )}
    </View>
  );
}
function Toggle({ value }) {
  const c = useTheme();
  // The whole row is the control, so touches pass through the switch.
  return (
    <View pointerEvents="none" importantForAccessibility="no-hide-descendants">
      <Switch
        value={value}
        trackColor={{ true: c.accent, false: c.line }}
        thumbColor={value ? c.onAccent : c.sub}
      />
    </View>
  );
}

export function Tool({
  line,
  days,
  onDays,
  series,
  selected,
  onAlert,
  late,
  onAllowExact,
  onBack,
}) {
  const c = useTheme(),
    alerts = line.windows.some((w) => selected[w.key]);
  return (
    <View style={{ gap: 20 }}>
      <Pressable
        accessibilityRole="button"
        onPress={onBack}
        style={{ ...row, gap: 4, minHeight: 44, marginLeft: -6 }}
      >
        <Icon name="back" size={20} color={c.sub} />
        <Txt color={c.sub}>Quotas</Txt>
      </Pressable>
      <View style={{ ...row, gap: 12 }}>
        <Icon name={line.r.provider} size={26} />
        <Heading style={{ flex: 1 }}>
          {line.r.provider + (line.name ? " " + line.name : "")}
        </Heading>
      </View>
      <Choices
        items={[
          [1, "24 hours"],
          [7, "7 days"],
        ]}
        value={days}
        onChange={onDays}
      />
      {line.windows.map((w) => (
        <Window
          key={w.key}
          w={w}
          days={days}
          data={series(w, days)}
          alert={!!selected[w.key]}
          onAlert={(on) => onAlert(line.r, w, on)}
        />
      ))}
      {alerts && late && (
        <View>
          <Small>Android may deliver these notifications late.</Small>
          <Link label="Allow exact alarms" onPress={onAllowExact} />
        </View>
      )}
    </View>
  );
}
