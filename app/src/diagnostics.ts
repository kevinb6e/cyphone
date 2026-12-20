// The live numbers for the call that is up.
//
// Rows are built by a pure function and drawn here, the split the history and
// the journal use: which rows there are and how they are worded is the part
// with decisions in it, and painting them is wiring.

import { t } from "./i18n.ts";
import type { CallDto, CallMetrics } from "./types.ts";

export interface MetricRow {
  label: string;
  value: string;
}

/// kbit/s, rounded. The engine counts bits per second and nobody reads six
/// significant figures of a moving number.
function kbps(bits: number): string {
  return String(Math.round(bits / 1000));
}

/**
 * The rows the panel shows, or none for a call the engine has not measured
 * yet.
 *
 * None rather than a row of zeroes, deliberately: *0 packets lost* is a fact
 * about a call that has been talking, and *nothing measured yet* is a different
 * statement. The engine's counters cannot tell them apart — both are `u32`
 * zeros — so the window keeps the absence of a reading as an absence.
 */
export function metricRows(metrics: CallMetrics | null): MetricRow[] {
  if (!metrics) return [];
  const rows: MetricRow[] = [
    { label: t("diag.txCodec"), value: metrics.txCodec ?? t("diag.unknown") },
  ];
  // Only when it differs. A row repeating the one above it is noise, and a call
  // that negotiated differently in each direction is exactly the case worth
  // being able to see.
  if (metrics.rxCodec && metrics.rxCodec !== metrics.txCodec) {
    rows.push({ label: t("diag.rxCodec"), value: metrics.rxCodec });
  }
  rows.push(
    {
      label: t("diag.encryption"),
      // Said either way: an unencrypted call that simply left the row out would
      // read as one whose encryption nobody checked.
      value: t(metrics.secure ? "journal.encrypted" : "journal.unencrypted"),
    },
    { label: t("diag.lost"), value: String(metrics.jbufLost) },
    // Late and out-of-sequence are one number here: both mean the path is
    // rough, and which of the two it was is not something a user acts on.
    { label: t("diag.late"), value: String(metrics.jbufLate + metrics.jbufOos) },
    {
      label: t("diag.bitrate"),
      value: `${kbps(metrics.rxBitrate)} / ${kbps(metrics.txBitrate)}`,
    },
    {
      label: t("diag.packets"),
      value: `${metrics.rxPackets} / ${metrics.txPackets}`,
    },
  );
  return rows;
}

/** The reading belonging to the call on screen, never another live call's. */
export function metricsForCall(
  readings: ReadonlyMap<string, CallMetrics>,
  call: CallDto | null,
): CallMetrics | null {
  return call ? (readings.get(call.id) ?? null) : null;
}

/** Drop readings whose call left the snapshot; engine ids are never reused. */
export function pruneMetrics(
  readings: Map<string, CallMetrics>,
  calls: readonly CallDto[],
): void {
  const present = new Set(calls.map((call) => call.id));
  for (const id of readings.keys()) {
    if (!present.has(id)) readings.delete(id);
  }
}

/** Draw the rows, or say the call is still being measured. */
export function paintDiagnostics(
  list: HTMLElement,
  empty: HTMLElement,
  metrics: CallMetrics | null,
): void {
  const rows = metricRows(metrics);
  list.textContent = "";
  empty.hidden = rows.length > 0;
  list.hidden = rows.length === 0;
  for (const row of rows) {
    const el = document.createElement("div");
    el.className = "diag-row";
    const label = document.createElement("span");
    label.className = "diag-label";
    label.textContent = row.label;
    const value = document.createElement("span");
    value.className = "diag-value";
    value.textContent = row.value;
    el.append(label, value);
    list.appendChild(el);
  }
}
