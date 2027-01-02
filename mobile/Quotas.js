import React, { useEffect, useMemo, useState } from "react";
import { Pressable, View, useWindowDimensions } from "react-native";
import {
  DAY,
  clock,
  columnNames,
  headline,
  label,
  lineStatus,
  lines,
  note,
  now,
  percent,
  readout,
  split,
  ticks,
  windowFact,
} from "./model";
import {
  Choices,
  Heading,
  Icon,
  Late,
  PADDING,
  Small,
  Subheading,
  SwitchRow,
  Txt,
  row,
  useTheme,
} from "./ui";

const tone = (kind, c) =>
  ({ ready: c.green, low: c.amber, out: c.red })[kind] || c.sub;
// What is left, then the exact reset when that time is known.
function Cell({ w }) {
  const c = useTheme(),
    f = windowFact(w),
    color = tone(f.kind, c),
    line = f.reset || (f.kind === "ready" ? "" : f.text);
  return (
    <View style={{ gap: 2 }}>
      <View style={{ ...row, gap: 8 }}>
        <Txt bold color={color} style={{ minWidth: 42 }}>
          {f.percent}
        </Txt>
        {f.bar != null && (
          <View style={{ flex: 1, height: 4, backgroundColor: c.line }}>
            <View
              style={{
                height: 4,
                width: Math.max(0, Math.min(100, Number(f.bar))) + "%",
                backgroundColor: color,
              }}
            />
          </View>
        )}
      </View>
      {!!line && <Small>{line}</Small>}
    </View>
  );
}
function Missing() {
  const c = useTheme();
  return (
    <View style={{ gap: 2 }}>
      <Txt bold color={c.sub}>
        –
      </Txt>
      <Small>Not reported</Small>
    </View>
  );
}

export function Quotas({ rows, loading, troubles, onOpen }) {
  const c = useTheme();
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
  const list = lines(rows),
    columns = columnNames(list),
    grid = { flexDirection: "row", gap: 24 };
  return (
    <View style={{ gap: 16 }}>
      <Heading>{rows.length ? headline(rows) : "No quotas yet"}</Heading>
      {troubles}
      <View>
        {columns.length > 0 && (
          // Each line below says these names itself to a screen reader.
          <View
            importantForAccessibility="no-hide-descendants"
            style={{ ...grid, paddingBottom: 8 }}
          >
            {columns.map((name) => (
              <Small key={name} style={{ flex: 1 }}>
                {name} left
              </Small>
            ))}
          </View>
        )}
        {list.map((l) => {
          const details = l.repeat
              ? [l.name]
              : [several(l.r) && l.r.account, l.name, note(l.r)],
            status = lineStatus(l.windows);
          return (
            <Pressable
              key={l.key || l.r.provider + l.r.account}
              accessibilityRole={l.key ? "button" : undefined}
              accessibilityLabel={[
                l.r.provider,
                ...details,
                status.text,
                ...columns.map((name) => {
                  const found = l.windows.filter((w) => label(w) === name);
                  return found.length
                    ? found
                        .map((w) => `${label(w)}: ${readout(w)}`)
                        .join(", ")
                    : `${name}: Not reported`;
                }),
              ]
                .filter(Boolean)
                .join(", ")}
              disabled={!l.key}
              onPress={() => onOpen(l.key)}
              style={({ pressed }) => ({
                marginHorizontal: -PADDING,
                paddingHorizontal: PADDING,
                paddingVertical: 18,
                gap: 12,
                borderTopWidth: 1,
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
                <Txt bold color={tone(status.kind, c)}>
                  {status.text}
                </Txt>
                {!!l.key && <Icon name="open" size={20} color={c.sub} />}
              </View>
              {columns.length > 0 && (
                <View style={grid}>
                  {columns.map((name) => {
                    const found = l.windows.filter((w) => label(w) === name);
                    return (
                      <View key={name} style={{ flex: 1, gap: 12 }}>
                        {found.length ? (
                          found.map((w) => <Cell key={w.key} w={w} />)
                        ) : (
                          <Missing />
                        )}
                      </View>
                    );
                  })}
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
        <SwitchRow
          label="Notify me when it resets"
          value={alert}
          onChange={onAlert}
        />
      )}
    </View>
  );
}
export function Tool({
  line,
  days,
  onDays,
  series,
  notified,
  onAlert,
  late,
  onAllowExact,
  onBack,
}) {
  const c = useTheme(),
    alerts = line.windows.some(notified);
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
          alert={notified(w)}
          onAlert={(on) => onAlert(line.r, w, on)}
        />
      ))}
      {alerts && late && <Late onAllow={onAllowExact} />}
    </View>
  );
}
