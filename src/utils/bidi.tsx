import { Fragment } from "react";

const RTL_RE = /[\u0590-\u08FF]/;

// Single-atom technical LTR patterns:
//  - Backtick CLI snippets (`svc usb setFunctions rndis`)
//  - URLs (https://192.168.70.1, http://127.0.0.1:2080)
//  - IPv4 addresses with optional port (192.168.70.1, 1.1.1.1, 8.8.8.8)
//  - Comparisons, ranges, signed numbers with attached or spaced units/suffixes
//    (≥ -85 dBm, -85..-95, < -105, 0..+10, +10..+15, 12–15, ≥ 39°C, 2.4G, 4G, 20+ MHz, 11ax, 5s)
//  - ASCII identifiers, acronyms, flags, dot-paths, bands (RSRP, cellReg.qr_sinr, .no_proxy, --minimized, B42, A+)
const ATOM = [
  "`[^`]+`",
  String.raw`https?:\/\/[^\s)）]+`,
  String.raw`(?:\d{1,3}\.){3}\d{1,3}(?::\d+)?`,
  String.raw`(?:[≥≤<>~±]\s*)?[+-]?\d+(?:\.\d+)?(?:\s*(?:\.\.|–|-)\s*[+-]?\d+(?:\.\d+)?)?(?:[A-Za-z0-9_+-]*|\s*(?:dBm|dB|Mbps|MHz|GHz|ms|KB|MB|°C|%|\+))?`,
  String.raw`(?:--?|\.)?[A-Za-z][A-Za-z0-9_.:+-]*`,
].join("|");

const CONNECTOR = String.raw`(?:\s*(?:\/|↔|->|→|=|\+|·|,|:)\s*|\s+)`;
const UNIFIED_LTR_RE = new RegExp(`(?:${ATOM})(?:${CONNECTOR}(?:${ATOM}))*`, "g");

export function hasRtlChars(text: string): boolean {
  return RTL_RE.test(text);
}

/**
 * Renders mixed RTL/LTR text cleanly by isolating every embedded LTR technical
 * span (numbers, negative dBm, inequalities, ranges, bands, IPs, code tokens)
 * inside `<bdi dir="ltr">`. In LTR contexts, renders the string directly.
 */
export function BidiText({ text, rtl }: { text: string; rtl?: boolean }) {
  const shouldIsolate = rtl ?? RTL_RE.test(text);
  if (!shouldIsolate || !text) {
    return <>{text}</>;
  }

  const parts: React.ReactNode[] = [];
  let lastIndex = 0;
  let key = 0;
  UNIFIED_LTR_RE.lastIndex = 0;

  let m: RegExpExecArray | null;
  while ((m = UNIFIED_LTR_RE.exec(text)) !== null) {
    const start = m.index;
    const token = m[0].replace(/[.,:·\s]+$/, "");
    if (!token) continue;
    const end = start + token.length;

    if (start > lastIndex) {
      parts.push(<Fragment key={key++}>{text.slice(lastIndex, start)}</Fragment>);
    }
    parts.push(
      <bdi key={key++} dir="ltr">
        {token}
      </bdi>,
    );
    lastIndex = end;
    UNIFIED_LTR_RE.lastIndex = end;
  }

  if (lastIndex < text.length) {
    parts.push(<Fragment key={key++}>{text.slice(lastIndex)}</Fragment>);
  }

  return <>{parts}</>;
}
